//! End-to-end replays use the same camera, edge-triggered input and clock as
//! the native and WebAssembly hosts. No teleports or mutations of progress.
use super::*;
use crate::{
    flora,
    terrain::{ALPINE, BADLANDS, STAGE},
};

// Zero requests alternating fast and slow frames to exercise interpolation.
const RATES: [usize; 6] = [15, 24, 30, 60, 144, 0];
const JITTER: [f32; 7] = [0.012, 0.041, 0.006, 0.075, 0.008, 0.033, 0.019];

struct Replay<'a> {
    scene: &'a Scene,
    game: Game,
    fps: usize,
    frame: usize,
    wins: usize,
    jumps: usize,
    hits: usize,
}
impl<'a> Replay<'a> {
    fn new(scene: &'a Scene, cover: &[Scatter], fps: usize) -> Self {
        let game = Game::new(scene, cover, false);
        assert!(game.state.has_goal);
        Self {
            scene,
            game,
            fps,
            frame: 0,
            wins: 0,
            jumps: 0,
            hits: 0,
        }
    }

    fn tick(&mut self, input: Input) {
        let dt = if self.fps == 0 {
            JITTER[self.frame % JITTER.len()]
        } else {
            1. / self.fps as f32
        };
        self.game.tick(self.scene, dt, input);
        self.frame += 1;
        let events = self.game.state.events;
        self.wins += usize::from(events & EVENT_WIN != 0);
        self.jumps += usize::from(events & EVENT_JUMP != 0);
        self.hits += usize::from(events & EVENT_PICKUP != 0);
        assert!(self.game.camera().pos.finite());
    }

    fn wait(&mut self, seconds: f32) {
        let stop = self.game.state.time + seconds;
        while self.game.state.time < stop {
            self.tick(Input::default());
        }
    }

    fn walk(&mut self, x: f32, z: f32, hop: bool) {
        let until = self.game.state.time + 5.5;
        let mut jumped = false;
        while !self.game.state.completed {
            let d = v(x, 0., z) - self.game.camera().pos.horiz();
            if d.len() < 0.26 {
                break;
            }
            let jump = hop && !jumped && d.len() <= 4.8;
            self.tick(Input {
                forward: 1.,
                yaw: d.x.atan2(-d.z),
                jump,
                ..Input::default()
            });
            jumped |= jump;
            assert!(!self.game.player.flying && !self.game.player.swimming);
            assert!(
                self.game.state.time < until,
                "fps {} stuck at {:?} heading to {x},{z}",
                self.fps,
                self.game.player.feet
            );
        }
    }

    fn won(&self, total: u32) {
        assert!(
            self.game.state.completed,
            "fps {} got {} at {:?}",
            self.fps, self.game.state.collected, self.game.player.feet
        );
        assert_eq!(self.game.state.total, total);
        assert_eq!(self.game.state.collected, total);
        assert_eq!(self.hits, total as usize);
        assert_eq!(self.wins, 1);
    }
}

fn cover(scene: &Scene) -> Vec<Scatter> {
    flora::cover(
        &scene.ground,
        flora::density(&scene.settings),
        scene.settings[field::WATER],
    )
}

#[test]
fn relay_charges_and_opens_without_moving_the_arch() {
    let scene = Scene::new(ALPINE);
    let foliage = cover(&scene);
    let gate = scene.actors.iter().position(|a| a.kind == GATE).unwrap();
    let arch = scene.actors[gate];
    for fps in RATES {
        let mut run = Replay::new(&scene, &foliage, fps);
        let lights = scene.actors.len()..run.game.actors.len();
        let static_positions = |game: &Game| {
            game.physics
                .bodies
                .iter()
                .filter(|b| b.actor == gate)
                .map(|b| b.p)
                .collect::<Vec<_>>()
        };
        let before = static_positions(&run.game);
        assert!(!before.is_empty());
        assert!(run.game.hidden[lights.clone()].iter().all(|off| *off));
        for (i, (x, z)) in [(-1., 6.3), (-2.87, -1.7), (-4.55, -9.6)]
            .into_iter()
            .enumerate()
        {
            run.walk(x, z, false);
            assert_eq!(run.game.state.collected, i as u32 + 1);
            let lit = run.game.hidden[lights.clone()]
                .iter()
                .filter(|&&off| !off)
                .count();
            assert_eq!(lit, 5 * (i + 1));
            assert!(!run.game.state.completed);
        }
        run.walk(-4.75, -14.5, false);
        run.wait(0.73);
        run.won(3);
        assert_eq!(run.jumps, 0);
        assert!(run.game.actors[gate].mat.glow > arch.mat.glow);
        assert_eq!(before, static_positions(&run.game));
        assert!(run.game.actors[lights].iter().all(|a| a.mat.glow > 10.));
    }
}

#[test]
fn canyon_jump_route_and_full_stair_recovery() {
    let scene = Scene::new(BADLANDS);
    let rocks = cover(&scene);
    for fps in RATES {
        for stairs in [false, true] {
            let mut run = Replay::new(&scene, &rocks, fps);
            // Change the phase of the moving supports at each rate.
            run.wait((fps % 13) as f32 * 0.22);
            run.walk(-1.3, 5.3, false);
            run.walk(-2.2, 2.9, false);
            run.walk(-2.2, -7.2, false);
            assert_eq!(run.game.state.collected, 2);
            if stairs {
                // Step into all three gaps. Walk around to the bottom of the
                // adjacent flight, then regain the next deck without jumping.
                for (i, points) in [
                    [
                        (-1.85, -10.88),
                        (1.2, -10.88),
                        (3.53, -6.45),
                        (3.53, -18.95),
                        (2.2, -19.2),
                    ],
                    [
                        (1.4, -22.81),
                        (-3.2, -22.81),
                        (-5.83, -18.35),
                        (-5.83, -30.8),
                        (-4.5, -31.2),
                    ],
                    [
                        (-4.5, -34.82),
                        (-5.8, -34.82),
                        (-8.1, -30.25),
                        (-7.72, -43.1),
                        (-6.1, -43.2),
                    ],
                ]
                .into_iter()
                .enumerate()
                {
                    for (step, (x, z)) in points.into_iter().enumerate() {
                        run.walk(x, z, false);
                        if step == 2 {
                            assert!(run.game.player.feet.y < 1.);
                        }
                    }
                    assert_eq!(run.game.state.collected, i as u32 + 3);
                }
                assert_eq!(run.jumps, 0);
            } else {
                for (x, z) in [
                    (0., -13.2),
                    (2.2, -19.2),
                    (-1.15, -25.2),
                    (-4.5, -31.2),
                    (-5.3, -37.2),
                    (-6.1, -43.2),
                ] {
                    run.walk(x, z, true);
                    assert!(
                        run.game.player.feet.y > 2.9,
                        "fps {fps} fell off at {x},{z}"
                    );
                }
                assert_eq!(run.jumps, 6);
            }
            assert!(!run.game.state.completed);
            run.walk(-4.65, -53., false);
            run.won(5);
        }
    }
}

const AIMS: [(f32, f32); 5] = [
    (0., 4.),
    (-40., 11.),
    (40., 11.),
    (-17.3, 22.4),
    (17.3, 22.4),
];

fn shoot(run: &mut Replay<'_>, yaw: f32, pitch: f32) {
    run.tick(Input {
        yaw: yaw.to_radians(),
        pitch: pitch.to_radians(),
        throw_ball: true,
        ..Input::default()
    });
    assert_ne!(run.game.state.events & EVENT_THROW, 0);
    run.wait(1.3);
}

#[test]
fn five_ballistic_hits_without_flight_or_movement() {
    let scene = Scene::new(STAGE);
    for fps in RATES {
        let mut run = Replay::new(&scene, &[], fps);
        run.wait((fps % 11) as f32 * 0.35);
        for (i, (yaw, pitch)) in AIMS.into_iter().enumerate() {
            shoot(&mut run, yaw, pitch);
            assert_eq!(
                run.game.state.collected,
                i as u32 + 1,
                "fps {fps}, shot {}",
                i + 1
            );
            assert_eq!(run.game.state.completed, i == 4);
        }
        assert_eq!(run.game.state.thrown, 5);
        run.won(5);
    }
}

#[test]
fn range_misses_repeats_free_play_and_reset() {
    let scene = Scene::new(STAGE);
    let mut run = Replay::new(&scene, &[], 60);
    shoot(&mut run, 180., 0.);
    assert_eq!(run.game.state.collected, 0);
    shoot(&mut run, 0., 4.);
    shoot(&mut run, 0., 4.);
    assert_eq!(run.game.state.collected, 1);
    for &(yaw, pitch) in &AIMS[1..] {
        shoot(&mut run, yaw, pitch);
    }
    run.won(5);
    shoot(&mut run, 0., 4.);
    run.won(5);
    let count = run.game.actors.len();
    run.tick(Input {
        fly_toggle: true,
        interact: true,
        ..Input::default()
    });
    run.won(5);
    run.tick(Input {
        fly_toggle: true,
        interact: true,
        ..Input::default()
    });
    assert!(!run.game.state.completed);
    assert_eq!(run.game.state.collected, 0);
    assert_eq!(run.game.state.thrown, 0);
    assert!(run.game.state.time < 0.1);
    run.wait(1.);
    assert_eq!(run.game.state.collected, 0);
    assert!(run
        .game
        .projectiles
        .iter()
        .all(|&b| !run.game.physics.bodies[b].enabled));
    for (yaw, pitch) in AIMS {
        shoot(&mut run, yaw, pitch);
    }
    assert!(run.game.state.completed);
    assert_eq!(run.wins, 2);
    assert_eq!(run.hits, 10);
    assert_eq!(run.game.actors.len(), count);
}

#[test]
fn player_and_projectiles_share_bounded_splash_history() {
    let mut scene = Scene::new(STAGE);
    scene.actors = vec![Actor::new(SPAWN, Y * 3.)];
    scene.settings[field::WATER_ON] = 1.;
    scene.settings[field::WATER] = 2.;
    let mut game = Game::new(&scene, &[], false);
    assert!(game.splashes.iter().all(|s| s[3] < 0.));
    for _ in 0..60 {
        game.tick(&scene, 1. / 60., Input::default());
    }
    assert!(game.player.swimming);
    let first = game.splashes[0];
    assert!(first[3] > 0. && first[2] > 0.);
    for i in 0..10 {
        for frame in 0..24 {
            let input = Input {
                yaw: i as f32 * 0.57,
                pitch: -0.14,
                throw_ball: frame == 0,
                ..Input::default()
            };
            game.tick(&scene, 1. / 60., input);
        }
    }
    for [x, z, t, strength] in game.splashes {
        assert!(x * x + z * z > 0.1 && t > first[2]);
        assert!((0.4..=2.).contains(&strength));
    }
    game.tick(
        &scene,
        0.,
        Input {
            respawn: true,
            ..Input::default()
        },
    );
    assert!(game.splashes.iter().all(|s| s[3] < 0.));
}
