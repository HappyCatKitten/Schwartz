use super::*;

/// A ray reports the first entry along its normalized world direction.
/// Terrain uses body zero. A ray beginning inside reports a distance of zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RayHit {
    pub body: usize,
    pub point: V3,
    pub normal: V3,
    pub distance: f32,
}

impl Physics {
    /// Cast over enabled spheres, oriented boxes and the ground. Ignore one
    /// body, usually the chassis. Terrain samples use the collision heightfield.
    pub fn cast_ray(
        &self,
        ground: &Ground,
        origin: V3,
        direction: V3,
        limit: f32,
        ignore: Option<usize>,
    ) -> Option<RayHit> {
        #[cfg(feature = "chaos_channels")]
        let filter = |id| {
            self.channels
                .allows(id, self.channels.ray_channel(ignore), true)
        };
        #[cfg(not(feature = "chaos_channels"))]
        let filter = |_| true;
        self.cast_filtered(ground, origin, direction, limit, ignore, filter)
    }

    /// Nearest blocking hit for a specific Unreal trace channel. Overlap and ignore responses pass through.
    #[cfg(feature = "chaos_channels")]
    pub fn cast_channel_ray(
        &self,
        ground: &Ground,
        origin: V3,
        direction: V3,
        limit: f32,
        ignore: Option<usize>,
        channel: u8,
    ) -> Option<RayHit> {
        if channel >= 64 {
            return None;
        }
        self.cast_filtered(ground, origin, direction, limit, ignore, |id| {
            self.channels.allows(id, channel, true)
        })
    }

    fn cast_filtered(
        &self,
        ground: &Ground,
        origin: V3,
        direction: V3,
        limit: f32,
        ignore: Option<usize>,
        accepts: impl Fn(usize) -> bool,
    ) -> Option<RayHit> {
        let length = direction.len();
        if !valid_vec(origin)
            || !length.is_finite()
            || length < 1e-8
            || !(0.0..=1.0e6).contains(&limit)
        {
            return None;
        }
        let dir = direction / length;
        let mut nearest = if ignore == Some(0) {
            None
        } else {
            terrain_ray(ground, origin, dir, limit)
        };
        let half = 0.5 * nearest.map_or(limit, |hit| hit.distance);
        // Sphere enclosing the finite segment. Include room for rounding on
        // endpoints, including at the edges of a streamed world.
        let margin = 1.0e-5 + (origin.abs().max_component() + limit) * (4.0 * f32::EPSILON);
        self.area_query(origin + dir * half, half + margin, |i| {
            if Some(i) == ignore || !accepts(i) {
                return;
            }
            if let Some((distance, normal)) = body_ray(
                &self.bodies[i],
                origin,
                dir,
                nearest.map_or(limit, |hit| hit.distance),
            ) {
                if nearest.is_some_and(|h| distance == h.distance && i > h.body) {
                    return;
                }
                nearest = Some(RayHit {
                    body: i,
                    point: origin + dir * distance,
                    normal,
                    distance,
                });
            }
        });
        nearest
    }
}

fn terrain_ray(g: &Ground, p: V3, d: V3, limit: f32) -> Option<RayHit> {
    #[cfg(feature = "chaos_heightfield")]
    if let Some(field) = &g.heightfield {
        let (distance, normal) = field.ray(p, d, limit)?;
        return Some(RayHit {
            body: 0,
            point: p + d * distance,
            normal,
            distance,
        });
    }
    if g.kind == VOID {
        return None;
    }
    let distance = if g.is_flat() {
        if p.y <= 0. {
            0.
        } else if d.y < 0. && -p.y / d.y <= limit {
            -p.y / d.y
        } else {
            return None;
        }
    } else {
        let above = |t: f32| {
            let at = p + d * t;
            at.y - g.height(at.x, at.z)
        };
        if above(0.) <= 0. {
            0.
        } else {
            // Include the ray endpoint. Wheel travel can be shorter than
            // the first step of a general camera-to-ground ray.
            let steps = ((d.horiz().len() * limit / 0.08).ceil() as usize).clamp(1, 4096);
            let mut lo = 0.;
            let mut hi = None;
            for k in 1..=steps {
                let t = limit * (k as f32 / steps as f32);
                if above(t) <= 0. {
                    hi = Some(t);
                    break;
                }
                lo = t;
            }
            let mut hi = hi?;
            for _ in 0..18 {
                let mid = 0.5 * (lo + hi);
                if above(mid) > 0. {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            hi
        }
    };
    let point = p + d * distance;
    Some(RayHit {
        body: 0,
        point,
        normal: g.normal(point.x, point.z, 0.12),
        distance,
    })
}

/// Segment direction must be normalized. Also used for cloth sweeps.
pub(super) fn body_ray(b: &Body, p: V3, d: V3, limit: f32) -> Option<(f32, V3)> {
    let dp = p - b.p;
    match b.shape {
        #[cfg(feature = "chaos_capsules")]
        Shape::Capsule(r, h) => crate::physics::capsule::ray(b, r, h, p, d, limit),
        Shape::Sphere(r) => {
            if dp.len2() <= r * r {
                return Some((0., if dp.len2() < 1e-16 { -d } else { dp.norm() }));
            }
            let forward = -dp.dot(d);
            if forward < 0. {
                return None;
            }
            let perpendicular = dp + d * forward;
            let discriminant = r * r - perpendicular.len2();
            if discriminant < 0. {
                return None;
            }
            let distance = (forward - discriminant.sqrt()).max(0.);
            (distance <= limit).then(|| (distance, (dp + d * distance).norm()))
        }
        Shape::Box(h) => {
            let origin = b.q.conjugate().rotate(dp);
            let dir = b.q.conjugate().rotate(d);
            let mut near = 0.;
            let mut far = limit;
            let mut normal = ZERO;
            let mut inside = f32::INFINITY;
            let mut closest = ZERO;
            for (i, &extent) in h.array().iter().enumerate() {
                let x = origin.array()[i];
                let v = dir.array()[i];
                if extent - x.abs() < inside {
                    inside = extent - x.abs();
                    closest = b.axes[i] * x.signum();
                }
                if v.abs() < 1e-9 {
                    if x.abs() > extent {
                        return None;
                    }
                    continue;
                }
                let near_plane = (-extent.copysign(v) - x) / v;
                if near_plane > near {
                    near = near_plane;
                    normal = b.axes[i] * -v.signum();
                }
                far = far.min((extent.copysign(v) - x) / v);
                if near > far {
                    return None;
                }
            }
            Some((near, if near == 0. { closest } else { normal }))
        }
    }
}
