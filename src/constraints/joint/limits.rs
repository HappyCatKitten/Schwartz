//! Twist about the joint X axis and swing in its Y/Z plane, in radians.
//! Angular impulses use the same inertias and break budget as ordinary joints.
use super::*;

#[derive(Clone, Copy, Default)]
struct Stop {
    axis: V3,
    target: f32,
    lambda: f32,
    unilateral: bool,
}

pub(super) struct Limits {
    pub(super) basis: [V3; 3],
    pub(super) range: V3,
    rows: [Stop; 3],
    count: usize,
}

impl Physics {
    /// Capture the reference frame at installation. Zero locks an axis,
    /// pi leaves it free. The local frame follows the second body.
    pub fn limit_ball_joint(&mut self, id: u32, x: V3, y: V3, range: V3) -> Result<(), String> {
        if !valid_vec(x)
            || !valid_vec(y)
            || x.len2() < 1e-10
            || y.len2() < 1e-10
            || !range.array().into_iter().all(|a| (0.0..=PI).contains(&a))
        {
            return Err("invalid joint frame or angular range".into());
        }
        let x = x.norm();
        let z = x.cross(y.norm());
        if z.len2() < 1e-8 {
            return Err("parallel joint axes".into());
        }
        let z = z.norm();
        let joint = self.constraints.joints.get_mut(id).ok_or("missing joint")?;
        if joint.desc.kind != JointKind::Ball {
            return Err("expected a ball joint".into());
        }
        if range.x == 0. && joint.motor.is_some() {
            return Err("disable twist motor before locking its axis".into());
        }
        let inverse = self.bodies[joint.desc.b.body].q.conjugate();
        joint.limits = Some(Limits {
            basis: [x, z.cross(x), z].map(|u| inverse.rotate(u)),
            range,
            count: 0,
            rows: [Stop::default(); 3],
        });
        Ok(())
    }

    pub fn joint_angles(&self, id: u32) -> Option<V3> {
        let joint = self.constraints.joints.get(id)?;
        let a = self.bodies.get(joint.desc.a.body)?;
        let b = self.bodies.get(joint.desc.b.body)?;
        Some(joint.limits.as_ref()?.angles(a, b, joint.relative).0)
    }
}

impl Limits {
    fn angles(&self, a: &Body, b: &Body, rest: Quat) -> (V3, [V3; 3]) {
        let axes = self.basis.map(|u| b.q.rotate(u));
        let diff = a.q * (b.q * rest).conjugate();
        let q = diff.xyz * diff.w.signum();
        let [x, y, z] = axes.map(|axis| axis.dot(q));
        let w = diff.w.abs();
        // Extract twist by projecting the quaternion onto the X/W plane,
        // then remove it to get the shortest swing from the rest axis.
        let t = x.hypot(w);
        let (sy, sz) = if t > 1e-6 {
            ((y * w - z * x) / t, (z * w + y * x) / t)
        } else {
            (y, z)
        };
        let length = sy.hypot(sz);
        let scale = if length > 1e-6 {
            2. * length.atan2(t) / length
        } else {
            2.
        };
        (v(2. * x.atan2(w), sy * scale, sz * scale), axes)
    }

    fn row(&mut self, axis: V3, angle: f32, max: f32, velocity: V3) {
        if max >= PI {
            return;
        }
        let (axis, error) = if max > 0. {
            let sign = if angle.abs() > 1e-6 {
                angle.signum()
            } else {
                velocity.dot(axis).signum()
            };
            (axis * sign, angle.abs() - max)
        } else {
            (axis, angle)
        };
        // A body inside the permitted arc may approach its edge this tick.
        // On return the stop must release rather than sticking at the limit.
        let target = if max > 0. && error < 0. {
            -error / STEP
        } else {
            (-0.25 * error / STEP).clamp(-8., 8.)
        };
        self.rows[self.count] = Stop {
            axis,
            target,
            lambda: 0.,
            unilateral: max > 0.,
        };
        self.count += 1;
    }

    pub(super) fn prepare(&mut self, a: &Body, b: &Body, rest: Quat) {
        self.count = 0;
        let (angle, [x, y, z]) = self.angles(a, b, rest);
        let spin = a.spin - b.spin;
        let range = self.range;
        self.row(x, angle.x, range.x, spin);
        if range.y > 0. && range.y < PI && range.z > 0. && range.z < PI {
            // Elliptical swing cone. Use its normal so tangent motion stays free.
            let (mut sy, mut sz) = (angle.y, angle.z);
            if sy.abs() + sz.abs() < 1e-6 {
                sy = spin.dot(y) * STEP;
                sz = spin.dot(z) * STEP;
            }
            let normal = y * (sy / (range.y * range.y)) + z * (sz / (range.z * range.z));
            if normal.len2() > 1e-16 {
                let axis = normal.norm();
                let radius = (axis.dot(y) * range.y).hypot(axis.dot(z) * range.z);
                self.row(
                    axis,
                    axis.dot(y) * angle.y + axis.dot(z) * angle.z,
                    radius,
                    spin,
                );
            }
        } else {
            self.row(y, angle.y, range.y, spin);
            self.row(z, angle.z, range.z, spin);
        }
    }

    pub(super) fn solve(
        &mut self,
        bodies: &mut [Body],
        a: usize,
        b: usize,
        net: &mut V3,
        limit: f32,
    ) -> bool {
        for row in &mut self.rows[..self.count] {
            let axis = row.axis;
            let response = bodies[a].inertia(axis) + bodies[b].inertia(axis);
            let inverse = axis.dot(response);
            if inverse <= 1e-14 {
                continue;
            }
            let rate = axis.dot(bodies[a].spin - bodies[b].spin);
            let mut lambda = row.lambda + (row.target - rate) / inverse;
            if row.unilateral {
                lambda = lambda.min(0.);
            }
            let mut next = *net + axis * (lambda - row.lambda);
            let broken = next.len2() > limit * limit;
            if broken {
                next = next.norm() * limit;
            }
            let delta = next - *net;
            bodies[a].spin += bodies[a].inertia(delta);
            bodies[b].spin -= bodies[b].inertia(delta);
            *net = next;
            row.lambda = lambda;
            if broken {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(range: V3) -> (Physics, usize, u32) {
        let mut world = Physics::new();
        let i = world.add(Body::new(0, ZERO, Quat::IDENTITY, Shape::Sphere(0.2), 1.));
        let j = world
            .add_joint(JointDesc::ball(Anchor::new(i, ZERO), Anchor::world(ZERO)))
            .unwrap();
        world.limit_ball_joint(j, X, Y, range).unwrap();
        (world, i, j)
    }
    #[test]
    fn twist_stop_releases_on_reversal() {
        let (mut w, i, j) = pair(v(0.4, 0., 0.));
        let ground = Ground::new(VOID, 0);
        w.bodies[i].spin = v(4., 2., -5.);
        for _ in 0..50 {
            w.step(&ground, 0.);
        }
        let angle = w.joint_angles(j).unwrap();
        assert!((0.36..=0.41).contains(&angle.x), "{angle:?}");
        assert!(angle.y.abs() + angle.z.abs() < 0.01);
        w.bodies[i].spin = -2. * X;
        for _ in 0..15 {
            w.step(&ground, 0.);
        }
        assert!(w.joint_angles(j).unwrap().x.abs() < 0.14);
    }
    #[test]
    fn elliptical_cone_and_invalid_frames() {
        let (mut w, i, j) = pair(v(PI, 0.28, 0.55));
        assert!(w.limit_ball_joint(j, X, -X, ZERO).is_err());
        assert!(w.limit_ball_joint(j, X, Y, v(0., -1., 0.)).is_err());
        w.bodies[i].spin = v(0., 4., 4.);
        for _ in 0..80 {
            w.step(&Ground::new(VOID, 0), 0.);
            let a = w.joint_angles(j).unwrap();
            assert!((a.y / 0.28).hypot(a.z / 0.55) < 1.07, "{a:?}");
        }
    }
    #[test]
    fn capped_reaction_breaks_limited_joint() {
        let (mut w, i, j) = pair(ZERO);
        w.constraints
            .joints
            .get_mut(j)
            .unwrap()
            .set_limits(f32::INFINITY, 0.001)
            .unwrap();
        w.bodies[i].spin = 10. * X;
        w.step(&Ground::new(VOID, 0), 0.);
        assert!(w.constraints.joints.get(j).unwrap().broken());
        assert!(w.bodies[i].spin.x > 9.);
    }
}
