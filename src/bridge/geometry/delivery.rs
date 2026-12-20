//! Worker-only exports use a separate Wasm instance and its own transfer buffer.
use super::*;
use crate::cluster::Node;

#[no_mangle]
pub extern "C" fn vg_delivery_pending(
    slot: u32,
    generation: u32,
    page: u32,
    offset: u32,
    length: u32,
) -> u32 {
    let request = Request {
        slot,
        generation,
        page,
        offset,
        length,
    };
    let descriptor = with(|ctx| {
        ctx.renderer
            .visibility
            .virtual_geometry
            .delivery_pending(request)
    });
    if let Some(fields) = descriptor {
        buffer(|b| b[..11].copy_from_slice(&fields.map(f32::from_bits)));
        return 1;
    }
    0
}

#[no_mangle]
pub extern "C" fn vg_delivery_decode(n: usize) -> usize {
    let Some(Ok(packet)) = bytes(n, Node::decode_delivery) else {
        return 0;
    };
    buffer(|b| {
        if b.len() < packet.len() {
            b.resize(packet.len(), 0.);
        }
        for (dst, &v) in b.iter_mut().zip(&packet) {
            *dst = f32::from_bits(v);
        }
    });
    packet.len() * 4
}

#[no_mangle]
pub extern "C" fn vg_delivery_reply(
    slot: u32,
    generation: u32,
    page: u32,
    offset: u32,
    length: u32,
    n: usize,
) -> i32 {
    let request = Request {
        slot,
        generation,
        page,
        offset,
        length,
    };
    bytes(n, |packet| {
        with(|ctx| {
            match ctx
                .renderer
                .visibility
                .virtual_geometry
                .finish_delivery(request, packet)
            {
                Ok(loaded) => i32::from(loaded),
                Err(_) => -1,
            }
        })
    })
    .unwrap_or(-1)
}
