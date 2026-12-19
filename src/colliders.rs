//! Map visible components to collision proxies. Compound shapes keep
//! openings traversable, and static landscape geometry uses inexpensive proxies.
use crate::math::*;
use crate::physics::{Body, Physics, Shape, STATIC};
use crate::scene::Scatter;
use crate::scene::{kind::*, Actor, DYNAMIC, GHOST};

fn compound(world: &mut Physics, index: usize, a: &Actor, offset: V3, rot: Quat, half: V3) {
    let q = Quat::euler(a.rot);
    let mut b = Body::new(
        index,
        a.pos + q.rotate(offset),
        q * rot,
        Shape::Box(half),
        0.,
    );
    b.offset = offset;
    b.local_q = rot;
    b.friction = a.friction;
    b.restitution = a.bounce;
    world.add(b);
}
pub fn attach(world: &mut Physics, index: usize, a: &Actor) {
    if a.body == GHOST || !a.is_visible() || a.kind == SPAWN || a.kind == POINT {
        return;
    }
    if a.body == DYNAMIC || a.shape != 0 {
        world.add(Body::from_actor(index, a));
        return;
    }
    let s = a.size;
    let q = Quat::IDENTITY;
    match a.kind {
        GATE | RING => {
            let gate = a.kind == GATE;
            let radius = if gate { 0.411 } else { 0.38 };
            let thickness = if gate { 0.073 } else { 0.115 };
            let count = 28;
            for k in 0..count {
                let t = TAU * k as f32 / count as f32;
                let (sin, cos) = t.sin_cos();
                let p = v(cos, sin, 0.) * radius * s;
                let extent = v(
                    thickness * s.x,
                    radius * s.y * (PI / count as f32) * 1.17,
                    s.z * if gate { 0.046 } else { 0.11 },
                );
                compound(world, index, a, p, Quat::axis(Z, t), extent);
            }
            if gate {
                for sign in [-1., 1.] {
                    compound(
                        world,
                        index,
                        a,
                        v(sign * 0.37, -0.34, 0.) * s,
                        q,
                        s * v(0.074, 0.17, 0.079),
                    );
                }
            }
        }
        STAIR => {
            for i in 0..8 {
                let h = (i + 1) as f32 / 8.;
                let z = 0.4375 - i as f32 * 0.125;
                compound(
                    world,
                    index,
                    a,
                    v(0., h * 0.5 - 0.5, z) * s,
                    q,
                    v(0.5, h * 0.5, 0.0625) * s,
                );
            }
        }
        FIR | WIND | LAMP | PYLON => {
            let width = match a.kind {
                FIR => 0.04,
                WIND => 0.01,
                LAMP => 0.072,
                _ => 0.088,
            };
            compound(
                world,
                index,
                a,
                Y * (s.y * 0.5),
                q,
                v(width, 0.5, width) * s,
            );
        }
        SLAB | BOULDER | CLIFF => {
            compound(world, index, a, ZERO, q, v(0.397, 0.42, 0.39) * s);
        }
        _ => {
            world.add(Body::from_actor(index, a));
        }
    }
}
pub fn landscape(world: &mut Physics, cover: &[Scatter]) {
    for s in cover {
        if s.pos.horiz().len2() > 145. * 145. {
            continue;
        }
        let (p, h) = match s.kind {
            FIR => (s.pos + Y * (s.size.y * 0.5), v(0.041, 0.5, 0.041) * s.size),
            BOULDER | SLAB if s.size.y > 0.61 => (s.pos, v(0.36, 0.42, 0.36) * s.size),
            _ => continue,
        };
        world.add(Body::new(STATIC, p, s.rot, Shape::Box(h), 0.));
    }
}
