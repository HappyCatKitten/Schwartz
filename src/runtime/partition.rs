//! Attach streamed scenery without inserting cell-local IDs into the main scene.
use super::*;

impl Game {
    /// Replace the static colliders for the current resident view.
    ///
    /// Coarse proxies, hidden actors and dynamic records do not collide.
    /// Pass an empty slice to unmount and restore the usual travel limits.
    /// With a mounted stream prefer [Self::sync_partition].
    pub fn set_partition(&mut self, actors: &[Actor]) {
        self.player.support =
            self.physics
                .replace_partition(actors, self.player.support, !actors.is_empty());
    }

    /// Synchronize a mounted world before simulation, including its initial
    /// state and each change to [detail_revision](crate::partition::Stream::detail_revision).
    /// The extended travel range remains active between resident cells.
    pub fn sync_partition(&mut self, stream: &crate::partition::Stream) {
        self.player.support =
            self.physics
                .replace_partition(stream.actors(), self.player.support, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        partition::{cook, Asset, Budget, Cell, Stream},
        terrain::STAGE,
    };

    fn scene() -> Scene {
        let mut scene = Scene::blank(STAGE, 0);
        let eye = Y * 2.61;
        scene.camera = Camera::new(eye, eye - Z, 62.);
        scene
    }

    fn platform(x: f32) -> Actor {
        Actor {
            size: v(4., 1., 4.),
            ..Actor::new(PLATFORM, v(x, 0.5, 0.))
        }
    }

    fn stand(game: &mut Game, scene: &Scene, height: f32) {
        for _ in 0..80 {
            game.tick(scene, STEP, Input::default());
        }
        assert!(game.player.grounded);
        assert!(
            (game.player.feet.y - height).abs() < 0.01,
            "{:?}",
            game.player.feet
        );
    }

    #[test]
    fn near_only_collision_follows_travel_visibility_and_saved_overrides() {
        let mut scene = scene();
        scene.spawn(platform(-12.)).unwrap();
        let mut cells = [Cell::new(0, 0), Cell::new(24, 0)];
        for c in &mut cells {
            let a = platform(c.x as f32 * 32.);
            assert_eq!(c.push(a).unwrap(), 1);
            c.proxy(Actor { id: 1, ..a }).unwrap();
        }
        let bytes = cook(32., &cells).unwrap();
        let mut stream = Stream::with_budget(
            Asset::from_bytes(bytes).unwrap(),
            Budget {
                cells: 1,
                near: 40.,
                far: 900.,
                ..Budget::default()
            },
        )
        .unwrap();
        let mut game = Game::new(&scene, &[], false);
        assert!(stream.update(ZERO));
        assert_eq!(stream.actor_cells(), [0]);
        assert_eq!(stream.proxy_cells(), [1]);
        game.sync_partition(&stream);
        stand(&mut game, &scene, 1.);
        assert_eq!(game.player.support, Some(2));
        game.throw();
        assert_eq!(game.projectiles, [2]);
        assert_eq!(game.player.support, Some(3));
        assert_eq!(game.physics.bodies[3].actor, STATIC);
        let shot = game.physics.bodies[2];
        stream.set_hidden(0, 1, true).unwrap();
        let hidden = stream.save_state();
        assert!(stream.update(ZERO));
        game.sync_partition(&stream);
        assert_eq!(game.physics.bodies[2], shot);
        assert_eq!(game.physics.bodies.len(), 3);
        assert!(game.player.support.is_none());
        stand(&mut game, &scene, 0.);
        let far = X * 768.;
        assert!(stream.update(far));
        assert_eq!(stream.actor_cells(), [1]);
        game.sync_partition(&stream);
        game.player.feet = far + Y;
        stand(&mut game, &scene, 1.);
        assert!(stream.update(ZERO));
        assert!(stream.actors().is_empty());
        game.sync_partition(&stream);
        assert!(game.physics.partition_bodies().is_empty());
        stream.clear_state();
        assert!(stream.update(ZERO));
        game.sync_partition(&stream);
        game.player.feet = Y;
        stand(&mut game, &scene, 1.);
        stream.restore_state(&hidden).unwrap();
        assert!(stream.update(ZERO));
        game.sync_partition(&stream);
        stand(&mut game, &scene, 0.);
        assert_eq!(game.actors[0].id, 1);
        assert!(!game.hidden[0] && game.physics.bodies[1].enabled);
        assert_eq!(game.physics.bodies[1].p, scene.actors[0].pos);
    }

    #[test]
    fn extended_bounds_survive_empty_views_but_revert_on_unmount() {
        let scene = scene();
        let mut game = Game::new(&scene, &[], false);
        let far = v(999_936., 1., -999_936.);
        let mut cell = Cell::new(31_248, -31_248);
        let a = Actor {
            pos: far - Y * 0.5,
            ..platform(0.)
        };
        cell.push(a).unwrap();
        cell.proxy(a).unwrap();
        let mut world = Stream::new(Asset::from_bytes(cook(32., &[cell]).unwrap()).unwrap());

        // The game can mount before any cell is resident.
        game.sync_partition(&world);
        assert!(game.physics.partition_active());
        assert!(game.physics.partition_bodies().is_empty());
        game.player.feet = far;
        game.tick(&scene, STEP, Input::default());
        assert_eq!(game.player.feet.horiz(), far.horiz());
        game.throw();
        let ball = game.projectiles[0];
        assert!(world.update(far));
        game.sync_partition(&world);
        game.tick(&scene, STEP, Input::default());
        assert_eq!(game.player.support, Some(ball + 1));
        assert!(game.physics.bodies[ball].enabled);
        assert!(game.physics.bodies[ball].p.z < far.z);

        world.set_hidden(0, 1, true).unwrap();
        assert!(world.update(far));
        game.sync_partition(&world);
        stand(&mut game, &scene, 0.);
        assert_eq!(game.player.feet.horiz(), far.horiz());
        assert!(game.physics.bodies[ball].enabled);
        game.set_partition(&[]);
        game.tick(&scene, STEP, Input::default());
        assert!(!game.physics.partition_active());
        assert_eq!(game.camera().pos, scene.camera.pos);
        assert!(!game.physics.bodies[ball].enabled);
        assert!(game.hidden[game.physics.bodies[ball].actor]);
    }

    #[test]
    fn invalid_motion_and_falls_are_contained_before_the_next_render() {
        let scene = scene();
        let mut game = Game::new(&scene, &[], false);
        game.set_partition(&[platform(23.)]);
        for bad in [
            Y * (-131.),
            X * 1_002_100.,
            X * f32::INFINITY,
            v(f32::NAN, 0., 0.),
        ] {
            game.player.feet = bad;
            game.tick(&scene, STEP, Input::default());
            assert_eq!(game.camera().pos, scene.camera.pos);
        }
        game.tick(
            &scene,
            STEP,
            Input {
                yaw: f32::NAN,
                throw_ball: true,
                ..Input::default()
            },
        );
        assert!(game.projectiles.is_empty());
        assert_eq!(game.camera().pos, scene.camera.pos);
        // One bad body cannot poison the remaining contacts or render poses.
        for _ in 0..3 {
            game.throw_timer = 0.;
            game.throw();
        }
        let [a, b, c] = game.projectiles[..] else {
            panic!("expected three projectiles")
        };
        game.physics.bodies[a].spin.y = f32::NAN;
        game.physics.bodies[b].p.z = 1_004_000.;
        game.physics.bodies[b].sleep = 50;
        game.tick(&scene, STEP, Input::default());
        for i in [a, b] {
            let b = &game.physics.bodies[i];
            assert!(!b.enabled && b.p.finite() && b.spin.finite());
            assert!(game.hidden[b.actor]);
        }
        assert!(game.physics.bodies[c].enabled && game.physics.bodies[c].p.finite());
        assert!(game.transforms.iter().all(|(p, _)| p.finite()));
        assert!(game.physics.strongest_impact.is_finite());
    }

    #[test]
    fn projectile_rebounds_on_resident_wall_and_stays_live_after_eviction() {
        let scene = scene();
        let mut game = Game::new(&scene, &[], false);
        let wall = Actor {
            size: v(4., 6., 0.12),
            ..Actor::new(BOX, v(0., 2., -2.))
        };
        game.set_partition(&[wall]);
        game.throw();
        let id = game.projectiles[0];
        let ball = game.physics.bodies[id];
        assert!(ball.velocity.z < -10.);
        for _ in 0..10 {
            game.tick(&scene, STEP, Input::default());
            if game.physics.contact_count() > 0 {
                break;
            }
        }
        let rebound = game.physics.bodies[id];
        assert!(rebound.velocity.z > 3. && rebound.p.z > -2.);
        assert_eq!(game.state.events & EVENT_IMPACT, EVENT_IMPACT);
        game.set_partition(&[]);
        assert_eq!(game.physics.contact_count(), 0);
        assert_eq!(game.physics.bodies[id], rebound);
        game.tick(&scene, STEP, Input::default());
        assert!(game.physics.bodies[id].p.z > rebound.p.z);
        assert!(!game.hidden[ball.actor]);
    }

    #[test]
    fn interleaved_stream_changes_preserve_every_persistent_pose_and_handle() {
        let mut scene = scene();
        scene
            .spawn(Actor {
                action: LIFT,
                ..platform(19.)
            })
            .unwrap();
        scene
            .spawn(Actor {
                body: DYNAMIC,
                ..Actor::new(CRATE, v(-10., 5., 8.))
            })
            .unwrap();
        scene.spawn(platform(14.)).unwrap();
        let cover = [Scatter {
            kind: FIR,
            pos: X * 9.,
            size: ONE,
            rot: Quat::IDENTITY,
            mat: Surface::default(),
        }];
        let mut control = Game::new(&scene, &cover, false);
        let mut game = Game::new(&scene, &cover, false);
        let cells = [platform(48.), Actor::new(STAIR, X * 60.), platform(-70.)];
        for frame in 0..600 {
            // Different-size views straddle body additions, recycled balls,
            // kinematic motion and interpolated poses between physics ticks.
            let n = (frame / 7 + 1) % 4;
            game.set_partition(&cells[..n]);
            for g in [&mut control, &mut game] {
                let input = Input {
                    throw_ball: frame % 12 == 0,
                    yaw: 0.01 * (frame % 9) as f32,
                    ..Input::default()
                };
                g.tick(&scene, 1. / 60., input);
            }
            let end = control.physics.bodies.len();
            assert_eq!(game.physics.partition_bodies().start, end);
            assert_eq!(game.physics.bodies[..end], control.physics.bodies);
            assert_eq!(game.physics.moving, control.physics.moving);
            assert_eq!(game.projectiles, control.projectiles);
            assert_eq!(game.kinematic, control.kinematic);
            assert_eq!(game.transforms, control.transforms);
            assert_eq!(game.previous, control.previous);
            assert_eq!(game.poses, control.poses);
            assert_eq!(game.hidden, control.hidden);
            assert_eq!(game.state.events, control.state.events);
            assert_eq!(
                game.physics.contact_count(),
                control.physics.contact_count()
            );
        }
        game.set_partition(&[]);
        assert_eq!(game.physics.bodies, control.physics.bodies);
        assert_eq!(game.state.thrown, 50);
        assert_eq!(game.projectiles.len(), BALL_POOL);
        assert_eq!(game.actors.len(), scene.actors.len() + BALL_POOL);
        for (actor, other) in game.actors.iter().zip(control.actors) {
            assert_eq!(actor.encode(), other.encode());
        }
    }
}
