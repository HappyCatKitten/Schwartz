//! Analytic capsule queries. A capsule is a segment dilated by a radius.
use super::{sphere_test, Body, Hit, Shape};
use crate::math::{v, V3};

pub(super) fn inverse_tensor(r: f32, h: f32, inv_mass: f32) -> V3 {
    // Cylinder and two hemispheres with equal density. Account for the
    // hemisphere centres of mass, each 3r/8 from its flat face.
    let caps = 2. * r / (3. * h + 2. * r);
    let axial = r * r * (0.5 - 0.1 * caps);
    let side =
        (1. - caps) * (r * r * 0.25 + h * h / 3.) + caps * (0.4 * r * r + h * h + 0.75 * r * h);
    v(side, axial, side).recip() * inv_mass
}

// In each interval between crossings of box planes the squared distance to
// the box is quadratic. Minimise on each interval, including its boundaries.
fn closest_box(p: V3, axis: V3, h: f32, bounds: V3) -> f32 {
    let mut times = [0.; 8];
    times[0] = -h;
    times[1] = h;
    let mut count = 2;
    for ((x, d), e) in p.array().into_iter().zip(axis.array()).zip(bounds.array()) {
        if d.abs() < 1e-10 {
            continue;
        }
        for t in [(-e - x) / d, (e - x) / d] {
            if t > -h && t < h {
                times[count] = t;
                count += 1;
            }
        }
    }
    times[..count].sort_unstable_by(f32::total_cmp);
    let mut best = (f32::INFINITY, 0.);
    for pair in times[..count].windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        if lo == hi {
            continue;
        }
        let mid = (lo + hi) * 0.5;
        let q = p + axis * mid;
        let off = q - q.min(bounds).max(-bounds);
        let mut a = 0.;
        for (u, d) in off.array().into_iter().zip(axis.array()) {
            if u != 0. {
                a += d * d;
            }
        }
        let t = if a > 1e-12 {
            (mid - off.dot(axis) / a).clamp(lo, hi)
        } else {
            mid
        };
        let point = p + axis * t;
        let sq = (point - point.min(bounds).max(-bounds)).len2();
        if sq < best.0 {
            best = (sq, t);
        }
    }
    best.1
}

pub(super) fn contacts(a: &Body, r: f32, h: f32, b: &Body, mut emit: impl FnMut(Hit)) {
    let axis = a.axes[1];
    let rel = a.p - b.p;
    let t = match b.shape {
        Shape::Box(half) => {
            let inv = b.q.conjugate();
            closest_box(inv.rotate(rel), inv.rotate(axis), h, half)
        }
        Shape::Capsule(_, other_h) => {
            let y = b.axes[1];
            let dot = axis.dot(y);
            let u = rel.dot(axis);
            let w = rel.dot(y);
            let denom = 1. - dot * dot;
            let s = if denom > 1e-7 {
                ((dot * w - u) / denom).clamp(-h, h)
            } else {
                0.
            };
            let other = (w + dot * s).clamp(-other_h, other_h);
            (dot * other - u).clamp(-h, h)
        }
        Shape::Sphere(_) => unreachable!("sphere dispatch precedes capsule contacts"),
    };
    let Some(hit) = sphere_test(a.p + axis * t, r, b) else {
        return;
    };
    // A flat face supporting the whole segment needs both ends to resist
    // rocking. Keep the centre contact for a narrow edge or a skew pair.
    let mut ends = 0;
    for end in [-h, h] {
        if (end - t).abs() < 1e-5 {
            continue;
        }
        if let Some(other) = sphere_test(a.p + axis * end, r, b) {
            if other.depth >= hit.depth - 0.001 && other.normal.dot(hit.normal) > 0.98 {
                emit(other);
                ends += 1;
            }
        }
    }
    if ends < 2 {
        emit(hit);
    }
}

pub(crate) fn ray(b: &Body, r: f32, h: f32, p: V3, dir: V3, limit: f32) -> Option<(f32, V3)> {
    let axis = b.axes[1];
    let delta = p - b.p;
    let y = delta.dot(axis);
    let off = delta - axis * y.clamp(-h, h);
    if off.len2() <= r * r {
        return Some((0., if off.len2() > 1e-16 { off.norm() } else { -dir }));
    }
    let speed = dir.dot(axis);
    let flat = dir - axis * speed;
    let dp = delta - axis * y;
    let mut best = None;
    let mut test = |d: f32, n: V3| {
        if d >= 0. && d <= limit && best.is_none_or(|(t, _)| d < t) {
            best = Some((d, n.norm()));
        }
    };
    let sq = flat.len2();
    if sq > 1e-12 {
        let at = -dp.dot(flat) / sq;
        let disc = r * r - (dp + flat * at).len2();
        if disc >= 0. {
            let t = at - (disc / sq).sqrt();
            if (y + t * speed).abs() <= h {
                test(t, dp + flat * t);
            }
        }
    }
    for end in [-h, h] {
        let v = delta - axis * end;
        let at = -v.dot(dir);
        let disc = r * r - (v + dir * at).len2();
        if disc >= 0. {
            let t = at - disc.sqrt();
            test(t, v + dir * t);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::{Quat, X, Y, Z, ZERO},
        physics::{contacts as collide, Physics},
        terrain::{Ground, VOID},
    };
    fn capsule(p: V3, q: Quat) -> Body {
        Body::new(1, p, q, Shape::Capsule(0.25, 1.), 2.)
    }
    fn hit(a: &Body, b: &Body) -> Hit {
        let mut first = None;
        collide(a, b, |h| {
            first.get_or_insert(h);
        });
        first.unwrap()
    }
    #[test]
    fn capsule_rays_and_inertia() {
        let c = capsule(ZERO, Quat::IDENTITY);
        assert!(c.inv_tensor.y > c.inv_tensor.x);
        assert_eq!(c.extent, v(0.25, 1.25, 0.25));
        assert_eq!(ray(&c, 0.25, 1., 2. * X, -X, 2.), Some((1.75, X)));
        assert_eq!(ray(&c, 0.25, 1., 2. * Y, -Y, 2.), Some((0.75, Y)));
        assert_eq!(ray(&c, 0.25, 1., ZERO, Y, 2.), Some((0., -Y)));
        assert!(ray(&c, 0.25, 1., 2. * Y, -Y, 0.7).is_none());
        assert!(ray(&c, 0.25, 1., 2. * Y, X, 20.).is_none());
    }
    #[test]
    fn skew_segments_and_thin_oriented_box() {
        let q = Quat::axis(Z, core::f32::consts::FRAC_PI_2);
        let a = capsule(ZERO, Quat::IDENTITY);
        let b = capsule(0.35 * Z + 0.5 * X, q);
        let contact = hit(&a, &b);
        assert!((contact.depth - 0.15).abs() < 1e-5);
        assert!(contact.normal.dot(-Z) > 0.999);
        let wall = Body::new(
            2,
            v(0.31, 0.43, 0.),
            Quat::axis(Y, 0.2),
            Shape::Box(v(0.1, 0.04, 0.3)),
            0.,
        );
        let forward = hit(&a, &wall);
        let reverse = hit(&wall, &a);
        assert!(forward.depth > 0.);
        assert!((forward.normal + reverse.normal).len() < 1e-6);
    }
    #[test]
    fn capsule_settles_on_box() {
        let mut physics = Physics::new();
        physics.add(Body::new(
            1,
            -Y,
            Quat::IDENTITY,
            Shape::Box(v(4., 1., 4.)),
            0.,
        ));
        let id = physics.add(capsule(2. * Y, Quat::axis(Z, core::f32::consts::FRAC_PI_2)));
        let ground = Ground::new(VOID, 0);
        for _ in 0..180 {
            physics.step(&ground, 9.81);
        }
        let b = &physics.bodies[id];
        assert!((b.p.y - 0.25).abs() < 0.02, "{:?}", b.p);
        assert!(b.spin.len() < 0.03);
    }
}
