use super::*;
use crate::{events::*, math::*};
#[cfg(all(feature = "gameplay", feature = "worlds"))]
use crate::{player::Input, runtime::Game, scene::Scene, terrain::ALPINE};

fn rms(signal: &[f32]) -> f32 {
    (signal.iter().map(|x| x * x).sum::<f32>() / signal.len() as f32).sqrt()
}
fn stereo_power(signal: &[f32]) -> [f32; 2] {
    [0, 1].map(|i| signal.iter().skip(i).step_by(2).map(|x| x * x).sum())
}

#[test]
fn each_event_has_an_attack_and_a_finite_tail() {
    for events in [
        EVENT_PICKUP,
        EVENT_WIN,
        EVENT_SWITCH,
        EVENT_JUMP,
        EVENT_THROW,
        EVENT_SPLASH,
        EVENT_IMPACT,
    ] {
        let mut mixer = Mixer::new(16000.);
        let mut buffer = vec![0.; 16000 * 2 * 5];
        mixer.render(
            SoundState {
                events,
                ..SoundState::default()
            },
            &mut buffer,
        );
        assert!(buffer.iter().all(|n| n.is_finite() && n.abs() < 0.5));
        assert!(rms(&buffer[..3200]) > 0.004, "event {events} was inaudible");
        assert!(
            rms(&buffer[128000..]) < 0.00005,
            "event {events} did not decay"
        );
    }
}

#[test]
fn camera_turn_pans_an_already_playing_world_source() {
    let mut m = Mixer::new(48000.);
    m.play_at(Cue::Beacon, X * 4., 1.);
    let mut signal = [0.; 8192];
    m.render(SoundState::default(), &mut signal);
    let [l, r] = stereo_power(&signal);
    assert!(r > 8. * l && l > 0.);
    let turned = SoundState {
        listener: Listener {
            position: ZERO,
            forward: Z,
            right: -X,
        },
        ..Default::default()
    };
    m.render(turned, &mut signal);
    let [l, r] = stereo_power(&signal[4096..]);
    assert!(l > 5. * r && r > 0.);
    let mut far = Mixer::new(48000.);
    far.play_at(Cue::Beacon, X * 4. + Y * 38., 1.);
    far.render(SoundState::default(), &mut signal);
    assert!(stereo_power(&signal)[1] < 0.15 * l);
}

#[test]
fn footsteps_respond_to_the_ground_and_an_airborne_landing() {
    let steps = |footing, wet| {
        let mut m = Mixer::new(16000.);
        let mut signal = vec![0.; 32000];
        m.render(
            SoundState {
                stride: 4.7,
                grounded: true,
                footing,
                wet,
                ..Default::default()
            },
            &mut signal,
        );
        assert!(rms(&signal) > 0.003);
        signal
    };
    let earth = steps(Footing::Earth, false);
    for foot in [
        steps(Footing::Stone, false),
        steps(Footing::Metal, false),
        steps(Footing::Earth, true),
    ] {
        let change: Vec<f32> = earth.iter().zip(foot).map(|(x, y)| x - y).collect();
        assert!(rms(&change) > 0.002);
    }
    let mut m = Mixer::new(16000.);
    let mut signal = [0.; 3200];
    m.render(
        SoundState {
            velocity: -Y * 8.,
            ..Default::default()
        },
        &mut signal,
    );
    // Falling adds a little air noise before the actual step.
    assert!(rms(&signal) < 0.003);
    m.render(
        SoundState {
            grounded: true,
            ..Default::default()
        },
        &mut signal,
    );
    assert!(rms(&signal) > 0.01);
}

#[test]
fn event_and_ambient_audio_survive_irregular_buffer_boundaries() {
    let s = SoundState {
        breeze: 0.54,
        water: 0.76,
        water_pan: -0.3,
        stride: 4.7,
        gate: 0.6,
        emitters: Emitters {
            impact: Some((-X * 4., 13.)),
            ..Default::default()
        },
        events: EVENT_IMPACT | EVENT_PICKUP,
        ..Default::default()
    };
    let mut reference = vec![0.; 44100 * 3];
    Mixer::new(44100.).render(s, &mut reference);
    assert!(rms(&reference) > 0.005);
    let mut m = Mixer::new(44100.);
    let mut streamed = vec![0.; reference.len()];
    let mut controls = s;
    for block in streamed.chunks_mut(254) {
        m.render(controls, block);
        controls.events = 0;
    }
    assert!(reference == streamed);
}

#[test]
fn mute_clears_delayed_notes_and_does_not_replay_events() {
    let mut mixer = Mixer::new(48000.);
    let mut signal = [0.; 4096];
    let mut state = SoundState {
        events: EVENT_WIN,
        breeze: 1.,
        muted: true,
        ..Default::default()
    };
    mixer.render(state, &mut signal);
    assert!(signal.iter().all(|&x| x == 0.));
    state.muted = false;
    mixer.render(state, &mut signal);
    assert!(rms(&signal) > 0.01);
    state.muted = true;
    mixer.render(state, &mut signal);
    assert!(rms(&signal[..512]) > 0. && signal[1550..].iter().all(|&x| x == 0.));
    let mut quiet = vec![f32::NAN; 96001];
    mixer.render(SoundState::default(), &mut quiet);
    assert!(quiet.iter().all(|&x| x == 0.));
}

#[test]
fn signal_remains_bounded_across_sample_rates_and_voice_overload() {
    for rate in [8000., 44100., 48000., 96000., 192000., f32::NAN] {
        let mut m = Mixer::new(rate);
        let mut buf = [0.; 2048];
        for i in 0..12 {
            for _ in 0..20 {
                m.play_at(Cue::Impact, X, 2.);
            }
            let s = SoundState {
                events: u32::MAX,
                breeze: 1.7,
                water: 0.9,
                stride: 9.,
                pan: f32::NAN,
                velocity: -Z * 18.,
                flying: i % 2 == 0,
                ..Default::default()
            };
            m.render(s, &mut buf);
            assert!(buf.iter().all(|x| x.is_finite() && x.abs() <= 0.951));
            assert!(rms(&buf) > 0.01);
        }
    }
}

#[cfg(feature = "scene")]
#[test]
fn ambient_audio_tracks_the_camera_without_a_game() {
    use crate::{
        scene::{field, kind, Actor, Camera, Scene, HIDDEN},
        terrain::STAGE,
    };
    let mut scene = Scene::blank(STAGE, 0);
    scene.camera = Camera::new(ZERO, -Z, 60.);
    scene.actors = vec![
        Actor::new(kind::GATE, X * 4.),
        Actor::new(kind::GATE, -X),
        Actor::new(kind::WIND, -Z),
        Actor::new(kind::CHARGE, Z),
    ];
    scene.actors[1].flags |= HIDDEN;
    scene.settings[field::WIND] = 0.6;
    let state = SoundState::ambient(&scene, scene.camera, false);
    assert_eq!(state.breeze, 0.6);
    assert_eq!(state.emitters.arch, Some(X * 4.));
    assert_eq!(state.emitters.flag, Some(-Z));
    assert!(state.emitters.beacon.is_none());
    assert!(state.gate > 0. && state.pan > 0.99);
    let mut signal = [0.; 8192];
    Mixer::new(48000.).render(state, &mut signal);
    assert!(rms(&signal) > 0.001);
    let reverse = SoundState::ambient(&scene, Camera::new(ZERO, Z, 60.), true);
    assert!(reverse.pan < -0.99 && reverse.muted);
}

#[cfg(all(feature = "gameplay", feature = "worlds"))]
#[test]
fn real_scene_tracks_active_beacons_and_support() {
    let scene = Scene::new(ALPINE);
    let mut game = Game::new(&scene, &[], false);
    let initial = SoundState::from_scene(&scene, game.camera(), Some(&game), false);
    assert!(initial.emitters.beacon.is_some() && initial.emitters.arch.is_some());
    let mut metal = false;
    for _ in 0..205 {
        let destination = if game.state.collected == 0 {
            v(-1., 0., 6.3)
        } else {
            v(-2.87, 0., -1.7)
        };
        let d = destination - game.player.feet;
        game.tick(
            &scene,
            1. / 60.,
            Input {
                forward: 1.,
                yaw: d.x.atan2(-d.z),
                ..Default::default()
            },
        );
        let s = SoundState::from_scene(&scene, game.camera(), Some(&game), false);
        if s.footing == Footing::Metal {
            assert!(s.grounded && s.water > 0.);
            let first = initial.emitters.beacon.unwrap();
            assert!((s.emitters.beacon.unwrap() - first).len() > 5.);
            metal = true;
            break;
        }
    }
    assert!(metal);
    let course = Scene::new(4);
    let game = Game::new(&course, &[], false);
    let s = SoundState::from_scene(&course, game.camera(), Some(&game), false);
    assert!(s.course && s.flying && s.emitters.beacon == game.flight_target());
}

#[test]
fn timed_mix() {
    use std::{hint::black_box, time::Instant};
    let mut mixer = Mixer::new(48000.);
    let mut state = SoundState {
        breeze: 0.7,
        water: 0.61,
        gate: 0.4,
        stride: 4.7,
        grounded: true,
        ..Default::default()
    };
    let mut block = [0.; 4096];
    let mut times = [0f64; 240];
    let mut power = 0.;
    let mut peak = 0f32;
    for (i, t) in times.iter_mut().enumerate() {
        state.events = match i {
            40 | 80 | 120 => EVENT_PICKUP,
            160 => EVENT_WIN,
            _ if i % 31 == 0 => EVENT_IMPACT,
            _ => 0,
        };
        state.cells = (i / 40).min(3) as u32;
        let start = Instant::now();
        mixer.render(black_box(state), black_box(&mut block));
        *t = start.elapsed().as_secs_f64() * 1000.;
        power += rms(&block).powi(2);
        peak = block.iter().fold(peak, |m, x| m.max(x.abs()));
    }
    let level = (power / times.len() as f32).sqrt();
    times.sort_by(f64::total_cmp);
    eprintln!("48 kHz stereo / 2048 frames / 240 blocks, median {:.3} ms, p95 {:.3} ms, RMS {level:.5}, peak {peak:.5}",times[120],times[227]);
    assert!(level > 0.008 && peak > 0.05 && peak < 0.5);
}

#[test]
fn ambient_layers_follow_the_bank_and_air_speed() {
    let render = |state: SoundState| {
        let mut buffer = vec![0.; 48000];
        Mixer::new(24000.).render(state, &mut buffer);
        buffer
    };
    let shore = render(SoundState {
        water: 1.,
        water_pan: -0.8,
        ..Default::default()
    });
    let [l, r] = stereo_power(&shore);
    assert!(r > 0. && l > 4. * r);
    let wind = render(SoundState {
        breeze: 0.6,
        ..Default::default()
    });
    let flight = render(SoundState {
        breeze: 0.6,
        flying: true,
        velocity: -Z * 20.,
        ..Default::default()
    });
    assert!(rms(&wind) > 0.001 && rms(&flight) > rms(&wind) * 2.);
    let pulse = render(SoundState {
        gate: 1.,
        ..Default::default()
    });
    assert!(rms(&pulse[..6000]) > 0.001);
    let mut m = Mixer::new(16000.);
    let mut gate = vec![0.; 16000 * 2 * 5];
    m.render(
        SoundState {
            gate: 1.,
            ..Default::default()
        },
        &mut gate,
    );
    assert!(rms(&gate[128000..]) < 0.00001);
}
