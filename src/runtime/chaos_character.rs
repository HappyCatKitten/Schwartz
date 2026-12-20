//! Configure the normal walking controller before the first simulation tick.
use super::{Game, SPAWN, Y};
use crate::player::Motor;

impl Game {
    /// Radius, capsule half-height, eye above feet, maximum step (metres),
    /// minimum walkable up component, and personal gravity multiplier.
    pub fn chaos_character(&mut self, values: [f32; 6]) -> Result<(), &'static str> {
        let motor = Motor::import(values).ok_or("invalid character settings")?;
        let spawn = self
            .actors
            .iter()
            .find(|a| a.kind == SPAWN && a.is_visible())
            .ok_or("walking character needs a visible spawn")?;
        self.player.profile = motor;
        self.player.spawn.pos = spawn.pos + Y * motor.eye;
        self.player.flying = false;
        self.player.respawn();
        self.old_feet = self.player.feet;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{v, Quat, Z, ZERO};
    use crate::physics::{Body, Shape, STATIC, STEP};
    use crate::player::Input;
    use crate::scene::{field, Actor, Scene};
    use crate::terrain::VOID;

    const PROFILE: [f32; 6] = [0.34, 0.96, 1.60, 0.45, 0.71, 0.5];

    fn stage(position: crate::math::V3) -> Scene {
        let mut scene = Scene::blank(VOID, 0);
        scene.spawn(Actor::new(SPAWN, position)).unwrap();
        scene.settings[field::GRAVITY] = 10.;
        scene.settings[field::FLY] = 0.;
        scene.settings[field::WALK] = 6.;
        scene.settings[field::WATER_ON] = 0.;
        scene
    }

    fn start() -> (Scene, Game) {
        let scene = stage(ZERO);
        let mut game = Game::new(&scene, &[], false);
        game.chaos_character(PROFILE).unwrap();
        (scene, game)
    }

    fn obstacle(p: crate::math::V3, half: crate::math::V3) -> Body {
        Body::new(STATIC, p, Quat::IDENTITY, Shape::Box(half), 0.)
    }

    #[test]
    fn void_spawn_requires_an_explicit_character_to_walk() {
        let scene = stage(3. * Y);
        let mut game = Game::new(&scene, &[], false);
        assert!(game.player.flying);
        assert!(game.chaos_character([0.; 6]).is_err());
        assert!(game.player.flying);
        game.chaos_character(PROFILE).unwrap();
        assert!(!game.player.flying);
        let preview = Game::new(&scene, &[], true);
        assert!(preview.player.flying);
        assert_eq!(preview.player.camera.pos, scene.camera.pos);
    }

    #[test]
    fn distant_and_deep_starts_allow_walking_throwing_and_fall_recovery() {
        for start in [v(3000., 0., 0.), v(0., -150., 0.), v(4000., -150., 4000.)] {
            let scene = stage(start);
            let mut game = Game::new(&scene, &[], false);
            game.chaos_character(PROFILE).unwrap();
            game.physics.add(obstacle(start - Y * 0.1, v(4., 0.1, 4.)));
            for frame in 0..30 {
                game.tick(
                    &scene,
                    STEP,
                    Input {
                        forward: 1.,
                        throw_ball: frame == 0,
                        ..Input::default()
                    },
                );
            }
            assert!(game.player.grounded);
            assert!(game.player.feet.z < start.z - 0.75);
            assert!(game.physics.bodies[game.projectiles[0]].enabled);
            game.player.feet = start - 131. * Y;
            game.tick(&scene, STEP, Input::default());
            assert!((game.player.feet - start).len() < 0.001);
        }
    }

    #[cfg(feature = "partition")]
    #[test]
    fn streamed_character_can_start_below_stock_kill_plane() {
        let scene = stage(v(3000., -150., 0.));
        let mut game = Game::new(&scene, &[], false);
        game.set_partition(&[Actor::new(crate::scene::kind::BOX, 2. * Z)]);
        game.chaos_character(PROFILE).unwrap();
        game.tick(&scene, STEP, Input::default());
        assert!(game.player.velocity.y < 0.);
        game.player.feet.y -= 131.;
        game.tick(&scene, STEP, Input::default());
        assert_eq!(game.player.feet.y, -150.);
    }

    #[test]
    fn ordinary_players_keep_radial_and_vertical_limits() {
        let scene = stage(ZERO);
        let mut game = Game::new(&scene, &[], false);
        game.player.flying = false;
        let origin = game.player.feet;
        for p in [v(3000., 0., 0.), v(0., -150., 0.)] {
            game.player.feet = p;
            game.tick(&scene, STEP, Input::default());
            assert_eq!(game.player.feet, origin);
        }
    }

    #[test]
    fn gravity_eye_and_respawn_use_character_settings() {
        let (scene, mut game) = start();
        assert_eq!(game.player.feet, ZERO);
        assert_eq!(game.player.camera.pos, 1.6 * Y);
        game.tick(&scene, STEP, Input::default());
        assert!((game.player.velocity.y + 5. * STEP).abs() < 1e-5);
        assert_eq!(scene.settings[field::GRAVITY], 10.);
        game.player.respawn();
        assert_eq!(game.player.feet, ZERO);
        assert_eq!(game.player.motor(), Motor::import(PROFILE).unwrap());
    }

    #[test]
    fn invalid_capsule_does_not_replace_active_controller() {
        let (_, mut game) = start();
        for (i, bad) in [
            (0, 0.),
            (1, 0.2),
            (2, f32::NAN),
            (3, -1.),
            (4, 1.1),
            (5, f32::INFINITY),
        ] {
            let mut values = PROFILE;
            values[i] = bad;
            assert!(game.chaos_character(values).is_err());
            assert_eq!(game.player.motor(), Motor::import(PROFILE).unwrap());
        }
    }

    #[test]
    fn step_limit_controls_the_same_ledge() {
        for (step, climbs) in [(0.45, true), (0.2, false)] {
            let (scene, mut game) = start();
            let mut values = PROFILE;
            values[3] = step;
            game.chaos_character(values).unwrap();
            game.physics.add(obstacle(v(0., -0.1, 0.), v(3., 0.1, 3.)));
            game.physics.add(obstacle(v(0., 0.2, -1.), v(1., 0.2, 0.7)));
            game.player.grounded = true;
            game.tick(&scene, STEP, Input::default());
            assert_eq!(game.player.feet.y > 0.39, climbs);
        }
    }

    #[test]
    fn slope_cutoff_changes_support_on_a_tilted_box() {
        for (slope, grounded) in [(0.8, true), (0.98, false)] {
            let (scene, mut game) = start();
            let mut values = PROFILE;
            values[4] = slope;
            game.chaos_character(values).unwrap();
            let q = Quat::axis(Z, 0.45);
            game.physics.add(Body::new(
                STATIC,
                -q.rotate(Y) * 0.1,
                q,
                Shape::Box(v(2., 0.1, 2.)),
                0.,
            ));
            game.tick(&scene, STEP, Input::default());
            assert_eq!(game.player.grounded, grounded);
        }
    }

    #[cfg(feature = "chaos_channels")]
    #[test]
    fn trigger_tests_use_the_same_capsule_including_cap_height() {
        let (_, game) = start();
        let top = obstacle(Y * 1.905, v(0.1, 0.01, 0.1));
        let side = obstacle(v(0.335, 0.34, 0.), v(0.01, 0.01, 0.1));
        let short = Motor::import([0.25, 0.8, 1.45, 0.3, 0.7, 1.]).unwrap();
        for probe in [&top, &side] {
            assert!(game.player.motor().touches(ZERO, probe));
            assert!(!short.touches(ZERO, probe));
        }
    }

    #[cfg(feature = "checkpoint")]
    #[test]
    fn checkpoints_keep_imported_settings_across_respawn() {
        let scene = stage(v(3000., -150., 0.));
        let mut game = Game::new(&scene, &[], false);
        game.chaos_character(PROFILE).unwrap();
        let bytes = crate::checkpoint::save(&scene, &game, None, &[]).unwrap();
        let mut loaded = crate::checkpoint::restore(&scene, &[], None, &bytes)
            .unwrap()
            .game;
        loaded.player.respawn();
        assert_eq!(loaded.player.motor(), game.player.motor());
        assert_eq!(loaded.player.camera.pos, game.player.camera.pos);
        assert_eq!(loaded.player.feet, game.player.feet);
        assert!(!loaded.player.flying);
        loaded.tick(&scene, STEP, Input::default());
        assert!(loaded.player.velocity.y < 0.);
    }
}
