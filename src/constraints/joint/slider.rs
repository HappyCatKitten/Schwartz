//! A prismatic joint locks relative rotation and two transverse directions.
//! Its optional axial stops can push, but never pull a departing body.
use super::*;

impl JointDesc {
    /// World-space rail at creation. Travel is the distance from the reference
    /// pose to either stop in metres. None means unbounded motion.
    pub fn slider(a: Anchor, b: Anchor, axis: V3, travel: Option<f32>) -> Self {
        Self {
            kind: JointKind::Slider { axis, travel },
            ..Self::ball(a, b)
        }
    }
}

impl Joint {
    pub(super) fn prepare_guide(&mut self, a: &Body, b: &Body, offset: V3) {
        // Use the fixed body as the guide when possible. For two moving
        // bodies the rail follows B. Shift its force application point to
        // the carriage, so a rotating guide carries the carriage with it.
        self.last_axis = if a.dynamic() {
            b.q.rotate(self.axis_b)
        } else {
            a.q.rotate(self.axis_a)
        }
        .norm();
        self.slide = offset.dot(self.last_axis);
        let along = self.last_axis * self.slide;
        if a.dynamic() {
            self.rb += along;
        } else {
            self.ra -= along;
        }
        self.point = (a.p + self.ra + b.p + self.rb) * 0.5;
    }

    pub(super) fn slide_reaction(&mut self, velocity: V3, travel: f32) -> (V3, bool) {
        let residual = self.linear.target - velocity;
        let mut next = self.linear.impulse;
        let mut speed = velocity;
        for row in &self.linear.rows[..2] {
            let increment = residual.dot(row.axis) * row.mass;
            next += row.axis * increment;
            speed += row.response * increment;
        }
        // The last factored row changes axial speed without disturbing the
        // transverse solve. Remove its previous impulse before projecting
        // the free velocity onto the range allowed by both stops this tick.
        let row = self.linear.rows[2];
        let rate = speed.dot(self.last_axis);
        let free = rate - next.dot(self.last_axis) / row.mass;
        let at = self.slide.clamp(-travel, travel);
        let target = free.clamp((-travel - at) / STEP, (travel - at) / STEP);
        next += row.axis * ((target - rate) * row.mass);
        self.linear.finish(next, self.desc.break_impulse)
    }

    pub(in crate::constraints) fn project_stop(&self, bodies: &mut [Body]) {
        let JointKind::Slider {
            travel: Some(travel),
            ..
        } = self.desc.kind
        else {
            return;
        };
        if self.broken || self.linear.count != 3 {
            return;
        }
        // Earlier guides may already have moved either body. The solver
        // leaves orientations unchanged, so the prepared rail axis is valid
        // but the signed distance must use the current anchor positions.
        let (a, b) = (self.desc.a.body, self.desc.b.body);
        let pa = bodies[a].p + bodies[a].q.rotate(self.desc.a.local);
        let pb = bodies[b].p + bodies[b].q.rotate(self.desc.b.local);
        let slide = (pa - pb).dot(self.last_axis);
        if slide.abs() <= travel {
            return;
        }
        let (ma, mb) = (bodies[a].inv_mass, bodies[b].inv_mass);
        let delta = self.last_axis * ((slide.clamp(-travel, travel) - slide) / (ma + mb));
        bodies[a].p += delta * ma;
        bodies[b].p -= delta * mb;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cart(p: V3, mass: f32) -> Body {
        Body::new(1, p, Quat::IDENTITY, Shape::Sphere(0.2), mass)
    }
    fn guide(axis: V3, travel: Option<f32>, world_first: bool) -> (Physics, usize, u32) {
        let mut world = Physics::new();
        let body = world.add(cart(ZERO, 1.));
        let local = Anchor::new(body, ZERO);
        let fixed = Anchor::world(ZERO);
        let (a, b) = if world_first {
            (fixed, local)
        } else {
            (local, fixed)
        };
        let id = world
            .add_joint(JointDesc::slider(a, b, axis, travel))
            .unwrap();
        (world, body, id)
    }
    fn advance(p: &mut Physics, count: usize, gravity: f32) {
        let g = Ground::new(VOID, 0);
        for _ in 0..count {
            p.step(&g, gravity);
        }
    }

    #[test]
    fn free_inclined_slide_removes_sideways_motion_and_spin() {
        let axis = (X + Z).norm();
        let (mut p, i, j) = guide(axis, None, false);
        p.bodies[i].velocity = axis * 2. + Y;
        p.bodies[i].spin = v(2., 3., 1.);
        advance(&mut p, 90, 0.);
        let cart = p.bodies[i];
        assert!((cart.p.dot(axis) - 1.96).abs() < 0.01);
        assert!(cart.p.cross(axis).len() < 1e-5);
        assert!(cart.spin.len() < 1e-5 && cart.q.xyz.len() < 1e-5);
        assert!(p.constraints.joints.get(j).unwrap().impulse() < 1e-5);
    }

    #[test]
    fn gravity_hits_stop_and_reversal_releases_both_world_endpoint_orders() {
        for first in [false, true] {
            let (mut p, i, _) = guide(3. * Y, Some(0.5), first);
            advance(&mut p, 90, 9.81);
            assert!((p.bodies[i].p.y + 0.5).abs() < 1e-5);
            assert!(p.bodies[i].velocity.len() < 1e-5);
            p.bodies[i].velocity = 6. * Y;
            advance(&mut p, 25, 0.);
            assert!((p.bodies[i].p.y - 0.5).abs() < 1e-5);
            assert!(p.bodies[i].velocity.len() < 1e-5);
        }
    }

    #[test]
    fn unequal_masses_share_stop_response_without_adding_momentum() {
        let mut p = Physics::new();
        let a = p.add(cart(-X, 1.));
        let b = p.add(cart(X, 3.));
        p.add_joint(JointDesc::slider(
            Anchor::new(a, X),
            Anchor::new(b, -X),
            X,
            Some(0.05),
        ))
        .unwrap();
        p.bodies[a].velocity = -12. * X;
        p.bodies[b].velocity = 4. * X;
        advance(&mut p, 1, 0.);
        let (a, b) = (p.bodies[a], p.bodies[b]);
        assert!((b.p.x - a.p.x - 2.05).abs() < 1e-5);
        assert!((a.p.x + 3. * b.p.x - 2.).abs() < 1e-5);
        assert!((a.velocity + 3. * b.velocity).len() < 1e-5);
        assert!((a.velocity - b.velocity).len() < 1e-5);
    }

    #[test]
    fn parallel_guides_project_the_same_overshoot_only_once() {
        for direction in [-1., 1.] {
            let (mut p, i, _) = guide(X, Some(0.02), false);
            // Same carriage on a second rail with reversed endpoint order
            // and an offset attachment. Both see the same initial travel.
            p.add_joint(JointDesc::slider(
                Anchor::world(Y),
                Anchor::new(i, Y),
                X,
                Some(0.02),
            ))
            .unwrap();
            p.bodies[i].p = X * (direction * 0.15);
            advance(&mut p, 1, 0.);
            let position = p.bodies[i].p;
            assert!((position.x - direction * 0.02).abs() < 1e-6, "{position:?}");
            assert!(p.bodies[i].velocity.len() < 1e-6);
        }
    }

    #[test]
    fn late_fracture_does_not_leave_an_early_stop_correction() {
        let (mut p, i, slider) = guide(X, Some(0.02), false);
        p.constraints
            .joints
            .get_mut(slider)
            .unwrap()
            .set_limits(0.1, f32::INFINITY)
            .unwrap();
        p.bodies[i].p = 0.15 * X;
        // The first pass finds a stationary carriage. The weld then pulls it
        // outwards, breaking the slider on the following velocity iteration.
        p.add_joint(JointDesc::weld(
            Anchor::new(i, ZERO),
            Anchor::world(0.3 * X),
        ))
        .unwrap();
        advance(&mut p, 1, 0.);
        assert!(p.constraints.joints.get(slider).unwrap().broken());
        assert_eq!(p.bodies[i].p, 0.15 * X);
        assert!(p.bodies[i].velocity.x > 0.);
    }

    #[test]
    fn axial_impulse_breaks_before_position_projection() {
        let (mut p, i, j) = guide(X, Some(0.02), false);
        p.constraints
            .joints
            .get_mut(j)
            .unwrap()
            .set_limits(1., f32::INFINITY)
            .unwrap();
        p.bodies[i].velocity = 10. * X;
        advance(&mut p, 1, 0.);
        let joint = p.constraints.joints.get(j).unwrap();
        assert!(joint.broken());
        assert!((joint.impulse() - 1.).abs() < 1e-5);
        assert!(p.bodies[i].p.x > 0.1 && p.bodies[i].velocity.x > 8.9);
    }

    #[test]
    fn reject_invalid_axis_and_travel() {
        let (mut p, i, _) = guide(Y, None, false);
        for (axis, d) in [
            (ZERO, None),
            (X, Some(0.)),
            (Z, Some(-0.2)),
            (Y, Some(f32::NAN)),
        ] {
            assert!(p
                .add_joint(JointDesc::slider(
                    Anchor::new(i, ZERO),
                    Anchor::world(ZERO),
                    axis,
                    d
                ))
                .is_err());
        }
    }

    #[cfg(feature = "checkpoint")]
    #[test]
    fn saved_slider_retains_rest_frame_and_limits() {
        use crate::checkpoint::codec::{Reader, Writer};
        for travel in [None, Some(0.51)] {
            let (mut p, i, j) = guide(Z, travel, true);
            p.bodies[i].velocity = 2. * Z;
            advance(&mut p, 10, 0.);
            let mut out = Writer(Vec::new());
            let joint = p.constraints.joints.get(j).unwrap();
            joint.write_joint(&mut out, &p).unwrap();
            let mut restored = Physics::new();
            restored.add(p.bodies[i]);
            let mut reader = Reader(&out.0);
            let id = restored.read_joint(&mut reader).unwrap();
            reader.end().unwrap();
            assert_eq!(
                restored.constraints.joints.get(id).unwrap().desc(),
                joint.desc()
            );
            advance(&mut restored, 50, 0.);
            advance(&mut p, 50, 0.);
            assert_eq!(p.bodies[i], restored.bodies[i]);
        }
    }
}
