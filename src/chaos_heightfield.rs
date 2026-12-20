//! Finite collision surface paired with an imported Landscape mesh.
//! The stage retains its original terrain kind so no second mesh is drawn.
use crate::{
    math::{v, V3, Y},
    terrain::Ground,
};

pub(crate) struct Heightfield {
    width: usize,
    depth: usize,
    origin: V3,
    // Project world displacements into column and row coordinates.
    u: V3,
    v: V3,
    heights: Vec<f32>,
}

impl Ground {
    /// Width, depth, origin XYZ, steps XZ, yaw about +Y in radians, then
    /// row-major elevations relative to the origin. Ignore unused transfer space.
    pub fn install_heightfield(&mut self, data: &[f32]) -> Result<(), &'static str> {
        let header = data.get(..8).ok_or("truncated heightfield header")?;
        if !header.iter().all(|n| n.is_finite())
            || header[..2].iter().any(|&v| v < 2. || v.fract() != 0.)
            || header[5..7].iter().any(|s| !(1e-6..=1e6).contains(s))
        {
            return Err("invalid heightfield transform or grid");
        }
        let (width, depth) = (header[0] as usize, header[1] as usize);
        let count = width
            .checked_mul(depth)
            .filter(|&n| n <= 1_000_000)
            .ok_or("heightfield exceeds one million samples")?;
        let heights = data.get(8..8 + count).ok_or("truncated heightfield")?;
        let origin = V3::from(&header[2..5]);
        if origin.abs().max_component() > 1e6 || !heights.iter().all(|h| h.abs() <= 1e6) {
            return Err("invalid heightfield position or elevation");
        }
        let (s, c) = header[7].sin_cos();
        self.heightfield = Some(Heightfield {
            width,
            depth,
            origin,
            u: v(c, 0., -s) / header[5],
            v: v(s, 0., c) / header[6],
            heights: heights.to_vec(),
        });
        Ok(())
    }
}

impl Heightfield {
    /// The GLB triangles both share the (0,0) to (1,1) diagonal. Return
    /// their exact height and unnormalised normal, including at the outer edge.
    fn triangle(&self, x: f32, z: f32) -> (f32, V3) {
        let i = (x as usize).min(self.width - 2);
        let j = (z as usize).min(self.depth - 2);
        let u = (x - i as f32).clamp(0., 1.);
        let v = (z - j as f32).clamp(0., 1.);
        let k = j * self.width + i;
        let h = &self.heights;
        let (a, d) = (h[k], h[k + self.width + 1]);
        let (du, dv) = if u > v {
            let b = h[k + 1];
            (b - a, d - b)
        } else {
            let c = h[k + self.width];
            (d - c, c - a)
        };
        (
            self.origin.y + a + u * du + v * dv,
            Y - self.u * du - self.v * dv,
        )
    }

    pub(crate) fn sample(&self, x: f32, z: f32) -> Option<(f32, V3)> {
        let p = v(x, 0., z) - self.origin;
        let (u, v) = (p.dot(self.u), p.dot(self.v));
        // Permit the roundoff introduced by a forward and inverse rotation.
        let inside = |a: f32, n: usize| {
            let edge = (n - 1) as f32;
            let epsilon = 4. * f32::EPSILON * edge;
            (-epsilon..=edge + epsilon).contains(&a)
        };
        (inside(u, self.width) && inside(v, self.depth)).then(|| self.triangle(u, v))
    }

    /// Clip to the finite grid and visit every crossed cell edge and diagonal.
    /// On each interval the signed gap is linear, so a single interpolation
    /// finds the exact surface, even for long rays over narrow peaks.
    pub(crate) fn ray(&self, p: V3, d: V3, limit: f32) -> Option<(f32, V3)> {
        // Most suspension rays are vertical. Avoid traversal and use the same
        // rotated boundary tolerance as rigid contacts on the edge of a map.
        if d.x == 0. && d.z == 0. {
            let (height, normal) = self.sample(p.x, p.z)?;
            let distance = if p.y <= height {
                0.
            } else if d.y < 0. {
                (height - p.y) / d.y
            } else {
                return None;
            };
            return (distance <= limit).then(|| (distance, normal.norm()));
        }
        let local = p - self.origin;
        let (x, z) = (local.dot(self.u) as f64, local.dot(self.v) as f64);
        let (dx, dz) = (d.dot(self.u) as f64, d.dot(self.v) as f64);
        let (mut lo, mut hi) = (0_f64, limit as f64);
        for (start, delta, size) in [(x, dx, self.width), (z, dz, self.depth)] {
            let edge = (size - 1) as f64;
            if delta == 0. {
                if !(0. ..=edge).contains(&start) {
                    return None;
                }
            } else {
                let a = -start / delta;
                let b = (edge - start) / delta;
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if lo > hi {
                    return None;
                }
            }
        }
        let at = |t: f64| self.triangle((x + t * dx) as f32, (z + t * dz) as f32);
        let gap = |t: f64| (p.y as f64 + d.y as f64 * t) - at(t).0 as f64;
        let mut above = gap(lo);
        if above <= 0. {
            return Some((lo as f32, at(lo).1.norm()));
        }
        let next = |start: f64, delta: f64| {
            if delta == 0. {
                return (f64::INFINITY, f64::INFINITY);
            }
            let a = start + lo * delta;
            let b = if delta > 0. {
                a.floor() + 1.
            } else {
                a.ceil() - 1.
            };
            ((b - start) / delta, 1. / delta.abs())
        };
        // A diagonal is crossed whenever x - z passes an integer.
        let mut cuts = [next(x, dx), next(z, dz), next(x - z, dx - dz)];
        while lo < hi {
            let end = cuts.iter().fold(hi, |t, &(s, _)| t.min(s)).max(lo);
            let below = gap(end);
            if below <= 0. {
                let t = lo + (end - lo) * (above / (above - below));
                return Some((t as f32, at(t).1.norm()));
            }
            for (s, step) in &mut cuts {
                if *s <= end {
                    *s += *step;
                }
            }
            lo = end;
            above = below;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        constraints::{Cloth, ClothConfig, VehicleConfig},
        math::{Quat, PI, X},
        physics::{Body, Physics, Shape},
        terrain::{STAGE, VOID},
    };

    #[test]
    fn translated_rotated_triangles_match_rendered_mesh() {
        let mut g = Ground::new(VOID, 0);
        g.install_heightfield(&[
            2.,
            2.,
            11.,
            3.,
            -7.,
            2.,
            4.,
            PI * 0.5,
            0.,
            2.,
            4.,
            8.,
            f32::NAN,
        ])
        .unwrap();
        assert_eq!(g.kind, VOID);
        assert!(!g.is_flat());
        assert!((g.height(12., -8.5) - 6.).abs() < 1e-5);
        assert!((g.height(14., -7.5) - 7.).abs() < 1e-5);
        assert!((g.height(15., -9.) - 11.).abs() < 1e-5);
        let normal = v(-1.5, 1., 1.).norm();
        assert!(normal.dot(g.normal(12., -8.5, 0.1)) > 0.99999);
        let world = Physics::new();
        let start = v(12., 8., -8.5);
        let hit = world.cast_ray(&g, start, -Y, 2.001, None).unwrap();
        assert!((hit.distance - 2.).abs() < 1e-5);
        assert!(normal.dot(hit.normal) > 0.99999);
        assert!(world.cast_ray(&g, start, -Y, 1.99, None).is_none());
        assert!(world.cast_ray(&g, start + X * 5., -Y, 1e6, None).is_none());
    }

    #[test]
    fn long_rays_resolve_centimetre_ridges_from_both_sides() {
        let mut g = Ground::new(STAGE, 0);
        g.install_heightfield(&[2., 2., 0., 0., 0., 0.01, 1., 0., 1., 0., 0., 1.])
            .unwrap();
        assert!(!g.is_flat());
        let w = Physics::new();
        for (dir, distance) in [(X, 100.004), (-X, 99.994)] {
            let from = v(0., 0.9, 0.5) - dir * 100.;
            let hit = w.cast_ray(&g, from, dir, 200., None).unwrap();
            assert!((hit.distance - distance).abs() < 2e-5);
            assert!(hit.normal.dot(dir) < -0.99);
            assert!(w.cast_ray(&g, from, dir, distance - 0.001, None).is_none());
        }
    }

    #[test]
    fn invalid_packets_leave_the_previous_grid_intact() {
        let mut g = Ground::new(VOID, 0);
        let mut values = vec![1000., 1000., 0., 0., 0., 1., 1., 0.];
        values.resize(1_000_008, 3.);
        g.install_heightfield(&values).unwrap();
        assert_eq!(g.height(999., 999.), 3.);
        assert!(g.install_heightfield(&values[..1_000_007]).is_err());
        assert!(g.install_heightfield(&[]).is_err());
        for (index, value) in [
            (0, 1.),
            (1, 1001.),
            (1, 2.1),
            (2, f32::NAN),
            (5, 0.),
            (6, -1.),
            (7, f32::INFINITY),
            (8, f32::NAN),
        ] {
            let original = values[index];
            values[index] = value;
            assert!(g.install_heightfield(&values).is_err());
            values[index] = original;
        }
        assert_eq!(g.height(0., 0.), 3.);
    }

    #[test]
    fn suspension_rigid_bodies_and_cloth_land_on_one_finite_grid() {
        let mut g = Ground::new(VOID, 0);
        g.install_heightfield(&[2., 2., -10., 2., -10., 20., 20., 0., 0., 0., 0., 0.])
            .unwrap();
        let mut w = Physics::new();
        let car = w.add(Body::new(
            1,
            Y * 2.6,
            Quat::IDENTITY,
            Shape::Box(v(0.92, 0.28, 2.1)),
            1200.,
        ));
        let id = w.add_vehicle(car, VehicleConfig::default()).unwrap();
        let ball = w.add(Body::new(
            2,
            v(4., 3., 0.),
            Quat::IDENTITY,
            Shape::Sphere(0.25),
            1.,
        ));
        let outside = w.add(Body::new(
            3,
            v(12., -10001., 0.),
            Quat::IDENTITY,
            Shape::Sphere(0.25),
            1.,
        ));
        let cloth = Cloth::grid(
            v(-6., 3., 0.),
            X,
            v(0., 0., 1.),
            2,
            2,
            ClothConfig::default(),
        )
        .unwrap();
        let panel = w.add_cloth(cloth).unwrap();
        for _ in 0..180 {
            w.step(&g, 9.81);
        }
        let car = w.constraints.vehicles.get(id).unwrap();
        assert!(car.wheels().iter().all(|wheel| wheel
            .contact
            .is_some_and(|hit| hit.body == 0 && (hit.point.y - 2.).abs() < 1e-5)));
        assert!((w.bodies[ball].p.y - 2.25).abs() < 0.02);
        assert!(w.bodies[outside].p.y < -10015.);
        let sheet = w.constraints.cloths.get(panel).unwrap();
        assert!(sheet.contacts() > 0 && sheet.positions().iter().all(|p| p.y >= 2.));
    }
}
