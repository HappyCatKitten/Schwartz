//! Headless rigid bodies for web/physics.js. Each instance has its own registry.
//! The transfer area is independent of the renderer and never stores Rust pointers.
use crate::math::{Quat, V3, ZERO};
use crate::physics::{sphere_test, Body, Physics, Shape};
use crate::terrain::{Ground, STAGE, VOID};
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(feature = "constraints")]
mod constraints;

const MAX_BODIES: usize = 512;
const MAX_WORLDS: usize = 64;
const WIDTH: usize = 22;
type Row = [f32; WIDTH];

struct World {
    handle: u32,
    physics: Physics,
    floor: Rc<Ground>,
    gravity: f32,
    // Preserve the exact input mass across snapshots, including rounding.
    masses: Vec<f32>,
}

#[derive(Default)]
struct Registry {
    next: u32,
    worlds: Vec<World>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::default();
    static ROWS: RefCell<[Row; MAX_BODIES]> = const { RefCell::new([[0.; WIDTH]; MAX_BODIES]) };
}

fn valid_vec(v: V3) -> bool {
    v.finite() && v.abs().max_component() <= 1.0e6
}

impl World {
    fn new(worlds: &[World], handle: u32, gravity: f32, ground: u32) -> Option<Self> {
        if !(-1000.0..=1000.0).contains(&gravity) || ground > 1 {
            return None;
        }
        let kind = if ground == 1 { STAGE } else { VOID };
        // Full terrain builds allocate a height field even for a flat stage.
        // Share that immutable floor until the last world using it is disposed.
        let floor = worlds
            .iter()
            .find(|w| w.floor.kind == kind)
            .map(|w| Rc::clone(&w.floor))
            .unwrap_or_else(|| Rc::new(Ground::new(kind, 0)));
        Some(Self {
            handle,
            physics: Physics::new(),
            floor,
            gravity,
            masses: Vec::new(),
        })
    }

    // Shape, half extents, mass, friction, restitution, position, quaternion,
    // linear and angular velocities, sleep ticks and enabled flag.
    fn add(&mut self, r: &Row) -> Option<usize> {
        if self.masses.len() >= MAX_BODIES || !r.iter().all(|n| n.is_finite()) {
            return None;
        }
        let dim = |d: f32| (0.005..=10000.).contains(&d);
        let shape = match r[0] {
            1. if dim(r[1]) => Shape::Sphere(r[1]),
            #[cfg(feature = "chaos_capsules")]
            3. if dim(r[1]) && dim(r[2]) => Shape::Capsule(r[1], r[2]),
            2. if r[1..4].iter().all(|&d| dim(d)) => Shape::Box(V3::from(&r[1..])),
            _ => return None,
        };
        let mass = r[4];
        let p = V3::from(&r[7..]);
        let q = Quat {
            xyz: V3::from(&r[10..]),
            w: r[13],
        };
        let velocity = V3::from(&r[14..]);
        let spin = V3::from(&r[17..]);
        if !(mass == 0. || (0.001..=1.0e6).contains(&mass))
            || !(0.0..=4.0).contains(&r[5])
            || !(0.0..=1.0).contains(&r[6])
            || !(0.99999..=1.00001).contains(&(q.xyz.len2() + q.w * q.w))
            || !valid_vec(p)
            || !valid_vec(velocity)
            || !valid_vec(spin)
            || !(0.0..=50.0).contains(&r[20])
            || r[20].fract() != 0.
            || (mass == 0. && (velocity != ZERO || spin != ZERO || r[20] != 0.))
            || !matches!(r[21], 0. | 1.)
        {
            return None;
        }
        let mut b = Body::new(self.masses.len() + 1, p, q, shape, mass);
        b.friction = r[5];
        b.restitution = r[6];
        b.velocity = velocity;
        b.spin = spin;
        b.sleep = r[20] as u16;
        b.enabled = r[21] == 1.;
        self.masses.push(mass);
        Some(self.physics.add(b))
    }

    fn write(&self, id: usize, r: &mut Row) {
        let b = &self.physics.bodies[id];
        match b.shape {
            #[cfg(feature = "chaos_capsules")]
            Shape::Capsule(radius, half) => r[..4].copy_from_slice(&[3., radius, half, 0.]),
            Shape::Sphere(radius) => r[..4].copy_from_slice(&[1., radius, 0., 0.]),
            Shape::Box(h) => r[..4].copy_from_slice(&[2., h.x, h.y, h.z]),
        }
        r[4..7].copy_from_slice(&[self.masses[id - 1], b.friction, b.restitution]);
        r[7..10].copy_from_slice(&b.p.array());
        r[10..14].copy_from_slice(&b.q.xyz.with(b.q.w));
        r[14..17].copy_from_slice(&b.velocity.array());
        r[17..20].copy_from_slice(&b.spin.array());
        r[20] = b.sleep as f32;
        r[21] = u8::from(b.enabled) as f32;
    }
}

fn with_world<T>(handle: u32, f: impl FnOnce(&mut World) -> T) -> Option<T> {
    REGISTRY.with_borrow_mut(|reg| reg.worlds.iter_mut().find(|w| w.handle == handle).map(f))
}

#[no_mangle]
pub extern "C" fn sim_buffer() -> *mut f32 {
    ROWS.with_borrow_mut(|rows| rows.as_mut_ptr().cast())
}

#[no_mangle]
pub extern "C" fn sim_new(gravity: f32, ground: u32) -> u32 {
    REGISTRY.with_borrow_mut(|reg| {
        if reg.worlds.len() >= MAX_WORLDS || reg.next >= i32::MAX as u32 {
            return 0;
        }
        let handle = reg.next + 1;
        let Some(world) = World::new(&reg.worlds, handle, gravity, ground) else {
            return 0;
        };
        reg.next = handle; // Old handles never alias subsequent worlds.
        reg.worlds.push(world);
        handle
    })
}

#[no_mangle]
pub extern "C" fn sim_dispose(handle: u32) {
    REGISTRY.with_borrow_mut(|reg| {
        if let Some(i) = reg.worlds.iter().position(|w| w.handle == handle) {
            reg.worlds.swap_remove(i);
        }
    });
}

#[no_mangle]
pub extern "C" fn sim_add(handle: u32) -> usize {
    with_world(handle, |w| ROWS.with_borrow(|rows| w.add(&rows[0])))
        .flatten()
        .unwrap_or(0)
}

// Validate the entire replacement before releasing the old simulation.
#[no_mangle]
pub extern "C" fn sim_restore(handle: u32, gravity: f32, ground: u32, count: usize) -> u32 {
    if count > MAX_BODIES {
        return 0;
    }
    REGISTRY.with_borrow_mut(|reg| {
        let Some(i) = reg.worlds.iter().position(|w| w.handle == handle) else {
            return 0;
        };
        let Some(mut loaded) = World::new(&reg.worlds, handle, gravity, ground) else {
            return 0;
        };
        let ok = ROWS.with_borrow(|rows| rows[..count].iter().all(|r| loaded.add(r).is_some()));
        if ok {
            reg.worlds[i] = loaded;
        }
        ok.into()
    })
}

// Body zero is reserved by the solver, so it selects all user bodies here.
#[no_mangle]
pub extern "C" fn sim_read(handle: u32, id: usize) -> i32 {
    with_world(handle, |w| {
        ROWS.with_borrow_mut(|rows| {
            if id > w.masses.len() {
                return -1;
            }
            if id != 0 {
                w.write(id, &mut rows[0]);
                return 1;
            }
            for (i, row) in rows[..w.masses.len()].iter_mut().enumerate() {
                w.write(i + 1, row);
            }
            w.masses.len() as i32
        })
    })
    .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn sim_step(handle: u32, ticks: u32) -> i32 {
    if !(1..=900).contains(&ticks) {
        return -1;
    }
    with_world(handle, |w| {
        let mut total = 0;
        let mut peak = 0.;
        let mut at = ZERO;
        #[cfg(feature = "constraints")]
        let mut events = 0;
        for substep in 0..ticks {
            #[cfg(not(feature = "constraints"))]
            let _ = substep;
            w.physics.step(&w.floor, w.gravity);
            #[cfg(feature = "constraints")]
            constraints::collect_breaks(&w.physics, substep, &mut events);
            total += w.physics.contact_count();
            if w.physics.strongest_impact > peak {
                peak = w.physics.strongest_impact;
                at = w.physics.impact_position;
            }
        }
        ROWS.with_borrow_mut(|rows| {
            #[cfg(feature = "constraints")]
            {
                rows[0][5] = events as f32;
            }
            rows[0][..5].copy_from_slice(&[
                w.physics.contact_count() as f32,
                peak,
                at.x,
                at.y,
                at.z,
            ]);
        });
        total as i32
    })
    .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn sim_motion(handle: u32, id: usize, impulse: u32) -> u32 {
    if id == 0 || impulse > 1 {
        return 0;
    }
    with_world(handle, |w| {
        let Some(b) = w.physics.bodies.get_mut(id) else {
            return 0;
        };
        if !b.dynamic() {
            return 0;
        }
        let (a, v) = ROWS.with_borrow(|rows| (V3::from(&rows[0]), V3::from(&rows[0][3..])));
        if !valid_vec(a) || !valid_vec(v) {
            return 0;
        }
        let mut next = *b;
        if impulse == 1 {
            next.impulse(a, v);
        } else {
            next.velocity = a;
            next.spin = v;
        }
        if !valid_vec(next.velocity) || !valid_vec(next.spin) {
            return 0;
        }
        next.sleep = 0;
        *b = next;
        1
    })
    .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn sim_enable(handle: u32, id: usize, enabled: u32) -> u32 {
    if id == 0 || enabled > 1 {
        return 0;
    }
    with_world(handle, |w| {
        let Some(b) = w.physics.bodies.get_mut(id) else {
            return 0;
        };
        b.enabled = enabled == 1;
        b.sleep = 0;
        1
    })
    .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn sim_query(handle: u32, x: f32, y: f32, z: f32, radius: f32) -> i32 {
    let center = V3 { x, y, z };
    if !valid_vec(center) || !(0.0..=1.0e6).contains(&radius) {
        return -1;
    }
    with_world(handle, |w| {
        ROWS.with_borrow_mut(|rows| {
            let mut count = 0;
            let ids = rows.as_flattened_mut();
            w.physics.area_query(center, radius, |i| {
                // Exclude the solver's speculative contact margin.
                if sphere_test(center, radius, &w.physics.bodies[i]).is_some_and(|h| h.depth >= 0.)
                {
                    ids[count] = i as f32;
                    count += 1;
                }
            });
            count as i32
        })
    })
    .unwrap_or(-1)
}
