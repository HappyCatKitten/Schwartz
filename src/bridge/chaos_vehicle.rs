//! Imported four-wheel suspensions. All handles are local to the active Game.
use super::{buffer, with};
use crate::constraints::Drive;

#[no_mangle]
pub extern "C" fn chaos_vehicle() -> u32 {
    with(|ctx| {
        let Some(game) = ctx.game.as_mut() else {
            return 0;
        };
        buffer(|data| {
            data.get(..21)
                .and_then(|row| game.chaos_vehicle(row).ok())
                .unwrap_or(0)
        })
    })
}

#[no_mangle]
pub extern "C" fn chaos_drive(id: u32, throttle: f32, steer: f32, brake: f32) -> bool {
    with(|ctx| {
        ctx.game.as_mut().is_some_and(|game| {
            game.chaos_drive(
                id,
                Drive {
                    throttle,
                    steer,
                    brake,
                },
            )
            .is_ok()
        })
    })
}

#[no_mangle]
pub extern "C" fn chaos_vehicle_reset(id: u32) -> bool {
    with(|ctx| {
        ctx.game
            .as_mut()
            .is_some_and(|game| game.chaos_vehicle_reset(id).is_ok())
    })
}

#[no_mangle]
pub extern "C" fn chaos_vehicle_follow(id: u32) -> bool {
    with(|ctx| {
        ctx.game
            .as_mut()
            .is_some_and(|game| game.chaos_vehicle_follow(id).is_ok())
    })
}

#[no_mangle]
pub extern "C" fn chaos_vehicle_read(id: u32) -> bool {
    with(|ctx| {
        let Some(game) = ctx.game.as_ref() else {
            return false;
        };
        buffer(|b| {
            b.resize(b.len().max(64), 0.);
            game.chaos_vehicle_read(id, b)
        })
    })
}
