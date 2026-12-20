//! Map imported rigid bodies onto the ordinary gameplay physics world.
//! The importer supplies metres, kilograms, seconds and radians per second.
use super::{Body, Game, Shape, STEP};
use crate::{
    constraints::{Anchor, JointDesc},
    math::{Quat, V3},
    physics::MotionProfile,
    scene::{
        kind::{POINT, SPAWN},
        DYNAMIC, FIXED, GHOST, STILL,
    },
};

/// Local transforms of one or more render meshes relative to the centre of mass.
pub(super) struct Binding {
    first: usize,
    parts: Vec<(V3, Quat)>,
    parked: (f32, V3),
}

impl Binding {
    fn sync(&self, transforms: &mut [(V3, Quat)], hidden: &mut [bool]) {
        let (p, q) = transforms[self.first];
        for (part, &(local, rotation)) in self.parts.iter().enumerate() {
            let i = self.first + part;
            transforms[i] = (p + q.rotate(local), q * rotation);
            hidden[i] = hidden[self.first];
        }
    }
}

pub(super) fn index(x: f32) -> Result<usize, String> {
    if !(0.0..=16_777_215.).contains(&x) || x.fract() != 0. {
        return Err("expected a nonnegative integer index".into());
    }
    Ok(x as usize)
}

fn flag(x: f32) -> Result<bool, String> {
    match x {
        0. => Ok(false),
        1. => Ok(true),
        _ => Err("expected flag 0 or 1".into()),
    }
}

impl Game {
    pub(super) fn check_profile(&self, row: &[f32], size: usize) -> Result<(), String> {
        if row.len() != size || !row.iter().all(|n| n.is_finite()) {
            return Err(format!("expected {size} finite physics values"));
        }
        if self.state.time != 0. || self.time_remaining != 0. || self.state.thrown != 0 {
            return Err("install physics profiles before starting the game".into());
        }
        Ok(())
    }

    /// Install one proxy for a contiguous group of ghost meshes. Returns its
    /// persistent Physics slot. The original Scene is never changed.
    ///
    /// Row: first actor index, count, shape (1 box, 2 sphere, 3 capsule), half extents XYZ
    /// (radius in X, capsule segment half-length in Y), scaled local offset XYZ, mass (0 fixed), friction,
    /// restitution, gravity flag, linear and angular damping, velocity XYZ, spin XYZ.
    pub fn chaos_body(&mut self, row: &[f32]) -> Result<usize, String> {
        self.check_profile(row, 21)?;
        let first = index(row[0])?;
        let count = index(row[1])?;
        let parts = self
            .actors
            .get_mut(first..first + count)
            .filter(|parts| !parts.is_empty())
            .ok_or("invalid actor range for imported body")?;
        if parts.iter().any(|a| {
            a.body != GHOST
                || a.action != STILL
                || !a.is_visible()
                || matches!(a.kind, POINT | SPAWN)
                || !a.pos.finite()
                || !a.rot.finite()
        }) {
            return Err("each part must be a visible, still ghost mesh with no other proxy".into());
        }

        let half = V3::from(&row[3..6]);
        let shape = match row[2] {
            1. if half.min_component() >= 0.0001 && half.max_component() <= 1e6 => Shape::Box(half),
            2. if (0.0001..=1e6).contains(&half.x) => Shape::Sphere(half.x),
            #[cfg(feature = "chaos_capsules")]
            3. if (0.0001..=1e6).contains(&half.x) && (0.0001..=1e6).contains(&half.y) => {
                Shape::Capsule(half.x, half.y)
            }
            _ => {
                return Err("expected enabled collider with dimensions in [0.0001, 1000000]".into())
            }
        };
        let offset = V3::from(&row[6..9]);
        let mass = row[9];
        if (mass != 0. && !(0.0001..=1e9).contains(&mass))
            || !(0.0..=4.).contains(&row[10])
            || !(0.0..=1.).contains(&row[11])
        {
            return Err("invalid mass, friction or restitution".into());
        }
        flag(row[12])?;
        if row[13] < 0. || row[14] < 0. || row[15..].iter().any(|x| x.abs() > 1e6) {
            return Err("invalid damping, velocity or spin".into());
        }
        let origin = parts[0].pos;
        let q = Quat::euler(parts[0].rot);
        let center = origin + q.rotate(offset);
        if offset.abs().max_component() > 1e6
            || !center.finite()
            || center.abs().max_component() > 1e6
        {
            return Err("body centre or offset out of range".into());
        }
        let mut body = Body::new(first, center, q, shape, mass);
        body.offset = offset;
        body.friction = row[10];
        body.restitution = row[11];
        body.profile = Some(MotionProfile {
            gravity_scale: row[12],
            linear_retention: (1. - STEP * row[13]).max(0.),
            angular_retention: (1. - STEP * row[14]).max(0.),
        });
        if body.dynamic() {
            body.velocity = V3::from(&row[15..18]);
            body.spin = V3::from(&row[18..21]);
            let inverse = q.conjugate();
            let locals = parts
                .iter()
                .map(|a| {
                    (
                        inverse.rotate(a.pos - origin) - offset,
                        inverse * Quat::euler(a.rot),
                    )
                })
                .collect();
            self.bindings.push(Binding {
                first,
                parts: locals,
                parked: (0., crate::math::ZERO),
            });
            // Interpolate the body centre, then reconstruct all parts with
            // the same orientation. Interpolating each pivot would shear it.
            self.poses[first] = (center, q);
            self.previous[first] = (center, q);
        }
        for part in parts {
            part.body = if body.dynamic() { DYNAMIC } else { FIXED };
        }
        Ok(self.physics.add(body))
    }

    #[cfg(feature = "chaos_vehicles")]
    pub(super) fn restore_chassis(&mut self, body: &Body) {
        let first = body.actor;
        self.poses[first] = (body.p, body.q);
        self.previous[first] = self.poses[first];
        self.transforms[first] = self.poses[first];
        self.hidden[first] = false;
        if let Some(binding) = self.bindings.iter().find(|b| b.first == first) {
            binding.sync(&mut self.transforms, &mut self.hidden);
        }
    }

    pub(super) fn sync_chaos(&mut self) {
        for binding in &self.bindings {
            binding.sync(&mut self.transforms, &mut self.hidden);
        }
    }

    /// Pause or resume an imported dynamic rigid body without changing its
    /// collider, channel responses, actor slots or broad-phase identity.
    pub fn chaos_set_simulating(&mut self, id: usize, enabled: bool) -> Result<(), String> {
        let body = self
            .physics
            .bodies
            .get_mut(id)
            .filter(|b| b.enabled && b.profile.is_some())
            .ok_or("expected an active imported body")?;
        let binding = self
            .bindings
            .iter_mut()
            .find(|b| b.first == body.actor)
            .ok_or("expected an initially dynamic imported body")?;
        let constraints = &self.physics.constraints;
        if constraints.joints.iter().any(|(_, joint)| {
            let d = joint.desc();
            d.a.body == id || d.b.body == id
        }) || constraints.vehicles.iter().any(|(_, car)| car.body() == id)
            || constraints.cloths.iter().any(|(_, cloth)| {
                cloth
                    .anchors()
                    .iter()
                    .flatten()
                    .any(|anchor| anchor.body == id)
            })
        {
            return Err("cannot change simulation on a constrained body".into());
        }
        if body.dynamic() == enabled {
            return Ok(());
        }
        // Persistent slots are appended in ascending order. Keep the same
        // traversal order after any number of freeze and resume operations.
        let moving = &mut self.physics.moving;
        match (enabled, moving.binary_search(&id)) {
            (true, Err(index)) if binding.parked.0 > 0. => moving.insert(index, id),
            (false, Ok(index)) if binding.parked.0 == 0. => {
                moving.remove(index);
            }
            _ => return Err("inconsistent imported body registration".into()),
        }
        body.swap_mass_properties(&mut binding.parked);
        let (p, q, extent) = (body.p, body.q, body.extent);
        // Commit the current physics pose, including any mesh pivot offset.
        self.previous[binding.first] = (p, q);
        self.poses[binding.first] = (p, q);
        self.transforms[binding.first] = (p, q);
        binding.sync(&mut self.transforms, &mut self.hidden);
        // A sleeping stack may have lost its fixed support.
        for &idx in moving.iter() {
            let other = &mut self.physics.bodies[idx];
            if other.sleep != 0
                && ((other.p - p).abs() - extent - other.extent).max_component() <= 0.05
            {
                other.sleep = 0;
            }
        }
        Ok(())
    }

    /// Row: body A, body B (either can be 0 for world), kind (1 weld, 2 ball, 3 hinge), world
    /// anchor XYZ, world axis XYZ, break impulse, break angular impulse and
    /// disable-collision flag. Zero break thresholds mean no limit. Sliders
    /// (kind 4) append symmetric travel in metres, or -1 for no stop.
    pub fn chaos_joint(&mut self, row: &[f32]) -> Result<u32, String> {
        let size = 12;
        #[cfg(feature = "chaos_sliders")]
        let size = if row.get(2) == Some(&4.) { 13 } else { size };
        self.check_profile(row, size)?;
        let a = index(row[0])?;
        let b = index(row[1])?;
        // Unreal can author either endpoint as the world. The common path
        // keeps the world in slot B and never suppresses terrain contacts.
        let (a, b) = if a == 0 { (b, a) } else { (a, b) };
        let point = V3::from(&row[3..6]);
        if a == 0 || point.abs().max_component() > 1e6 || row[9] < 0. || row[10] < 0. {
            return Err("invalid primary body, anchor or break threshold".into());
        }
        let disabled = flag(row[11])?;
        let anchor = |slot: usize| -> Result<Anchor, String> {
            if slot == 0 {
                return Ok(Anchor::world(point));
            }
            let body = self
                .physics
                .bodies
                .get(slot)
                .filter(|b| b.profile.is_some())
                .ok_or("unknown imported physics body")?;
            if !body.dynamic() && self.bindings.iter().any(|b| b.first == body.actor) {
                return Err("cannot constrain a paused body".into());
            }
            Ok(Anchor::new(slot, body.q.conjugate().rotate(point - body.p)))
        };
        let first = anchor(a)?;
        let second = anchor(b)?;
        let mut joint = match row[2] {
            1. => JointDesc::weld(first, second),
            2. => JointDesc::ball(first, second),
            3. => JointDesc::hinge(first, second, V3::from(&row[6..9])),
            #[cfg(feature = "chaos_sliders")]
            4. => JointDesc::slider(
                first,
                second,
                V3::from(&row[6..9]),
                (row[12] != -1.).then_some(row[12]),
            ),
            _ => return Err("unsupported joint type".into()),
        };
        if row[9] > 0. {
            joint.break_impulse = row[9];
        }
        if row[10] > 0. {
            joint.break_angular_impulse = row[10];
        }
        let id = self.physics.add_joint(joint)?;
        if disabled && b != 0 {
            self.physics.exclude_joint_pair(a, b, id);
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::{v, X, Y, Z, ZERO},
        player::Input,
        scene::{field, kind::BOX, Actor, Camera, Scene, MAX_ACTORS},
        terrain::VOID,
    };

    fn scene(points: &[V3]) -> Scene {
        let mut scene = Scene::blank(VOID, 0);
        scene.settings[field::GRAVITY] = 9.;
        scene.settings[field::WATER_ON] = 0.;
        for &p in points {
            let mut part = Actor::new(BOX, p);
            part.body = GHOST;
            scene.spawn(part).unwrap();
        }
        scene
    }

    fn body(first: usize, mass: f32) -> [f32; 21] {
        let mut desc = [0.; 21];
        desc[0] = first as f32;
        desc[1..6].copy_from_slice(&[1., 1., 0.5, 0.5, 0.5]);
        desc[9..13].copy_from_slice(&[mass, 0.4, 0.3, 1.]);
        desc
    }

    fn joint(a: usize, b: usize, kind: f32) -> [f32; 12] {
        [a as f32, b as f32, kind, 0., 0., 0., 0., 1., 0., 0., 0., 1.]
    }

    fn near(a: V3, b: V3) {
        assert!((a - b).len() < 1e-5, "{a:?} differs from {b:?}");
    }

    #[test]
    fn simulation_toggle_keeps_part_offsets_and_restores_exact_inertia() {
        let scene = scene(&[5. * Y, 5. * Y + X]);
        let mut game = Game::new(&scene, &[], false);
        let mut desc = body(0, 3.);
        desc[1] = 2.;
        desc[4] = 0.8;
        desc[6] = 0.75;
        desc[15] = 4.;
        desc[20] = 2.;
        let id = game.chaos_body(&desc).unwrap();
        game.tick(&scene, 5.5 * STEP, Input::default());
        let original = game.physics.bodies[id];
        let inertia = original.inertia(X + Y + Z);
        game.chaos_set_simulating(id, false).unwrap();
        game.chaos_set_simulating(id, false).unwrap();
        assert!(game.physics.moving.is_empty());
        let frozen = &mut game.physics.bodies[id];
        assert!(frozen.enabled && !frozen.dynamic());
        frozen.impulse(X * 100., Y);
        assert_eq!(
            (frozen.velocity, frozen.spin, frozen.inertia(X)),
            (ZERO, ZERO, ZERO)
        );
        for _ in 0..30 {
            game.tick(&scene, STEP, Input::default());
        }
        near(
            game.transforms[0].0,
            original.p - original.q.rotate(0.75 * X),
        );
        near(
            game.transforms[1].0,
            original.p + original.q.rotate(0.25 * X),
        );
        assert_eq!(game.physics.bodies[id].p, original.p);
        game.chaos_set_simulating(id, true).unwrap();
        game.chaos_set_simulating(id, true).unwrap();
        assert_eq!(game.physics.moving, vec![id]);
        let restored = game.physics.bodies[id];
        assert_eq!(restored.inv_mass, original.inv_mass);
        assert_eq!(restored.inertia(X + Y + Z), inertia);
        assert_eq!((restored.velocity, restored.spin), (ZERO, ZERO));
        game.tick(&scene, 2. * STEP, Input::default());
        assert!(game.physics.bodies[id].p.y < original.p.y);
    }

    #[test]
    fn frozen_body_still_blocks_and_unfreezing_wakes_its_stack() {
        let scene = scene(&[ZERO, 2. * Y, 8. * X]);
        let mut game = Game::new(&scene, &[], false);
        let base = game.chaos_body(&body(0, 3.)).unwrap();
        let mut ball = body(1, 1.);
        ball[2] = 2.;
        let top = game.chaos_body(&ball).unwrap();
        let far = game.chaos_body(&body(2, 1.)).unwrap();
        game.physics.bodies[far].sleep = 50;
        game.chaos_set_simulating(base, false).unwrap();
        assert_eq!(game.physics.moving, vec![top, far]);
        for _ in 0..150 {
            game.physics.step(&scene.ground, 9.81);
        }
        assert!((0.97..1.02).contains(&game.physics.bodies[top].p.y));
        assert_eq!(game.physics.bodies[base].p, ZERO);
        game.physics.bodies[top].sleep = 50;
        game.chaos_set_simulating(base, true).unwrap();
        assert_eq!(game.physics.moving, vec![base, top, far]);
        assert_eq!(game.physics.bodies[top].sleep, 0);
        assert_eq!(game.physics.bodies[far].sleep, 50);
        for _ in 0..30 {
            game.physics.step(&scene.ground, 9.81);
        }
        assert!(game.physics.bodies[base].p.y < -0.4);
        assert!(game.physics.bodies[top].p.y < 0.6);
    }

    #[test]
    fn toggle_rejects_fixed_missing_and_constrained_bodies_atomically() {
        let scene = scene(&[ZERO, 3. * Y, 7. * X]);
        let mut game = Game::new(&scene, &[], false);
        let fixed = game.chaos_body(&body(0, 0.)).unwrap();
        let cart = game.chaos_body(&body(1, 1.)).unwrap();
        let other = game.chaos_body(&body(2, 1.)).unwrap();
        for id in [fixed, 0, usize::MAX] {
            assert!(game.chaos_set_simulating(id, true).is_err());
            assert!(game.chaos_set_simulating(id, false).is_err());
        }
        let initial = game.physics.bodies[cart];
        let link = game.chaos_joint(&joint(fixed, cart, 1.)).unwrap();
        assert!(game.chaos_set_simulating(cart, false).is_err());
        game.physics.constraints.joints.remove(link).unwrap();
        let car = game.physics.add_vehicle(cart, Default::default()).unwrap();
        assert!(game.chaos_set_simulating(cart, false).is_err());
        game.physics.constraints.vehicles.remove(car).unwrap();
        let fabric = crate::constraints::Cloth::grid(ZERO, X, Y, 2, 2, Default::default()).unwrap();
        let cloth = game.physics.add_cloth(fabric).unwrap();
        game.physics
            .pin_cloth(cloth, 0, Anchor::new(cart, ZERO))
            .unwrap();
        assert!(game.chaos_set_simulating(cart, false).is_err());
        game.physics.unpin_cloth(cloth, 0).unwrap();
        assert_eq!(game.physics.bodies[cart], initial);
        assert_eq!(game.physics.moving, vec![cart, other]);
        game.chaos_set_simulating(cart, false).unwrap();
        assert!(game.chaos_joint(&joint(cart, other, 1.)).is_err());
        assert!(game.physics.add_vehicle(cart, Default::default()).is_err());
        assert_eq!(game.physics.moving, vec![other]);
    }

    #[cfg(feature = "checkpoint")]
    #[test]
    fn checkpoint_rejects_parked_profiles() {
        let scene = scene(&[ZERO]);
        let mut game = Game::new(&scene, &[], false);
        let id = game.chaos_body(&body(0, 1.)).unwrap();
        game.chaos_set_simulating(id, false).unwrap();
        let error = crate::checkpoint::save(&scene, &game, None, &[]).unwrap_err();
        assert!(error.contains("imported physics"), "{error}");
    }

    #[test]
    fn rotated_offsets_and_separate_parts_share_one_interpolated_body() {
        let origin = 2. * Y;
        let mut scene = scene(&[origin, origin, origin + 2. * X, 5. * X]);
        for a in &mut scene.actors[..2] {
            a.rot = Y * 90.;
            a.size = v(2., 4., 1.);
        }
        let mut game = Game::new(&scene, &[], false);
        let mut desc = body(0, 4.);
        desc[1] = 3.;
        desc[6] = 1.;
        desc[12..17].copy_from_slice(&[0., 9., 45., 4., 2.]);
        desc[19] = 2.;
        let id = game.chaos_body(&desc).unwrap();
        let other = game.chaos_body(&body(3, 2.)).unwrap();
        assert_eq!(game.physics.moving.len(), 2);
        let initial = game.physics.bodies[id];
        near(initial.p, origin - Z);
        assert_eq!(
            (initial.inv_mass, initial.friction, initial.restitution),
            (0.25, 0.4, 0.3)
        );
        game.tick(&scene, 1.5 * STEP, Input::default());
        let proxy = game.physics.bodies[id];
        near(proxy.velocity, v(3.6, 1.8, 0.));
        near(proxy.spin, Y);
        near(game.physics.bodies[other].velocity, -9. * STEP * Y);
        let center = initial.p.lerp(proxy.p, 0.5);
        let (p, q) = game.transforms[0];
        near(p + q.rotate(X), center);
        assert_eq!(game.transforms[1], game.transforms[0]);
        near(game.transforms[2].0, p + q.rotate(Z * 2.));
        near(game.transforms[2].1.rotate(X), q.rotate(Z));
        assert_eq!(scene.actors[0].body, GHOST);
    }

    #[test]
    fn fixed_shapes_stop_player_and_projectile() {
        let mut scene = scene(&[v(0., -0.2, 0.), v(0., 1.5, -2.)]);
        scene.camera = Camera::new(Y * 1.65, Y * 1.65 - Z, 70.);
        let mut game = Game::new(&scene, &[], false);
        game.player.flying = false;
        let mut base = body(0, 0.);
        base[3..6].copy_from_slice(&[5., 0.2, 5.]);
        let floor = game.chaos_body(&base).unwrap();
        let mut wall = body(1, 0.);
        wall[3..6].copy_from_slice(&[2., 1.5, 0.1]);
        game.chaos_body(&wall).unwrap();
        for _ in 0..18 {
            game.tick(&scene, STEP, Input::default());
        }
        assert_eq!(game.player.support, Some(floor));
        game.tick(
            &scene,
            STEP,
            Input {
                throw_ball: true,
                ..Input::default()
            },
        );
        for _ in 0..14 {
            game.tick(&scene, STEP, Input::default());
        }
        let ball = game.physics.bodies[game.projectiles[0]];
        assert!(ball.velocity.z > 0. && ball.p.z > -1.9);
        for _ in 0..100 {
            game.tick(
                &scene,
                STEP,
                Input {
                    forward: 1.,
                    ..Input::default()
                },
            );
        }
        assert!(game.player.grounded);
        assert!((-1.65..-1.42).contains(&game.player.feet.z));
    }

    #[test]
    fn full_actor_range_and_deep_coordinates_survive() {
        let points: Vec<_> = (0..MAX_ACTORS)
            .map(|i| v(4000. + 2. * (i % 64) as f32, -160., 2. * (i / 64) as f32))
            .collect();
        let scene = scene(&points);
        let mut game = Game::new(&scene, &[], false);
        for i in 0..MAX_ACTORS {
            let desc = body(i, if i == MAX_ACTORS - 1 { 2. } else { 0. });
            assert_eq!(game.chaos_body(&desc).unwrap(), i + 1);
        }
        game.tick(&scene, STEP * 2., Input::default());
        let body = game.physics.bodies[MAX_ACTORS];
        assert!(body.enabled && !game.hidden[MAX_ACTORS - 1]);
        assert!(body.p.y < -160.);
    }

    #[test]
    fn world_weld_ball_and_hinge_have_distinct_angular_freedom() {
        for (kind, expected) in [(1., ZERO), (2., Y + Z), (3., Y)] {
            let mut scene = scene(&[X * 5.]);
            scene.actors[0].rot = Z * 90.;
            let mut game = Game::new(&scene, &[], false);
            let mut desc = body(0, 1.);
            desc[2] = 2.;
            desc[6] = 1.;
            desc[19..21].copy_from_slice(&[1., 1.]);
            let slot = game.chaos_body(&desc).unwrap();
            let mut row = joint(slot, 0, kind);
            row[3..6].copy_from_slice(&[5., 1., 0.]);
            let id = game.chaos_joint(&row).unwrap();
            let j = game.physics.constraints.joints.get(id).unwrap().desc();
            near(j.a.position(&game.physics).unwrap(), 5. * X + Y);
            near(j.b.position(&game.physics).unwrap(), 5. * X + Y);
            assert!(j.break_impulse.is_infinite() && j.break_angular_impulse.is_infinite());
            for _ in 0..60 {
                game.tick(&scene, STEP, Input::default());
            }
            let b = game.physics.bodies[slot];
            assert!(
                (b.spin - expected).len() < 0.01,
                "kind {kind} spin {:?}",
                b.spin
            );
            assert!((b.p - (X * 5. + Y)).len() < 0.01);
            assert!(!game.physics.constraints.joints.get(id).unwrap().broken());
        }
    }

    #[test]
    fn world_first_weld_breaks_at_angular_impulse_threshold() {
        let scene = scene(&[Y]);
        let mut game = Game::new(&scene, &[], false);
        let mut desc = body(0, 3.);
        desc[19] = 4.;
        let slot = game.chaos_body(&desc).unwrap();
        let mut row = joint(0, slot, 1.);
        row[4] = 1.;
        row[10] = 0.02;
        let id = game.chaos_joint(&row).unwrap();
        let desc = game.physics.constraints.joints.get(id).unwrap().desc();
        assert_eq!((desc.a.body, desc.b.body), (slot, 0));
        near(desc.b.local, Y);
        game.tick(&scene, STEP, Input::default());
        let event = game.physics.constraints.breaks[0];
        assert_eq!(event.joint, id);
        assert!((event.angular_impulse - 0.02).abs() < 1e-6);
    }

    #[cfg(feature = "chaos_sliders")]
    #[test]
    fn slider_packets_require_an_explicit_travel_or_free_sentinel() {
        let scene = scene(&[Y]);
        let mut game = Game::new(&scene, &[], false);
        let slot = game.chaos_body(&body(0, 1.)).unwrap();
        let mut row = joint(0, slot, 4.).to_vec();
        row[4] = 1.;
        assert!(game.chaos_joint(&row).is_err());
        row.push(0.);
        for travel in [0., -0.5, 2e6, f32::NAN] {
            row[12] = travel;
            assert!(game.chaos_joint(&row).is_err());
        }
        assert!(game.physics.constraints.joints.is_empty());
        for travel in [-1., 0.25] {
            row[12] = travel;
            let id = game.chaos_joint(&row).unwrap();
            let desc = game.physics.constraints.joints.get(id).unwrap().desc();
            assert_eq!((desc.a.body, desc.b.body), (slot, 0));
            assert_eq!(
                desc.kind,
                crate::constraints::JointKind::Slider {
                    axis: Y,
                    travel: (travel > 0.).then_some(travel)
                }
            );
            game.physics.constraints.joints.remove(id).unwrap();
        }
    }

    #[cfg(feature = "checkpoint")]
    #[test]
    fn checkpoint_rejects_unsaved_imported_profiles() {
        for mass in [0., 1.] {
            let scene = scene(&[X]);
            let mut game = Game::new(&scene, &[], false);
            assert!(crate::checkpoint::save(&scene, &game, None, &[]).is_ok());
            game.chaos_body(&body(0, mass)).unwrap();
            let error = crate::checkpoint::save(&scene, &game, None, &[]).unwrap_err();
            assert!(error.contains("imported physics"));
        }
    }

    #[test]
    fn collisions_resume_after_joint_break_and_removal() {
        let scene = scene(&[ZERO, X * 0.75]);
        let mut game = Game::new(&scene, &[], false);
        let fixed = game.chaos_body(&body(0, 0.)).unwrap();
        let mut desc = body(1, 1.);
        desc[2] = 2.;
        desc[12] = 0.;
        desc[15] = 1.;
        let moving = game.chaos_body(&desc).unwrap();
        assert_eq!(game.physics.bodies[moving].shape, Shape::Sphere(0.5));
        let mut row = joint(moving, fixed, 2.);
        row[3] = 0.5;
        row[9] = 0.01;
        let id = game.chaos_joint(&row).unwrap();
        game.tick(&scene, STEP, Input::default());
        assert_eq!(game.physics.contact_count(), 0);
        assert_eq!(game.physics.constraints.breaks[0].joint, id);
        game.tick(&scene, STEP, Input::default());
        assert!(game.physics.contact_count() > 0);
        game.physics
            .constraints
            .joints
            .get_mut(id)
            .unwrap()
            .repair();
        game.tick(&scene, STEP, Input::default());
        assert_eq!(game.physics.contact_count(), 0);
        game.physics.constraints.joints.remove(id).unwrap();
        game.tick(&scene, STEP, Input::default());
        assert!(game.physics.contact_count() > 0);
    }

    #[cfg(feature = "chaos_fields")]
    #[test]
    fn radial_mass_falloff_mask_and_one_shot() {
        let scene = scene(&[X, -X, 3. * Y, ZERO]);
        let mut game = Game::new(&scene, &[], false);
        let mut ids = Vec::new();
        for i in 0..4 {
            ids.push(game.chaos_body(&body(i, 2.)).unwrap());
        }
        let a = ids[0];
        let b = ids[1];
        // 180 N at the centre, half strength at the bodies. One 90 Hz tick.
        let mut row = [0., 0., 0., 2., 1., 180., 8., 1., a as f32, 2., b as f32, 1.];
        let field = game.chaos_field(&row).unwrap();
        game.apply_chaos_fields();
        near(game.physics.bodies[a].velocity, 0.5 * X);
        near(game.physics.bodies[b].velocity, ZERO);
        assert!(game.fire_field(field));
        near(game.physics.bodies[a].velocity, 0.5 * X);
        near(game.physics.bodies[b].velocity, -4. * X);
        for id in &ids[2..] {
            near(game.physics.bodies[*id].velocity, ZERO);
        }
        assert!(!game.fire_field(0));
        row[7] = 0.;
        let normal = game.chaos_field(&row[..8]).unwrap();
        assert!(game.fire_field(normal));
        near(game.physics.bodies[a].velocity, 2.5 * X);
        row[3] = 0.;
        assert!(game.chaos_field(&row).is_err());
    }

    #[test]
    fn invalid_rows_never_attach_partial_state() {
        let scene = scene(&[ZERO, X, Y]);
        let mut game = Game::new(&scene, &[], false);
        assert!(game.chaos_body(&[]).is_err());
        assert!(game.chaos_body(&[0.; 22]).is_err());
        for (field, value) in [
            (0, 0.1),
            (0, f32::MAX),
            (1, 0.),
            (1, 4.),
            #[cfg(not(feature = "chaos_capsules"))]
            (2, 3.),
            (2, 4.),
            (3, 0.),
            (4, -1.),
            (6, f32::INFINITY),
            (9, -1.),
            (10, 5.),
            (11, 1.1),
            (12, 0.5),
            (13, -1.),
            (14, -0.1),
            (16, f32::NAN),
            (20, 1e9),
        ] {
            let mut row = body(0, 1.);
            row[field] = value;
            assert!(game.chaos_body(&row).is_err(), "accepted field {field}");
        }
        assert_eq!(game.physics.bodies.len(), 1);
        let id = game.chaos_body(&body(1, 1.)).unwrap();
        let mut overlap = body(0, 2.);
        overlap[1] = 2.;
        assert!(game.chaos_body(&overlap).is_err());
        assert!(game.chaos_joint(&[]).is_err());
        for (field, value) in [
            (0, 0.),
            (1, 1.),
            (1, 2.),
            (1, 0.1),
            (1, -1.),
            (2, 5.),
            (5, f32::INFINITY),
            (7, 0.),
            (9, -1.),
            (10, -1.),
            (11, 0.5),
        ] {
            let mut row = joint(id, 0, 3.);
            row[field] = value;
            assert!(game.chaos_joint(&row).is_err(), "accepted field {field}");
        }
        assert!(game.physics.constraints.joints.is_empty());
        assert_eq!(game.physics.bodies.len(), 2);
        game.tick(&scene, STEP, Input::default());
        assert!(game.chaos_body(&body(0, 1.)).is_err());
        assert!(game.chaos_joint(&joint(id, 0, 1.)).is_err());
    }
}
