//! A single stable Wasm scratch packet, independent of the scene transfer
//! buffer. Every JS boat owns its own copy, including the fractional tick.
use super::with;
use crate::buoyancy::{Boat, Drive, Hull};
use crate::math::{V3, ZERO};
use std::cell::RefCell;

const MAX_POINTS: usize = 16;
type Packet = [f32; 101];
thread_local! {
    static DATA: RefCell<Packet> = const { RefCell::new([0.; 101]) };
}

fn write(p: &mut Packet, b: Boat) {
    p[..3].copy_from_slice(&b.position.array());
    p[3..6].copy_from_slice(&b.velocity.array());
    p[6..13].copy_from_slice(&[
        b.heading,
        b.pitch,
        b.roll,
        b.yaw_rate,
        b.pitch_rate,
        b.roll_rate,
        b.phase,
    ]);
    let [forward, up, starboard] = b.orientation().axes();
    p[88..91].copy_from_slice(&b.mesh_rotation().array());
    p[91..94].copy_from_slice(&forward.array());
    p[94..97].copy_from_slice(&up.array());
    p[97..100].copy_from_slice(&starboard.array());
    p[100] = forward.dot(b.velocity);
}

#[no_mangle]
pub extern "C" fn boat_init() -> *mut f32 {
    DATA.with_borrow_mut(|p| {
        let h = Hull::default();
        p.fill(0.);
        write(p, Boat::default());
        // Blueprint scalar controls use centimetres. Pose and attachment
        // vectors use metres, matching Schwartz actor transforms.
        p[13..30].copy_from_slice(&[
            4.,
            h.mass,
            h.engine_force * 100.,
            h.max_forward_speed * 100.,
            h.max_reverse_speed * 100.,
            h.steering_torque,
            h.min_steering_speed * 100.,
            h.full_steering_speed * 100.,
            h.yaw_drag_strength,
            h.buoyancy_strength,
            h.buoyancy_damping,
            h.upright_strength,
            h.upright_damping,
            h.water_drag,
            h.linear_damping,
            h.angular_damping,
            h.float_height_offset * 100.,
        ]);
        p[30..33].copy_from_slice(&h.center_of_mass.array());
        p[33..36].copy_from_slice(&h.inertia.array());
        p[36..39].copy_from_slice(&h.propeller.array());
        p[39] = h.points.len() as f32;
        for (xyz, point) in p[40..88].as_chunks_mut::<3>().0.iter_mut().zip(h.points) {
            xyz.copy_from_slice(&point.array());
        }
        p.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn boat_step(dt: f32, seconds: f32, throttle: f32, steer: f32) -> u32 {
    DATA.with_borrow_mut(|p| {
        let count = p[39] as usize;
        if !(1..=MAX_POINTS).contains(&count) || count as f32 != p[39] {
            return 0;
        }
        let mut points = [ZERO; MAX_POINTS];
        for (out, xyz) in points
            .iter_mut()
            .zip(p[40..88].as_chunks::<3>().0)
            .take(count)
        {
            *out = V3::from(xyz);
        }
        let h = Hull {
            points: &points[..count],
            mass: p[14],
            engine_force: p[15] * 0.01,
            max_forward_speed: p[16] * 0.01,
            max_reverse_speed: p[17] * 0.01,
            steering_torque: p[18],
            min_steering_speed: p[19] * 0.01,
            full_steering_speed: p[20] * 0.01,
            yaw_drag_strength: p[21],
            buoyancy_strength: p[22],
            buoyancy_damping: p[23],
            upright_strength: p[24],
            upright_damping: p[25],
            water_drag: p[26],
            linear_damping: p[27],
            angular_damping: p[28],
            float_height_offset: p[29] * 0.01,
            center_of_mass: V3::from(&p[30..33]),
            inertia: V3::from(&p[33..36]),
            propeller: V3::from(&p[36..39]),
        };
        let mut b = Boat {
            position: V3::from(p),
            velocity: V3::from(&p[3..6]),
            heading: p[6],
            pitch: p[7],
            roll: p[8],
            yaw_rate: p[9],
            pitch_rate: p[10],
            roll_rate: p[11],
            phase: p[12],
        };
        let ok = with(|ctx| {
            let wave = ctx.renderer.swell.as_ref();
            let clock = wave.map_or(-1., |s| s.1);
            let seconds = if seconds != -1. {
                seconds
            } else if clock >= 0. {
                clock
            } else {
                ctx.time
            };
            let drive = Drive {
                seconds,
                throttle,
                steer,
                sea_level: p[13],
            };
            b.step(&h, wave.map(|s| &s.0), dt, drive).is_ok()
        });
        if !ok {
            return 0;
        }
        write(p, b);
        1
    })
}
