//! Bind imported cars to the ordinary fixed-step suspension and road contacts.
//! The player motor pauses while the chase camera follows a chassis.
use super::{chaos::index, Body, Camera, Game, Physics};
use crate::{
    constraints::{Drive, Vehicle, VehicleConfig},
    math::{Quat, V3, Y, Z, ZERO},
    scene::{
        kind::{POINT, SPAWN},
        DYNAMIC, GHOST, STILL,
    },
    terrain::Ground,
};

#[derive(Default)]
pub(super) struct Cars {
    bindings: Vec<Car>,
    pub(super) follow: Option<u32>,
    pub(super) camera: Option<Camera>,
}

struct Car {
    id: u32,
    initial: Body,
    parts: Vec<WheelMesh>,
}

struct WheelMesh {
    wheel: usize,
    actor: usize,
    offset: V3,
    rotation: Quat,
}

impl Cars {
    pub(super) fn focus(&self, physics: &Physics) -> Option<V3> {
        let car = physics.constraints.vehicles.get(self.follow?)?;
        physics
            .bodies
            .get(car.body())
            .filter(|b| b.enabled)
            .map(|b| b.p)
    }
}

impl Car {
    // The chassis position is interpolated between physics ticks. Apply
    // its same translation to all wheel submeshes to prevent visible jitter.
    fn pose(
        &self,
        car: &Vehicle,
        body: &Body,
        transforms: &mut [(V3, Quat)],
        hidden: &mut [bool],
    ) -> V3 {
        let center = transforms[body.actor].0 + body.q.rotate(body.offset);
        for part in &self.parts {
            let wheel = &car.wheels()[part.wheel];
            transforms[part.actor] = (
                center + (wheel.center - body.p) + wheel.rotation.rotate(part.offset),
                wheel.rotation * part.rotation,
            );
            hidden[part.actor] = !body.enabled || hidden[body.actor];
        }
        center
    }
}

impl Game {
    /// Chassis physics ID, (first actor, count) per wheel FL/FR/RL/RR,
    /// followed by VehicleConfig in declaration order. Use (-1, 0) for
    /// wheels without visuals. Chassis forward is local -Z, axle is X.
    pub fn chaos_vehicle(&mut self, row: &[f32]) -> Result<u32, String> {
        self.check_profile(row, 21)?;
        let slot = index(row[0])?;
        let initial = *self
            .physics
            .bodies
            .get(slot)
            .filter(|b| b.profile.is_some() && b.dynamic() && b.enabled)
            .ok_or("expected an imported dynamic chassis")?;
        let config = VehicleConfig {
            track: row[9],
            wheelbase: row[10],
            mount_y: row[11],
            radius: row[12],
            rest_length: row[13],
            stiffness: row[14],
            damping: row[15],
            grip: row[16],
            drive_force: row[17],
            brake_force: row[18],
            max_speed: row[19],
            max_steer: row[20],
        };
        let inverse = initial.q.conjugate();
        let mut parts = Vec::new();
        let mut used = vec![false; self.actors.len()];
        for (wheel, pair) in row[1..9].chunks_exact(2).enumerate() {
            if pair == [-1., 0.] {
                continue;
            }
            let first = index(pair[0])?;
            let count = index(pair[1])?;
            let meshes = self
                .actors
                .get(first..first + count)
                .filter(|group| !group.is_empty())
                .ok_or("invalid wheel actor range")?;
            for (n, mesh) in meshes.iter().enumerate() {
                let actor = first + n;
                if used[actor]
                    || mesh.body != GHOST
                    || mesh.action != STILL
                    || !mesh.is_visible()
                    || matches!(mesh.kind, POINT | SPAWN)
                    || !mesh.pos.finite()
                    || !mesh.rot.finite()
                {
                    return Err("wheels require distinct, visible, still ghost meshes".into());
                }
                used[actor] = true;
                // The first actor's pivot marks the hub. Preserve the authored
                // axle orientation and relative offsets of other submeshes.
                parts.push(WheelMesh {
                    wheel,
                    actor,
                    offset: inverse.rotate(mesh.pos - meshes[0].pos),
                    rotation: inverse * Quat::euler(mesh.rot),
                });
            }
        }
        let id = self.physics.add_vehicle(slot, config)?;
        let car = Car { id, initial, parts };
        // Reserve these animated parts against additional imported proxies.
        // No independent rigid body is created for a wheel mesh.
        for part in &car.parts {
            self.actors[part.actor].body = DYNAMIC;
        }
        if let Some(vehicle) = self.physics.constraints.vehicles.get(id) {
            car.pose(vehicle, &initial, &mut self.transforms, &mut self.hidden);
        }
        self.cars.bindings.push(car);
        Ok(id)
    }

    pub fn chaos_drive(&mut self, id: u32, input: Drive) -> Result<(), String> {
        self.physics
            .constraints
            .vehicles
            .get_mut(id)
            .ok_or("unknown vehicle")?
            .set_input(input)
    }

    /// Use zero to release the chase camera and return to the player.
    pub fn chaos_vehicle_follow(&mut self, id: u32) -> Result<(), String> {
        if id != 0 && !self.cars.bindings.iter().any(|c| c.id == id) {
            return Err("unknown vehicle".into());
        }
        let next = (id != 0).then_some(id);
        if self.cars.follow != next {
            if let Some(old) = self.cars.follow {
                self.chaos_drive(old, Drive::default())?;
            }
            self.cars.follow = next;
            self.cars.camera = None;
            self.player.jumped = false;
            self.player.grounded = false;
        }
        Ok(())
    }

    /// Restore the spawn transform in place, keeping joint and vehicle IDs.
    pub fn chaos_vehicle_reset(&mut self, id: u32) -> Result<(), String> {
        let i = self
            .cars
            .bindings
            .iter()
            .position(|c| c.id == id)
            .ok_or("unknown vehicle")?;
        let mut body = self.cars.bindings[i].initial;
        body.velocity = ZERO;
        body.spin = ZERO;
        let car = self
            .physics
            .constraints
            .vehicles
            .get_mut(id)
            .ok_or("missing suspension")?;
        self.physics.bodies[car.body()] = body;
        car.reset(&body);
        self.restore_chassis(&body);
        if self.cars.follow == Some(id) {
            self.cars.camera = None;
        }
        if let Some(car) = self.physics.constraints.vehicles.get(id) {
            self.cars.bindings[i].pose(car, &body, &mut self.transforms, &mut self.hidden);
        }
        Ok(())
    }

    pub(super) fn sync_vehicles(&mut self, ground: &Ground, dt: f32) {
        for binding in &self.cars.bindings {
            let Some(car) = self.physics.constraints.vehicles.get(binding.id) else {
                continue;
            };
            let b = &self.physics.bodies[car.body()];
            let p = binding.pose(car, b, &mut self.transforms, &mut self.hidden);
            if Some(binding.id) != self.cars.follow || !b.enabled {
                continue;
            }
            let config = car.config();
            let scale = config.wheelbase.max(config.track).max(0.5);
            // Stabilize the horizon even on a jumping or overturned chassis.
            let mut back = b.axes[2].horiz();
            if back.len2() < 1e-5 {
                back = Z;
            }
            back = back.norm();
            if let Some(previous) = self.cars.camera {
                let last = previous.axes()[2].horiz().norm();
                if last.dot(back) > -0.95 {
                    back = last
                        .lerp(back, 1. - (-9. * dt.clamp(0., 0.125)).exp())
                        .norm();
                }
            }
            let pivot = p + Y * (scale * 0.25);
            let arm = (back * 2.35 + Y * 0.8) * scale;
            let eye = match self
                .physics
                .cast_ray(ground, pivot, arm, arm.len(), Some(car.body()))
            {
                Some(hit) => pivot + arm.norm() * (hit.distance - 0.18).max(0.),
                None => pivot + arm,
            };
            self.cars.camera = Some(Camera::new(eye, pivot - back * (scale * 0.72), 63.));
        }
    }

    /// 12 chassis floats (speed, contacts, position, XYZW, velocity) and
    /// 4 x 13 wheel floats (contact, position, XYZW, travel, N, steer, spin, angle).
    pub fn chaos_vehicle_read(&self, id: u32, out: &mut [f32]) -> bool {
        let Some(car) = self.physics.constraints.vehicles.get(id) else {
            return false;
        };
        let Some(row) = out.get_mut(..64) else {
            return false;
        };
        let b = &self.physics.bodies[car.body()];
        row[0] = car.speed();
        row[1] = car.wheels().iter().filter(|w| w.contact.is_some()).count() as f32;
        row[2..5].copy_from_slice(&b.p.array());
        row[5..9].copy_from_slice(&b.q.xyz.with(b.q.w));
        row[9..12].copy_from_slice(&b.velocity.array());
        for (dst, wheel) in row[12..].chunks_exact_mut(13).zip(car.wheels()) {
            dst[0] = u8::from(wheel.contact.is_some()) as f32;
            dst[1..4].copy_from_slice(&wheel.center.array());
            dst[4..8].copy_from_slice(&wheel.rotation.xyz.with(wheel.rotation.w));
            dst[8..].copy_from_slice(&[
                wheel.compression,
                wheel.load,
                wheel.steer,
                wheel.spin,
                wheel.angle,
            ]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::X,
        physics::STEP,
        player::Input,
        scene::{field, kind::BOX, Actor, Scene},
        terrain::{STAGE, VOID},
    };

    const CHASSIS: [f32; 21] = [
        0., 1., 1., 0.8, 0.22, 1.8, 0., -0.1, 0., 1120., 0.6, 0.02, 1., 0., 0., 0., 0., 0., 0., 0.,
        0.,
    ];
    const CAR: [f32; 21] = [
        1., 1., 1., 2., 1., 3., 1., 4., 1., 1.55, 2.68, 0., 0.33, 0.35, 36000., 3700., 1.15, 9500.,
        16500., 34., 0.48,
    ];

    fn fixture(ground: u32) -> (Scene, Game) {
        let mut scene = Scene::blank(ground, 0);
        scene.settings[field::GRAVITY] = 9.81;
        scene.settings[field::WATER_ON] = 0.;
        let mut mesh = Actor::new(BOX, Y * 0.78);
        mesh.body = GHOST;
        scene.spawn(mesh).unwrap();
        for _ in 0..4 {
            let mut wheel = Actor::new(BOX, ZERO);
            wheel.rot = Z * 90.;
            wheel.body = GHOST;
            scene.spawn(wheel).unwrap();
        }
        let mut game = Game::new(&scene, &[], false);
        assert_eq!(game.chaos_body(&CHASSIS).unwrap(), 1);
        (scene, game)
    }

    fn step(scene: &Scene, game: &mut Game, ticks: usize) -> [f32; 64] {
        for _ in 0..ticks {
            game.tick(scene, STEP, Input::default());
        }
        let mut out = [0.; 64];
        assert!(game.chaos_vehicle_read(1, &mut out));
        assert!(out.iter().all(|n| n.is_finite()));
        out
    }

    #[test]
    fn tyres_drive_steer_and_brake_on_the_stage() {
        let (scene, mut game) = fixture(STAGE);
        let id = game.chaos_vehicle(&CAR).unwrap();
        game.chaos_vehicle_follow(id).unwrap();
        let data = step(&scene, &mut game, 100);
        assert_eq!(data[1], 4.);
        for wheel in data[12..].chunks_exact(13) {
            assert_eq!(wheel[0], 1.);
            assert!((wheel[2] - 0.33).abs() < 0.01);
            assert!(wheel[8] > 0.05 && wheel[9] > 2000.);
        }
        game.chaos_drive(
            id,
            Drive {
                throttle: 1.,
                ..Drive::default()
            },
        )
        .unwrap();
        let data = step(&scene, &mut game, 90);
        assert!(data[0] > 6. && data[4] < -3. && data[23] > 10.);
        let hub = game.transforms[1];
        assert!((hub.0.z - game.transforms[0].0.z + 1.34).abs() < 0.05);
        assert!(hub.1.rotate(Y).dot(-X) > 0.99);
        game.chaos_drive(
            id,
            Drive {
                steer: 0.45,
                ..Drive::default()
            },
        )
        .unwrap();
        let data = step(&scene, &mut game, 45);
        assert!(data[2] > 0.1 && data[35] > data[22] && data[22] > 0.);
        assert_eq!(data[48], 0.);
        game.chaos_drive(
            id,
            Drive {
                brake: 1.,
                ..Drive::default()
            },
        )
        .unwrap();
        let data = step(&scene, &mut game, 140);
        assert!(data[0].abs() < 0.1);
        game.chaos_drive(
            id,
            Drive {
                throttle: -1.,
                ..Drive::default()
            },
        )
        .unwrap();
        assert!(step(&scene, &mut game, 70)[0] < -3.);
    }

    #[test]
    fn rotated_chassis_preserves_wheel_side_axle_and_hub_parts() {
        let (mut scene, _) = fixture(STAGE);
        let yaw = Y * 90.;
        let q = Quat::euler(yaw);
        scene.actors[0].rot = yaw;
        // Two separate material parts on FL. Omit the rear wheel visuals.
        scene.actors[1].rot = yaw;
        scene.actors[2].rot = yaw;
        scene.actors[2].pos = q.rotate(-X * 0.1);
        scene.actors[3].rot = yaw;
        let mut game = Game::new(&scene, &[], false);
        game.chaos_body(&CHASSIS).unwrap();
        let mut row = CAR;
        row[1..9].copy_from_slice(&[1., 2., 3., 1., -1., 0., -1., 0.]);
        let id = game.chaos_vehicle(&row).unwrap();
        game.chaos_vehicle_follow(id).unwrap();
        game.chaos_drive(
            id,
            Drive {
                throttle: 1.,
                ..Drive::default()
            },
        )
        .unwrap();
        let data = step(&scene, &mut game, 60);
        let (left, turn) = game.transforms[1];
        let cap = game.transforms[2].0;
        let right = game.transforms[3].0;
        assert!(data[2] < -1. && data[4].abs() < 0.01);
        assert!(((right - left) - q.rotate(X) * 1.55).len() < 0.01);
        assert!(((cap - left) - turn.rotate(-X * 0.1)).len() < 0.0001);
        assert!((turn.rotate(X) - q.rotate(X)).len() < 0.01);
        assert!(game.camera().pos.x > data[2] + 4.);
    }

    #[test]
    fn reset_keeps_handles_and_restores_visuals_without_interpolation() {
        let (scene, mut game) = fixture(STAGE);
        let id = game.chaos_vehicle(&CAR).unwrap();
        let spawn = game.transforms.clone();
        let feet = game.player.feet;
        game.chaos_vehicle_follow(id).unwrap();
        game.chaos_drive(
            id,
            Drive {
                throttle: 1.,
                ..Drive::default()
            },
        )
        .unwrap();
        game.tick(
            &scene,
            STEP,
            Input {
                forward: 1.,
                throw_ball: true,
                ..Input::default()
            },
        );
        let data = step(&scene, &mut game, 90);
        assert_eq!(game.state.thrown, 0);
        assert_eq!(game.player.feet, feet);
        assert!(game.camera().pos.z > data[4] + 4. && game.camera().pos.y > 2.);
        game.physics.bodies[1].enabled = false;
        game.hidden[0] = true;
        step(&scene, &mut game, 1);
        assert!(game.hidden[1]);
        game.chaos_vehicle_reset(id).unwrap();
        assert!(game.physics.bodies[1].enabled);
        assert!(game.hidden.iter().all(|h| !*h));
        let reset = step(&scene, &mut game, 0);
        assert_eq!(reset[0], 0.);
        assert_eq!(reset[1], 0.);
        assert_eq!(reset[23], 0.);
        for (pose, initial) in game.transforms.iter().zip(spawn) {
            assert!((pose.0 - initial.0).len() < 0.0001);
            assert_eq!(pose.1, initial.1);
        }
        assert!(step(&scene, &mut game, 60)[0].abs() < 0.001);
        game.chaos_vehicle_follow(0).unwrap();
        game.tick(
            &scene,
            STEP,
            Input {
                throw_ball: true,
                ..Input::default()
            },
        );
        assert_eq!(game.state.thrown, 1);
    }

    #[test]
    fn no_ground_means_no_traction() {
        let (scene, mut game) = fixture(VOID);
        let id = game.chaos_vehicle(&CAR).unwrap();
        game.chaos_drive(
            id,
            Drive {
                throttle: 1.,
                ..Drive::default()
            },
        )
        .unwrap();
        let data = step(&scene, &mut game, 45);
        assert_eq!(data[1], 0.);
        assert!(data[10] < -4. && data[0].abs() < 0.001);
    }

    #[test]
    fn reject_invalid_or_overlapping_profiles_atomically() {
        let (scene, mut game) = fixture(STAGE);
        assert!(game.chaos_vehicle(&CAR[..20]).is_err());
        for (i, n) in [
            (0, 0.),
            (0, 1.5),
            (1, 0.),
            (2, 2.),
            (7, 99.),
            (8, 0.),
            (10, f32::NAN),
            (12, 0.),
            (20, 1.5),
        ] {
            let mut bad = CAR;
            bad[i] = n;
            assert!(game.chaos_vehicle(&bad).is_err());
        }
        let id = game.chaos_vehicle(&CAR).unwrap();
        assert_eq!(id, 1);
        let mut bare = CAR;
        bare[1..9].copy_from_slice(&[-1., 0., -1., 0., -1., 0., -1., 0.]);
        assert!(game.chaos_vehicle(&bare).is_err());
        let mut proxy = CHASSIS;
        proxy[0] = 1.;
        assert!(game.chaos_body(&proxy).is_err());
        assert!(!game.chaos_vehicle_read(id, &mut [0.; 63]));
        assert!(!game.chaos_vehicle_read(0, &mut [0.; 64]));
        assert!(game.chaos_vehicle_reset(99).is_err());
        assert!(game.chaos_vehicle_follow(99).is_err());
        assert!(game.chaos_drive(99, Drive::default()).is_err());
        assert!(game
            .chaos_drive(
                id,
                Drive {
                    brake: -1.,
                    ..Drive::default()
                }
            )
            .is_err());
        assert!(game
            .chaos_drive(
                id,
                Drive {
                    steer: f32::NAN,
                    ..Drive::default()
                }
            )
            .is_err());
        step(&scene, &mut game, 1);
        assert!(game.chaos_vehicle(&CAR).is_err());
    }
}
