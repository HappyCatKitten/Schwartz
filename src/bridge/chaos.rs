//! Attach imported body and constraint descriptions to the active game.
//! Handles are local to one play session. Zero is reserved for the world.
use super::{buffer, with};
use crate::math::{V3, ZERO};

#[no_mangle]
pub extern "C" fn chaos_body() -> usize {
    with(|ctx| {
        let Some(game) = ctx.game.as_mut() else {
            return 0;
        };
        buffer(|data| {
            data.get(..21)
                .and_then(|row| game.chaos_body(row).ok())
                .unwrap_or(0)
        })
    })
}

#[no_mangle]
pub extern "C" fn chaos_joint() -> u32 {
    with(|ctx| {
        let Some(game) = ctx.game.as_mut() else {
            return 0;
        };
        buffer(|data| {
            data.get(..12)
                .and_then(|row| game.chaos_joint(row).ok())
                .unwrap_or(0)
        })
    })
}

#[cfg(feature = "chaos_sliders")]
#[no_mangle]
pub extern "C" fn chaos_slider() -> u32 {
    with(|ctx| {
        let Some(game) = ctx.game.as_mut() else {
            return 0;
        };
        buffer(|data| {
            data.get(..13)
                .and_then(|row| game.chaos_joint(row).ok())
                .unwrap_or(0)
        })
    })
}

#[cfg(feature = "chaos_limits")]
#[no_mangle]
pub extern "C" fn chaos_limit(id: u32) -> bool {
    with(|ctx| {
        let Some(game) = ctx.game.as_mut() else {
            return false;
        };
        buffer(|data| {
            let Some(row) = data.get(..9) else {
                return false;
            };
            game.physics
                .limit_ball_joint(
                    id,
                    V3::from(&row[..3]),
                    V3::from(&row[3..6]),
                    V3::from(&row[6..9]),
                )
                .is_ok()
        })
    })
}

#[cfg(feature = "chaos_limits")]
#[no_mangle]
pub extern "C" fn chaos_motor(
    id: u32,
    speed: f32,
    damping: f32,
    cap: f32,
    acceleration: u32,
) -> bool {
    with(|ctx| {
        acceleration <= 1
            && ctx.game.as_mut().is_some_and(|game| {
                game.physics
                    .set_twist_motor(id, speed, damping, cap, acceleration != 0)
                    .is_ok()
            })
    })
}

#[cfg(feature = "chaos_limits")]
#[no_mangle]
pub extern "C" fn chaos_angles(id: u32) -> bool {
    with(|ctx| {
        let Some(angles) = ctx.game.as_ref().and_then(|g| g.physics.joint_angles(id)) else {
            return false;
        };
        buffer(|data| {
            data.resize(data.len().max(3), 0.);
            data[..3].copy_from_slice(&angles.array());
        });
        true
    })
}

#[no_mangle]
pub extern "C" fn chaos_set_simulating(id: usize, enabled: u32) -> bool {
    with(|ctx| {
        enabled <= 1
            && ctx
                .game
                .as_mut()
                .is_some_and(|game| game.chaos_set_simulating(id, enabled != 0).is_ok())
    })
}

#[no_mangle]
pub extern "C" fn chaos_read(id: usize) -> bool {
    with(|ctx| {
        let Some(body) = ctx.game.as_ref().and_then(|g| g.physics.bodies.get(id)) else {
            return false;
        };
        if id == 0 {
            return false;
        }
        buffer(|b| {
            b.resize(b.len().max(16), 0.);
            b[..3].copy_from_slice(&body.p.array());
            b[3..7].copy_from_slice(&body.q.xyz.with(body.q.w));
            b[7..10].copy_from_slice(&body.velocity.array());
            b[10..13].copy_from_slice(&body.spin.array());
            b[13] = u8::from(body.enabled) as f32;
            b[14] = u8::from(body.sleep >= 50) as f32;
            b[15] = u8::from(body.enabled && body.dynamic()) as f32;
        });
        true
    })
}

#[no_mangle]
pub extern "C" fn chaos_broken(id: u32) -> i32 {
    with(|ctx| {
        ctx.game
            .as_ref()
            .and_then(|g| g.physics.constraints.joints.get(id))
            .map_or(-1, |joint| i32::from(joint.broken()))
    })
}

#[no_mangle]
pub extern "C" fn chaos_impulse(id: usize, x: f32, y: f32, z: f32) -> bool {
    with(|ctx| {
        let Some(body) = ctx.game.as_mut().and_then(|g| g.physics.bodies.get_mut(id)) else {
            return false;
        };
        let impulse = V3 { x, y, z };
        if !body.dynamic()
            || !body.enabled
            || !impulse.finite()
            || impulse.abs().max_component() * body.inv_mass > 1e5
        {
            return false;
        }
        body.sleep = 0;
        body.impulse(impulse, ZERO);
        true
    })
}

#[cfg(feature = "chaos_fields")]
#[no_mangle]
pub extern "C" fn chaos_field(count: usize) -> usize {
    with(|ctx| {
        buffer(|data| {
            ctx.game
                .as_mut()
                .and_then(|g| g.chaos_field(data.get(..count)?).ok())
                .unwrap_or(0)
        })
    })
}

#[cfg(feature = "chaos_fields")]
#[no_mangle]
pub extern "C" fn chaos_fire_field(id: usize) -> bool {
    with(|ctx| ctx.game.as_mut().is_some_and(|g| g.fire_field(id)))
}

#[cfg(feature = "chaos_cloth")]
#[no_mangle]
pub extern "C" fn chaos_cloth(count: usize) -> u32 {
    with(|ctx| {
        buffer(|data| {
            ctx.game
                .as_mut()
                .and_then(|g| g.chaos_cloth(data.get(..count)?).ok())
                .unwrap_or(0)
        })
    })
}

#[cfg(feature = "chaos_cloth")]
#[no_mangle]
pub extern "C" fn chaos_cloth_wind(id: u32, x: f32, y: f32, z: f32) -> bool {
    with(|ctx| {
        ctx.game
            .as_mut()
            .is_some_and(|game| game.cloth_wind(id, V3 { x, y, z }))
    })
}

#[cfg(feature = "chaos_cloth")]
#[no_mangle]
pub extern "C" fn chaos_cloth_point(id: u32, vertex: usize) -> bool {
    with(|ctx| {
        let Some(p) = ctx.game.as_ref().and_then(|g| g.cloth_point(id, vertex)) else {
            return false;
        };
        buffer(|data| {
            data.resize(data.len().max(3), 0.);
            data[..3].copy_from_slice(&p.array());
        });
        true
    })
}
