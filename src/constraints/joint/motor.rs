//! Damped twist-rate drive. The torque budget belongs to one fixed step.
use super::*;

pub(super) struct Motor {
    speed: f32,
    damping: f32,
    cap: f32,
    acceleration: bool,
    pub(super) impulse: f32,
}

impl Physics {
    /// Set spin of A relative to B about the hinge or joint-frame X axis.
    /// A zero cap is unrestricted. A zero damping coefficient removes the drive.
    /// In acceleration mode both the gain and the cap are per unit inertia.
    pub fn set_twist_motor(
        &mut self,
        id: u32,
        speed: f32,
        damping: f32,
        cap: f32,
        acceleration: bool,
    ) -> Result<(), String> {
        if !(-1e5..=1e5).contains(&speed)
            || !(0.0..=1e15).contains(&damping)
            || !(0.0..=1e15).contains(&cap)
        {
            return Err("invalid twist motor target, damping or cap".into());
        }
        let joint = self.constraints.joints.get_mut(id).ok_or("missing joint")?;
        if damping == 0. {
            joint.motor = None;
            return Ok(());
        }
        if !matches!(joint.desc.kind, JointKind::Hinge(_))
            && !joint
                .limits
                .as_ref()
                .is_some_and(|limits| limits.range.x > 0.)
        {
            return Err("twist motor requires a hinge or a movable framed twist axis".into());
        }
        joint.motor = Some(Motor {
            speed,
            damping,
            cap,
            acceleration,
            impulse: 0.,
        });
        Ok(())
    }
}

impl Motor {
    pub(super) fn solve(
        &mut self,
        bodies: &mut [Body],
        a: usize,
        b: usize,
        local: V3,
        net: &mut V3,
        limit: f32,
    ) -> bool {
        let axis = bodies[b].q.rotate(local).norm();
        let inverse = axis.dot(bodies[a].inertia(axis) + bodies[b].inertia(axis));
        if inverse <= 1e-14 {
            return false;
        }
        let dt = if self.acceleration {
            STEP / inverse
        } else {
            STEP
        };
        let rate = axis.dot(bodies[a].spin - bodies[b].spin);
        // Implicit damping uses the final relative velocity. Subtract this
        // row's previous contribution so extra solver iterations do not
        // multiply the motor strength or its available torque.
        let gain = self.damping * dt;
        let mut next = (self.speed - rate + inverse * self.impulse) / (inverse + gain.recip());
        if self.cap > 0. {
            next = next.clamp(-self.cap * dt, self.cap * dt);
        }
        let mut total = *net + axis * (next - self.impulse);
        let broken = total.len2() > limit * limit;
        if broken {
            total = total.norm() * limit;
        }
        let change = total - *net;
        bodies[a].spin += bodies[a].inertia(change);
        bodies[b].spin -= bodies[b].inertia(change);
        *net = total;
        self.impulse = next;
        broken
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rotor(hinge: bool) -> (Physics, usize, u32) {
        let mut p = Physics::new();
        let body = p.add(Body::new(0, ZERO, Quat::IDENTITY, Shape::Sphere(0.5), 1.));
        let a = Anchor::new(body, ZERO);
        let b = Anchor::world(ZERO);
        let desc = if hinge {
            JointDesc::hinge(a, b, Y)
        } else {
            JointDesc::ball(a, b)
        };
        let id = p.add_joint(desc).unwrap();
        (p, body, id)
    }
    #[test]
    fn torque_cap_is_for_the_entire_step() {
        let (mut p, i, j) = rotor(true);
        p.set_twist_motor(j, 10., 1000., 0.9, false).unwrap();
        p.step(&Ground::new(VOID, 0), 0.);
        let impulse = p.constraints.joints.get(j).unwrap().angular_impulse();
        assert!((impulse - 0.9 * STEP).abs() < 1e-6);
        assert!((p.bodies[i].spin.y - 9. * STEP).abs() < 1e-4);
        p.set_twist_motor(j, -10., 1000., 1., true).unwrap();
        p.bodies[i].spin = ZERO;
        p.step(&Ground::new(VOID, 0), 0.);
        assert!((p.bodies[i].spin.y + STEP).abs() < 1e-4);
    }
    #[test]
    fn stops_reverse_and_motor_breakage() {
        let (mut p, i, j) = rotor(false);
        assert!(p.set_twist_motor(j, 3., 100., 0., true).is_err());
        p.limit_ball_joint(j, Z, X, v(0.4, 0., 0.)).unwrap();
        p.set_twist_motor(j, 3., 100., 0., true).unwrap();
        let floor = Ground::new(VOID, 0);
        for _ in 0..45 {
            p.step(&floor, 0.);
        }
        assert!((p.joint_angles(j).unwrap().x - 0.4).abs() < 0.01);
        assert!(p.bodies[i].spin.z.abs() < 0.01);
        p.set_twist_motor(j, -3., 100., 0., true).unwrap();
        for _ in 0..10 {
            p.step(&floor, 0.);
        }
        assert!(p.joint_angles(j).unwrap().x < 0.2);
        let joint = p.constraints.joints.get_mut(j).unwrap();
        joint.set_limits(f32::INFINITY, 0.001).unwrap();
        p.set_twist_motor(j, 8., 100., 0., false).unwrap();
        p.step(&floor, 0.);
        let joint = p.constraints.joints.get(j).unwrap();
        assert!(joint.broken());
        assert!((joint.angular_impulse() - 0.001).abs() < 1e-6);
    }
    #[test]
    fn paired_rotors_conserve_momentum_and_brake() {
        let mut p = Physics::new();
        let [a, b] =
            [-1., 1.].map(|x| p.add(Body::new(0, X * x, Quat::IDENTITY, Shape::Sphere(0.5), 1.)));
        let j = p
            .add_joint(JointDesc::hinge(Anchor::new(a, X), Anchor::new(b, -X), X))
            .unwrap();
        assert!(p.set_twist_motor(j, f32::NAN, 1., 1., true).is_err());
        assert!(p.set_twist_motor(j, 1., 1., -1., true).is_err());
        let floor = Ground::new(VOID, 0);
        for target in [6., 0.] {
            p.set_twist_motor(j, target, 200., 0., true).unwrap();
            for _ in 0..20 {
                p.step(&floor, 0.);
            }
            assert!((p.bodies[a].spin.x - 0.5 * target).abs() < 0.01);
            assert!((p.bodies[b].spin.x + 0.5 * target).abs() < 0.01);
        }
    }
}
