//! Optional constraint bindings. Row transfers only contain scalar values.
//! Handle arguments stay integers, including in the event stream.
use super::{with_world, Physics, World, ROWS, V3};
use crate::constraints::{Anchor, Cloth, ClothConfig, Drive, JointDesc, RayHit, VehicleConfig};

const JOINTS: usize = 1024;
const CLOTH_POINTS: usize = 65536;

fn transfer(handle: u32, op: impl FnOnce(&mut World, &mut [f32]) -> Option<u32>) -> u32 {
    with_world(handle, |world| {
        ROWS.with_borrow_mut(|rows| op(world, rows.as_flattened_mut()))
    })
    .flatten()
    .unwrap_or(0)
}

pub(super) fn collect_breaks(physics: &Physics, tick: u32, count: &mut usize) {
    if physics.constraints.breaks.is_empty() {
        return;
    }
    ROWS.with_borrow_mut(|rows| {
        let d = rows.as_flattened_mut();
        // One event per active joint at most. Repair requires a separate host call.
        for b in &physics.constraints.breaks {
            let i = 6 + 7 * *count;
            d[i] = f32::from_bits(b.joint);
            d[i + 1] = tick as f32;
            d[i + 2..i + 5].copy_from_slice(&b.point.array());
            d[i + 5] = b.impulse;
            d[i + 6] = b.angular_impulse;
            *count += 1;
        }
    });
}

fn hit(out: &mut [f32], ray: Option<RayHit>) {
    if let Some(h) = ray {
        out[0] = h.body as f32;
        out[1..4].copy_from_slice(&h.point.array());
        out[4..7].copy_from_slice(&h.normal.array());
        out[7] = h.distance;
    } else {
        out[0] = -1.;
    }
}

#[no_mangle]
pub extern "C" fn sim_cast(handle: u32, ignore: usize) -> u32 {
    transfer(handle, |w, d| {
        let ray = w.physics.cast_ray(
            &w.floor,
            V3::from(d),
            V3::from(&d[3..]),
            d[6],
            (ignore != usize::MAX).then_some(ignore),
        );
        hit(d, ray);
        Some(1)
    })
}

#[no_mangle]
pub extern "C" fn sim_constraint(handle: u32, kind: u32, id: u32) -> u32 {
    transfer(handle, |w, _| {
        let s = &mut w.physics.constraints;
        Some(match kind {
            0 => (s.joints.len() + s.vehicles.len() + s.cloths.len()) as u32,
            1 => s.joints.remove(id).is_some() as u32,
            2 => s.vehicles.remove(id).is_some() as u32,
            3 => s.cloths.remove(id).is_some() as u32,
            _ => 0,
        })
    })
}

#[no_mangle]
pub extern "C" fn sim_joint(handle: u32, kind: u32, body_a: usize, body_b: usize) -> u32 {
    transfer(handle, |w, d| {
        if w.physics.constraints.joints.len() >= JOINTS {
            return None;
        }
        let a = Anchor::new(body_a, V3::from(d));
        let b = Anchor::new(body_b, V3::from(&d[3..]));
        let desc = match kind {
            0 => JointDesc::ball(a, b),
            1 => JointDesc::distance(a, b, d[6]),
            2 => JointDesc::rope(a, b, d[6]),
            3 => JointDesc::hinge(a, b, V3::from(&d[7..])),
            4 => JointDesc::weld(a, b),
            _ => return None,
        };
        w.physics
            .add_joint(desc.breakable(d[10]).breakable_torque(d[11]))
            .ok()
    })
}

#[no_mangle]
pub extern "C" fn sim_connection(handle: u32, id: u32, repair: u32) -> u32 {
    transfer(handle, |w, d| {
        let j = w.physics.constraints.joints.get_mut(id)?;
        if repair == 1 {
            j.repair();
        }
        d[0] = u8::from(j.broken()) as f32;
        d[1] = j.impulse();
        d[2] = j.angular_impulse();
        Some(1)
    })
}

#[no_mangle]
pub extern "C" fn sim_vehicle(handle: u32, body: usize) -> u32 {
    transfer(handle, |w, d| {
        let cfg = VehicleConfig {
            track: d[0],
            wheelbase: d[1],
            mount_y: d[2],
            radius: d[3],
            rest_length: d[4],
            stiffness: d[5],
            damping: d[6],
            grip: d[7],
            drive_force: d[8],
            brake_force: d[9],
            max_speed: d[10],
            max_steer: d[11],
        };
        w.physics.add_vehicle(body, cfg).ok()
    })
}

#[no_mangle]
pub extern "C" fn sim_drive(handle: u32, id: u32, throttle: f32, brake: f32, steer: f32) -> u32 {
    transfer(handle, |w, _| {
        w.physics
            .constraints
            .vehicles
            .get_mut(id)?
            .set_input(Drive {
                throttle,
                brake,
                steer,
            })
            .ok()?;
        Some(1)
    })
}

#[no_mangle]
pub extern "C" fn sim_ride(handle: u32, id: u32) -> u32 {
    transfer(handle, |w, d| {
        let v = w.physics.constraints.vehicles.get(id)?;
        d[0] = v.body() as f32;
        d[1] = v.speed();
        for (t, wheel) in d[2..].as_chunks_mut::<20>().0.iter_mut().zip(v.wheels()) {
            t[..3].copy_from_slice(&wheel.center.array());
            t[3..7].copy_from_slice(&wheel.rotation.xyz.with(wheel.rotation.w));
            t[7..12].copy_from_slice(&[
                wheel.compression,
                wheel.load,
                wheel.steer,
                wheel.spin,
                wheel.angle,
            ]);
            hit(&mut t[12..], wheel.contact);
        }
        Some(1)
    })
}

#[no_mangle]
pub extern "C" fn sim_cloth(
    handle: u32,
    cols: usize,
    rows: usize,
    substeps: u32,
    iterations: u32,
) -> u32 {
    transfer(handle, |w, d| {
        let used: usize = w
            .physics
            .constraints
            .cloths
            .iter()
            .map(|(_, c)| c.positions().len())
            .sum();
        if cols.saturating_mul(rows) > CLOTH_POINTS - used {
            return None;
        }
        let config = ClothConfig {
            point_mass: d[9],
            radius: d[10],
            stretch: d[11],
            shear: d[12],
            bend: d[13],
            damping: d[14],
            friction: d[15],
            substeps,
            iterations,
        };
        let cloth = Cloth::grid(
            V3::from(d),
            V3::from(&d[3..]),
            V3::from(&d[6..]),
            cols,
            rows,
            config,
        )
        .ok()?;
        w.physics.add_cloth(cloth).ok()
    })
}

#[no_mangle]
pub extern "C" fn sim_cloth_op(handle: u32, id: u32, op: u32, vertex: usize, body: usize) -> u32 {
    transfer(handle, |w, d| {
        let x = V3::from(d);
        match op {
            0 => w.physics.pin_cloth(id, vertex, Anchor::new(body, x)),
            1 => w.physics.unpin_cloth(id, vertex),
            2 => w.physics.constraints.cloths.get_mut(id)?.set_wind(x),
            3 => w.physics.constraints.cloths.get_mut(id)?.impulse(vertex, x),
            _ => return None,
        }
        .ok()?;
        Some(1)
    })
}

#[no_mangle]
pub extern "C" fn sim_fabric(handle: u32, id: u32, start: usize) -> u32 {
    transfer(handle, |w, d| {
        let c = w.physics.constraints.cloths.get(id)?;
        let n = c.positions().len().checked_sub(start)?.min(1024);
        d[..4].copy_from_slice(&[
            c.columns() as f32,
            c.rows() as f32,
            c.contacts() as f32,
            c.max_strain(),
        ]);
        let mut i = 4;
        for data in [c.positions(), c.velocities(), c.normals()] {
            for p in &data[start..start + n] {
                d[i..i + 3].copy_from_slice(&p.array());
                i += 3;
            }
        }
        Some(n as u32)
    })
}
