use super::*;
use crate::{
    math::*,
    partition::{cook, Asset, Budget, Catalog, Cell},
    physics::STEP,
    player::Input,
    scene::{kind::*, Actor, Camera, Surface, DYNAMIC, GHOST, GOAL, HOVER, SWITCH, TARGET},
    terrain::STAGE,
};

fn scene() -> Scene {
    let mut scene = Scene::blank(STAGE, 9);
    scene.camera = Camera::new(Y * 2.61, Y * 2.61 - Z, 62.);
    scene
        .spawn(Actor {
            body: DYNAMIC,
            ..Actor::new(CRATE, v(-2., 4., 0.))
        })
        .unwrap();
    scene
}

fn pack(offset: f32) -> Vec<u8> {
    let mut cells = [Cell::new(0, 0), Cell::new(24, 0)];
    for c in &mut cells {
        let p = X * (c.x as f32 * 32. + offset);
        let a = Actor {
            size: v(10., 1., 10.),
            ..Actor::new(PLATFORM, p + Y * 0.5)
        };
        let id = c.push(a).unwrap();
        c.proxy(Actor { id, ..a }).unwrap();
        c.push(Actor::new(BOX, p + X * 3. + Y * 1.5)).unwrap();
    }
    cook(32., &cells).unwrap()
}

fn stream(offset: f32) -> Stream {
    Stream::with_budget(
        Asset::from_bytes(pack(offset)).unwrap(),
        Budget {
            cells: 1,
            far: 900.,
            ..Budget::default()
        },
    )
    .unwrap()
}

fn play(scene: &Scene, g: &mut Game, i: usize) {
    let input = Input {
        forward: if i % 90 < 50 { 0.4 } else { -0.4 },
        strafe: if i % 75 < 20 { 0.15 } else { 0. },
        yaw: 0.1 * (i as f32 * 0.062).sin(),
        pitch: 0.12,
        jump: i % 61 == 38,
        interact: i == 2,
        throw_ball: i.is_multiple_of(17),
        ..Default::default()
    };
    g.tick(scene, 1. / [60., 144., 50., 90.][i % 4], input);
}

#[test]
fn fresh_session_replays_physics_projectiles_switches_and_queued_jump() {
    let mut s = scene();
    let door = s.spawn(Actor::new(BOX, X * 8.)).unwrap();
    s.spawn(Actor {
        link: door,
        action: SWITCH,
        body: GHOST,
        ..Actor::new(BOX, Y)
    })
    .unwrap();
    s.spawn(Actor::new(CHARGE, Y)).unwrap();
    s.spawn(Actor {
        action: GOAL,
        ..Actor::new(GATE, -Z * 12. + Y * 8.)
    })
    .unwrap();
    s.spawn(Actor {
        action: HOVER,
        ..Actor::new(PLATFORM, X * 6.)
    })
    .unwrap();
    let mut original = Game::new(&s, &[], false);
    for i in 0..712 {
        play(&s, &mut original, i);
    }
    assert_eq!(original.state.collected, 1);
    assert!(original.state.thrown > 32);
    assert!(original.hidden[1] && original.hidden[3]);
    original.tick(
        &s,
        0.,
        Input {
            jump: true,
            ..Input::default()
        },
    );
    let user = [0, 255, 1, 7, 0, 45, 2, 200];
    let bytes = save(&s, &original, None, &user).unwrap();
    let mut loaded = restore(&s, &[], None, &bytes).unwrap();
    assert_eq!(loaded.user, user);
    assert_eq!(save(&s, &loaded.game, None, &loaded.user).unwrap(), bytes);
    for i in 712..890 {
        for g in [&mut original, &mut loaded.game] {
            play(&s, g, i);
        }
        assert_eq!(original.camera().encode(), loaded.game.camera().encode());
        assert_eq!(original.player.velocity, loaded.game.player.velocity);
        assert_eq!(original.physics.bodies, loaded.game.physics.bodies);
        assert_eq!(original.transforms, loaded.game.transforms);
        assert_eq!(original.hidden, loaded.game.hidden);
        assert_eq!(original.state.events, loaded.game.state.events);
    }
    assert_eq!(
        save(&s, &original, None, &user).unwrap(),
        save(&s, &loaded.game, None, &user).unwrap()
    );
}

#[test]
fn unloaded_region_state_survives_a_fresh_stream_and_reattaches_support() {
    let user = br#"{"flags":[3,9],"keys":5}"#;
    let (saved, sleep) = {
        let scene = scene();
        let mut game = Game::new(&scene, &[], false);
        let mut cells = stream(0.);
        cells.update(ZERO);
        game.sync_partition(&cells);
        for i in 0..400 {
            game.tick(
                &scene,
                STEP,
                Input {
                    throw_ball: i == 80,
                    ..Default::default()
                },
            );
        }
        let support = game.player.support.unwrap();
        assert!(game.physics.partition_bodies().contains(&support));
        assert!(game.player.grounded);
        // Exercise sleep restoration deterministically. Settling after a
        // pile-up takes different numbers of ticks across CPU targets.
        let body = &mut game.physics.bodies[1];
        body.velocity = ZERO;
        body.spin = ZERO;
        body.sleep = 50;
        assert!(!cells.has_cell(1));
        cells.set_hidden(1, 2, true).unwrap();
        cells
            .set_material(
                1,
                1,
                Surface {
                    color: X,
                    ..Surface::default()
                },
            )
            .unwrap();
        let bytes = save(&scene, &game, Some(&cells), user).unwrap();
        (bytes, game.physics.bodies[1].sleep)
    };
    let scene = scene();
    let mut fresh = stream(0.);
    fresh.set_hidden(0, 1, true).unwrap();
    let Restored {
        mut game,
        user: inventory,
    } = restore(&scene, &[], Some(&mut fresh), &saved).unwrap();
    assert_eq!(inventory, user);
    assert_eq!(game.physics.bodies[1].sleep, sleep);
    assert_eq!(sleep, 50);
    assert!(fresh.get_override(0, 1).is_none());
    assert_eq!(fresh.stats().overrides, 2);
    assert!(!fresh.has_cell(1));
    let idx = game.player.support.unwrap();
    assert!(game.physics.partition_bodies().contains(&idx));
    assert_eq!(game.physics.bodies[idx].p, Y * 0.5);
    assert_eq!(save(&scene, &game, Some(&fresh), user).unwrap(), saved);
    fresh.update(X * 768.);
    game.sync_partition(&fresh);
    assert_eq!(fresh.actor_cells(), [1]);
    assert_eq!(fresh.actors()[0].id, 1);
    assert_eq!(fresh.actors()[0].mat.color, X);
    assert_eq!(game.physics.partition_bodies().len(), 1);
    assert!(game.player.support.is_none());
}

#[test]
fn external_range_completion_obeys_recovered_edits() {
    let s = scene();
    let g = Game::new(&s, &[], false);
    let mut local = stream(0.);
    local.set_hidden(1, 2, true).unwrap();
    let saved = save(&s, &g, Some(&local), &[]).unwrap();
    let payload = pack(0.);
    let prefix = Catalog::prefix_len(&payload[..64]).unwrap();
    let mut world = Stream::new(Asset::external(&payload[..prefix]).unwrap());
    let Restored { mut game, .. } = restore(&s, &[], Some(&mut world), &saved).unwrap();
    assert!(game.physics.partition_active());
    let near = world.take_requests().pop().unwrap();
    world.update(X * 768.);
    let far = world.take_requests().pop().unwrap();
    assert!(!world.pending(near));
    let offset = far.offset as usize;
    assert!(world
        .finish_request(far, &payload[offset..offset + far.length as usize])
        .unwrap());
    world.update(X * 768.);
    game.sync_partition(&world);
    assert_eq!(world.actors().len(), 1);
    assert_eq!(game.physics.partition_bodies().len(), 1);
}

fn replace(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    let crc = checksum(data);
    data[12..16].copy_from_slice(&crc.to_le_bytes());
}

#[test]
fn malformed_lengths_and_semantic_errors_fail_before_region_commit() {
    let scene = scene();
    let game = Game::new(&scene, &[], false);
    let mut src = stream(0.);
    src.set_hidden(1, 2, true).unwrap();
    let bytes = save(&scene, &game, Some(&src), b"user").unwrap();
    let mut dst = stream(0.);
    dst.set_hidden(0, 1, true).unwrap();
    dst.update(ZERO);
    let old = (dst.save_state(), dst.stats(), dst.revision());
    let mut reject = |data: &[u8]| {
        assert!(restore(&scene, &[], Some(&mut dst), data).is_err());
        assert_eq!((dst.save_state(), dst.stats(), dst.revision()), old);
    };
    for n in 0..bytes.len() {
        reject(&bytes[..n]);
    }
    for i in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        reject(&bad);
    }
    let end = HEADER + u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
    for (offset, value) in [
        (8, 0),
        (24, u32::MAX),
        (28, u32::MAX),
        (32, u32::MAX),
        (36, 1),
        (HEADER, 2),
        (HEADER + 4, 33),
        (HEADER + 8, 65535),
        (HEADER + 12, 1),
        (HEADER + 16, 4),
        (HEADER + 20, 2),
        (HEADER + 24, 1234),
        (HEADER + 32, f32::NAN.to_bits()),
        (HEADER + 36, 1),
        (HEADER + 40, 128),
        (HEADER + 44, STEP.to_bits()),
        (HEADER + 76, u32::MAX),
        (HEADER + 208, f32::INFINITY.to_bits()),
        // Last 72 bytes are one collider order slot followed by its state.
        (end - 72, 0),
        (end - 68, f32::NAN.to_bits()),
        (end - 44, 0),
        (end - 8, 51),
        (end - 4, 2),
        (end + 8, u32::MAX),
        (end + 20, 0),
    ] {
        let mut bad = bytes.clone();
        replace(&mut bad, offset, value);
        reject(&bad);
    }
    let mut extra = bytes.clone();
    extra.push(0);
    replace(&mut extra, 8, bytes.len() as u32 + 1);
    reject(&extra);
}

#[test]
fn scene_identity_checks_physics_and_cover_while_ignoring_render_camera() {
    let mut scene = scene();
    let cover = [Scatter {
        kind: FIR,
        pos: X * 9.,
        size: ONE,
        rot: Quat::IDENTITY,
        mat: Surface::default(),
    }];
    let game = Game::new(&scene, &cover, false);
    let saved = save(&scene, &game, None, &[]).unwrap();
    scene.camera.pos += X * 5.;
    scene.settings[field::EXPOSURE] += 1.;
    let copy = restore(&scene, &cover, None, &saved).unwrap();
    assert_eq!(
        game.player.camera.encode(),
        copy.game.player.camera.encode()
    );
    assert_eq!(game.player.spawn.encode(), copy.game.player.spawn.encode());
    assert!(restore(&scene, &[], None, &saved).is_err());
    assert!(restore(&scene, &cover, Some(&mut stream(0.)), &saved).is_err());
    scene.settings[field::GRAVITY] += 1.;
    assert!(restore(&scene, &cover, None, &saved).is_err());
    scene.settings[field::GRAVITY] -= 1.;
    scene.ground.seed += 1;
    assert!(restore(&scene, &cover, None, &saved).is_err());
    scene.ground.seed -= 1;
    scene.actors[0].pos.x += 0.1;
    assert!(restore(&scene, &cover, None, &saved).is_err());
}

#[test]
fn wrong_pack_does_not_change_live_stream_and_invalid_live_values_are_rejected() {
    let scene = scene();
    let mut game = Game::new(&scene, &[], false);
    let data = save(&scene, &game, Some(&stream(0.)), &[]).unwrap();
    assert!(restore(&scene, &[], None, &data).is_err());
    let mut other = stream(1.);
    other.set_hidden(1, 2, true).unwrap();
    let old = other.save_state();
    assert!(restore(&scene, &[], Some(&mut other), &data).is_err());
    assert_eq!(old, other.save_state());
    assert!(save(&scene, &game, None, &vec![0; MAX_USER_BYTES + 1]).is_err());
    game.physics.bodies[1].p.y = f32::NAN;
    assert!(save(&scene, &game, None, &[]).is_err());
    game.physics.bodies[1].p.y = 0.;
    game.state.thrown = 4;
    assert!(save(&scene, &game, None, &[]).is_err());
}

#[test]
fn gallery_hit_survives_restart_and_reset_reuses_projectile_slots() {
    let mut s = Scene::blank(STAGE, 0);
    s.camera = Camera::new(Y * 1.61, Y * 1.61 - Z, 63.);
    s.spawn(Actor {
        action: TARGET,
        amplitude: 0.,
        size: v(2., 2., 0.12),
        ..Actor::new(BOX, Y * 1.7 - Z * 2.)
    })
    .unwrap();
    let mut g = Game::new(&s, &[], false);
    for i in 0..30 {
        g.tick(
            &s,
            STEP,
            Input {
                throw_ball: i == 0,
                ..Default::default()
            },
        );
    }
    assert!(g.state.completed && g.finish_time.is_some());
    let mut resumed = restore(&s, &[], None, &save(&s, &g, None, &[]).unwrap())
        .unwrap()
        .game;
    for i in 0..110 {
        for game in [&mut g, &mut resumed] {
            game.tick(
                &s,
                STEP,
                Input {
                    interact: i == 20,
                    throw_ball: i == 56,
                    ..Default::default()
                },
            );
        }
        assert_eq!(g.transforms, resumed.transforms);
        assert_eq!(g.state.events, resumed.state.events);
        assert_eq!(g.state.collected, resumed.state.collected);
        if i == 22 {
            assert_eq!(g.state.thrown, 0);
            resumed = restore(&s, &[], None, &save(&s, &resumed, None, &[]).unwrap())
                .unwrap()
                .game;
        }
    }
    assert!(resumed.state.completed);
    assert_eq!(resumed.actors.len(), 2);
}

#[cfg(feature = "worlds")]
#[test]
fn bundled_worlds_and_flight_checkpoints_round_trip() {
    for preset in [0, 1, 2, 4] {
        let scene = Scene::new(preset);
        for at_camera in [false, true] {
            let mut g = Game::new(&scene, &[], at_camera);
            for i in 0..30 {
                play(&scene, &mut g, i);
            }
            let bytes = save(&scene, &g, None, b"demo").unwrap();
            let fresh = restore(&scene, &[], None, &bytes).unwrap();
            assert_eq!(fresh.game.course, g.course);
            assert_eq!(save(&scene, &fresh.game, None, &fresh.user).unwrap(), bytes);
        }
    }
}

#[cfg(feature = "constraints")]
mod systems;
