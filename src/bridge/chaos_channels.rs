//! Optional channel filtering and trigger probes for the active game.
use super::{buffer, with};
use crate::math::V3;

#[no_mangle]
pub extern "C" fn chaos_trigger() -> usize {
    with(|ctx| {
        buffer(|data| {
            ctx.game
                .as_mut()
                .and_then(|g| g.chaos_trigger(data.get(..10)?).ok())
                .unwrap_or(0)
        })
    })
}

#[no_mangle]
pub extern "C" fn chaos_channels(count: usize) -> bool {
    with(|ctx| {
        buffer(|data| {
            ctx.game
                .as_mut()
                .and_then(|g| g.chaos_channels(data.get(..count)?).ok())
                .is_some()
        })
    })
}

#[no_mangle]
pub extern "C" fn chaos_response(a: usize, b: usize) -> i32 {
    with(|ctx| {
        ctx.game
            .as_ref()
            .and_then(|g| g.physics.channel_response(a, b))
            .map_or(-1, i32::from)
    })
}

#[no_mangle]
pub extern "C" fn chaos_overlap(a: usize, b: usize) -> bool {
    with(|ctx| {
        ctx.game
            .as_ref()
            .is_some_and(|g| g.physics.channel_overlap(a, b))
    })
}

#[no_mangle]
pub extern "C" fn chaos_trace(channel: u32, ignore: usize) -> i32 {
    with(|ctx| {
        buffer(|data| {
            let Some(game) = ctx.game.as_ref() else {
                return -1;
            };
            if channel >= 64 || data.len() < 7 {
                return -1;
            }
            let Some(hit) = game.physics.cast_channel_ray(
                &ctx.scene.ground,
                V3::from(&data[..3]),
                V3::from(&data[3..6]),
                data[6],
                (ignore != 0).then_some(ignore),
                channel as u8,
            ) else {
                return -1;
            };
            data[..3].copy_from_slice(&hit.point.array());
            data[3..6].copy_from_slice(&hit.normal.array());
            data[6] = hit.distance;
            hit.body as i32
        })
    })
}
