//! The browser and native player share profile values and unsigned byte counts.
use super::{buffer, with};
use crate::stream_budget::{Budget, CLIENTS};

fn put(values: &[u32]) {
    buffer(|b| {
        if b.len() < values.len() {
            b.resize(values.len(), 0.);
        }
        for (v, &n) in b.iter_mut().zip(values) {
            *v = f32::from_bits(n);
        }
    });
}

#[no_mangle]
pub extern "C" fn stream_profile(index: u32) -> u32 {
    let b = match index {
        0 => Budget::CONSTRAINED,
        1 => Budget::BALANCED,
        2 => Budget::QUALITY,
        _ => return 0,
    };
    let mut row = [0; 4 + CLIENTS];
    row[..4].copy_from_slice(&[b.cpu_bytes, b.gpu_bytes, b.network_bytes, b.work]);
    row[4..].copy_from_slice(&b.priorities);
    put(&row);
    1
}

#[no_mangle]
pub extern "C" fn stream_config(enabled: u32) -> u32 {
    let cfg = if enabled == 0 {
        None
    } else {
        let b = buffer(|data| {
            let mut words = data.iter().map(|n| n.to_bits());
            let mut next = || words.next().unwrap_or_default();
            Budget {
                cpu_bytes: next(),
                gpu_bytes: next(),
                network_bytes: next(),
                work: next(),
                priorities: std::array::from_fn(|_| next()),
            }
        });
        Some(b)
    };
    with(|ctx| u32::from(ctx.set_stream_budget(cfg).is_ok()))
}

#[no_mangle]
pub extern "C" fn stream_stats() -> u32 {
    with(|ctx| {
        let Some(b) = ctx.stream_budget() else {
            return 0;
        };
        let s = ctx.stream_stats();
        let mut words = [0; 13 + CLIENTS * 13];
        words[..13].copy_from_slice(&[
            b.cpu_bytes,
            b.gpu_bytes,
            b.network_bytes,
            b.work,
            s.frames as u32,
            (s.frames >> 32) as u32,
            s.peak_cpu,
            s.peak_gpu,
            s.peak_pending,
            s.peak_transfer,
            s.peak_work,
            s.shadow_quality,
            s.tile_slots,
        ]);
        for (dst, src) in words[13..].as_chunks_mut::<CLIENTS>().0.iter_mut().zip([
            b.priorities,
            s.pinned_cpu,
            s.pinned_gpu,
            s.admitted.cpu,
            s.admitted.gpu,
            s.admitted.work,
            s.admitted.transfer,
            s.usage.cpu,
            s.usage.gpu,
            s.usage.work,
            s.usage.transfer,
            s.usage.pending,
            s.deferred,
        ]) {
            dst.copy_from_slice(&src);
        }
        put(&words);
        1
    })
}
