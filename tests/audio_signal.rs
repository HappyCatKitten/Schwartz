//! DSP-level tests use the public Rust interface and generated PCM only.
#![cfg(feature = "audio")]

use schwartz::{
    audio::{Cue, Mixer, SoundState, Wall, Walls, MAX_MUSIC_FRAMES, MAX_WALLS},
    math::{v, TAU, X, Y, Z, ZERO},
};

const HZ: f32 = 48_000.;
fn power(s: &[f32]) -> f64 {
    s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / s.len() as f64
}

fn play(walls: &[Wall]) -> Vec<f32> {
    let mut m = Mixer::new(HZ);
    m.play_at(Cue::Splash, -6. * Z, 1.);
    // The host may install geometry after triggering the instrument.
    m.set_walls(walls).unwrap();
    let mut signal = vec![0.; 48_000];
    m.render(SoundState::default(), &mut signal);
    signal
}

fn barrier() -> Wall {
    Wall::new(-3. * Z, v(4., 3., 0.27), 1.)
}

// Integer frequency bins, twenty hertz apart in a half-second capture.
// The two channels have identical direct paths for a centred source.
// Sum the left-channel bin powers after applying a Hann window.
fn band(s: &[f32], lo: usize, hi: usize) -> f64 {
    let n = s.len() / 2;
    let left: Vec<_> = s
        .iter()
        .step_by(2)
        .enumerate()
        .map(|(i, &x)| {
            f64::from(x) * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos())
        })
        .collect();
    (lo..hi)
        .step_by(20)
        .map(|freq| {
            let a = std::f64::consts::TAU * freq as f64 / 48000.;
            let c = 2. * a.cos();
            let (mut y1, mut y2) = (0., 0.);
            for &x in &left {
                let y = x + c * y1 - y2;
                y2 = y1;
                y1 = y;
            }
            y1 * y1 + y2 * y2 - c * y1 * y2
        })
        .sum()
}

#[test]
fn measured_wall_loss_tracks_pitch_edge_and_material() {
    let clear = play(&[]);
    let wall = barrier();
    let shut = play(&[wall]);
    let edge = play(&[Wall {
        center: wall.center + X * 1.93,
        ..wall
    }]);
    let light = play(&[Wall {
        absorption: 0.31,
        ..wall
    }]);
    let thin = play(&[Wall {
        size: v(4., 3., 0.05),
        ..wall
    }]);
    let db = |blocked: f64, direct: f64| 10. * (blocked / direct).log10();
    let (a, b) = (power(&clear), power(&shut));
    let full = db(b, a);
    let low = db(band(&shut, 100, 480), band(&clear, 100, 480));
    let high = db(band(&shut, 3000, 6000), band(&clear, 3000, 6000));
    eprintln!("48 kHz, 0.5 s splash. RMS clear {:.7}, wall {:.7}, level {full:.2} dB, low {low:.2} dB, high {high:.2} dB, edge {:.2} dB",a.sqrt(),b.sqrt(),db(power(&edge),a));
    assert!(a.sqrt() > 0.001 && b > 0.);
    assert!(full < -13. && full > -30.);
    assert!(high < low - 9.);
    for middle in [&edge, &light, &thin] {
        assert!(power(middle) > b * 1.5 && power(middle) < a * 0.9);
    }
    for w in [
        Wall {
            absorption: 0.,
            ..wall
        },
        Wall {
            center: wall.center + X * 2.7,
            ..wall
        },
        Wall { center: Z, ..wall },
        Wall {
            center: -Z * 7.,
            ..wall
        },
    ] {
        assert_eq!(play(&[w]), clear);
    }
}

#[test]
fn rotated_panels_contact_points_and_invalid_edits() {
    let w = barrier();
    let rotated = Wall {
        size: v(0.27, 3., 4.),
        rotation: Y * 90.,
        ..w
    };
    let boxes = Walls::new(&[rotated]).unwrap();
    assert_eq!(boxes.len(), 1);
    let a = boxes.transmission(ZERO, -6. * Z);
    assert!((a - Walls::new(&[w]).unwrap().transmission(ZERO, -6. * Z)).abs() < 1e-5);
    assert_eq!(boxes.transmission(ZERO, -2.865 * Z), 1.);
    assert_eq!(boxes.transmission(-4. * Z, -6. * Z), 1.);
    assert_eq!(boxes.transmission(ZERO, ZERO), 1.);
    assert!(
        Walls::new(&[
            w,
            Wall {
                center: -4. * Z,
                ..w
            }
        ])
        .unwrap()
        .transmission(ZERO, -6. * Z)
            < a * 0.2
    );
    assert!(
        Walls::new(&[Wall {
            center: 2. * Y,
            size: v(3., 0.25, 4.),
            ..w
        }])
        .unwrap()
        .transmission(ZERO, 5. * Y)
            < 0.2
    );
    let mut m = Mixer::new(HZ);
    m.set_walls(&[w]).unwrap();
    assert!(m.set_walls(&[w; MAX_WALLS + 1]).is_err());
    for bad in [
        Wall {
            center: X * f32::INFINITY,
            ..w
        },
        Wall { size: ZERO, ..w },
        Wall {
            absorption: f32::NAN,
            ..w
        },
        Wall {
            rotation: Y * f32::NAN,
            ..w
        },
    ] {
        assert!(m.set_walls(&[bad]).is_err());
    }
    m.play_at(Cue::Splash, -6. * Z, 1.);
    let mut out = vec![0.; 48_000];
    m.render(SoundState::default(), &mut out);
    assert_eq!(out, play(&[w]));
}

#[test]
fn live_opening_slews_existing_voice_and_local_bus_is_unaffected() {
    let blocked = SoundState {
        walls: Walls::new(&[barrier()]).unwrap(),
        ..Default::default()
    };
    let run = |open: bool| {
        let mut m = Mixer::new(HZ);
        let mut output = vec![0.; 18432];
        m.play_at(Cue::Beacon, -6. * Z, 1.);
        m.render(blocked, &mut output[..4096]);
        if open {
            m.set_walls(&[]).unwrap();
        }
        m.render(blocked, &mut output[4096..]);
        output
    };
    let a = run(true);
    let b = run(false);
    assert_eq!(&a[..4096], &b[..4096]);
    assert!((a[4096] - b[4096]).abs() < 0.0001);
    assert!(power(&a[12000..]) > 22. * power(&b[12000..]));
    let local = |s: SoundState| {
        let mut m = Mixer::new(HZ);
        let mut signal = vec![0.; 8192];
        m.configure_music(4096, 0.18).unwrap();
        m.push_music(&pcm(4096));
        m.render(
            SoundState {
                events: schwartz::events::EVENT_PICKUP,
                ..s
            },
            &mut signal,
        );
        signal
    };
    assert_eq!(local(blocked), local(SoundState::default()));
}

#[cfg(feature = "scene")]
#[test]
fn scene_adapter_tracks_real_boxes_and_retains_nearest_walls() {
    use schwartz::{
        scene::{kind, Actor, Camera, Scene, GHOST, HIDDEN},
        terrain::STAGE,
    };
    let mut scene = Scene::blank(STAGE, 3);
    scene.camera = Camera::new(ZERO, -Z, 65.);
    let mut panel = Actor::new(kind::BOX, -3. * Z);
    panel.size = v(0.27, 3., 4.);
    panel.rot = Y * 90.;
    let ambient = |s: &Scene| SoundState::ambient(s, s.camera, false);
    let run = |s: &Scene| {
        let mut m = Mixer::new(HZ);
        let mut stereo = vec![0.; 8192];
        m.play_at(Cue::Impact, -6. * Z, 1.);
        m.render(ambient(s), &mut stereo);
        power(&stereo)
    };
    let direct = run(&scene);
    scene.actors.push(panel);
    let through = run(&scene);
    assert!(through > 0. && through < direct * 0.1);
    scene.actors[0].flags |= HIDDEN;
    assert_eq!(run(&scene), direct);
    scene.actors[0].flags = 0;
    scene.actors[0].body = GHOST;
    assert_eq!(run(&scene), direct);
    for j in 0..MAX_WALLS + 8 {
        scene
            .actors
            .push(Actor::new(kind::BOX, X * (30. + j as f32)));
    }
    scene.actors.push(panel);
    assert_eq!(ambient(&scene).walls.len(), MAX_WALLS);
    assert_eq!(run(&scene), through);
    scene.actors.last_mut().unwrap().pos += X * 5.;
    assert_eq!(run(&scene), direct);
}

fn pcm(frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let t = i as f32 * TAU / HZ;
            [0.24 * (373. * t).sin(), 0.45 * (229. * t).cos()]
        })
        .collect()
}

#[test]
fn partial_pushes_irregular_reads_and_repeated_wraps_are_bit_exact() {
    let count = 30_011;
    let state = SoundState::default();
    let input = pcm(count);
    let mut reference = vec![0.; input.len()];
    let mut m = Mixer::new(HZ);
    m.configure_music(count, 0.6).unwrap();
    assert_eq!(m.push_music(&input), count);
    m.render(state, &mut reference);
    assert!(power(&reference) > 0.01);
    for i in [1800, 8567, 22009, 30010] {
        assert_eq!(reference[2 * i], input[2 * i] * 0.6);
        assert_eq!(reference[2 * i + 1], input[2 * i + 1] * 0.6);
    }
    for cap in [1, 37, 353, 1025] {
        let mut m = Mixer::new(HZ);
        let mut out = vec![0.; input.len()];
        m.configure_music(cap, 0.6).unwrap();
        let (mut r, mut w, mut i) = (0, 0, 0);
        while r < count {
            let n = [507, 1, 39, 716, 11, 94][i % 6];
            let queued = w - r;
            let accepted = m.push_music(&input[2 * w..2 * (w + n).min(count)]);
            assert_eq!(accepted, n.min(count - w).min(cap - queued));
            w += accepted;
            let take = [2, 67, 211, 12, 53][i % 5].min(w - r);
            assert!(take > 0);
            m.render(state, &mut out[2 * r..2 * (r + take)]);
            r += take;
            assert_eq!(m.music_stats().queued, w - r);
            i += 1;
        }
        assert_eq!(out, reference);
        let stats = m.music_stats();
        assert_eq!(
            (stats.played, stats.queued, stats.underruns, stats.missing),
            (count as u64, 0, 0, 0)
        );
    }
}

#[test]
fn gaps_fade_count_once_and_recover_without_a_click() {
    let mut m = Mixer::new(HZ);
    let s = SoundState::default();
    let mut out = [0.; 2048];
    m.configure_music(1024, 1.).unwrap();
    m.render(s, &mut out);
    assert_eq!(m.music_stats().underruns, 0);
    m.push_music(&[0.5; 2048]);
    m.render(s, &mut out);
    assert_eq!(out[2047], 0.5);
    m.render(s, &mut out[..14]);
    assert_eq!(m.music_stats().missing, 7);
    assert!(m.music_stats().starved);
    // Opposite polarity for one frame, then a second interruption.
    m.push_music(&[-0.5; 2]);
    m.render(s, &mut out[14..]);
    assert!(out.windows(3).all(|s| (s[0] - s[2]).abs() < 0.008));
    assert!(out[304..].iter().all(|&x| x == 0.));
    m.render(s, &mut out);
    let stats = m.music_stats();
    assert_eq!(
        (stats.underruns, stats.missing, stats.played),
        (2, 2047, 1025)
    );
    assert!(out.iter().all(|&x| x == 0.));
    assert_eq!(m.push_music(&[-0.5; 2048]), 1024);
    m.finish_music();
    assert_eq!(m.push_music(&[1., 1.]), 0);
    m.render(s, &mut out);
    assert!(out[0] < 0. && out[0] > -0.004);
    assert_eq!(out[2047], -0.5);
    m.render(s, &mut out[..286]);
    assert!(!m.music_stats().ended);
    m.render(s, &mut out[286..]);
    let stats = m.music_stats();
    assert!(stats.ended && !stats.starved);
    assert_eq!(
        (stats.underruns, stats.missing, stats.played),
        (2, 2047, 2049)
    );
    assert!(out[286..].iter().all(|&x| x == 0.));
}

#[test]
fn gain_bounds_and_mute_preserve_queue_integrity() {
    let mut m = Mixer::new(HZ);
    let mut out = [0.; 8192];
    let s = SoundState::default();
    assert!(m.set_music_gain(1.).is_err());
    assert_eq!(m.push_music(&[1., 1.]), 0);
    m.configure_music(4096, 0.5).unwrap();
    assert_eq!(m.push_music(&[1.]), 0);
    assert_eq!(m.push_music(&[f32::NAN, f32::INFINITY]), 1);
    assert_eq!(m.push_music(&[10.; 8192]), 4095);
    let good = m.music_stats();
    for capacity in [0, MAX_MUSIC_FRAMES + 1, usize::MAX] {
        assert!(m.configure_music(capacity, 1.).is_err());
    }
    for gain in [f32::NAN, f32::INFINITY, -1., 2.01] {
        assert!(m.configure_music(1, gain).is_err());
        assert!(m.set_music_gain(gain).is_err());
    }
    let muted = SoundState { muted: true, ..s };
    m.render(muted, &mut out);
    assert_eq!(m.music_stats(), good);
    assert!(out.iter().all(|&x| x == 0.));
    m.render(s, &mut out[..2048]);
    assert!(out[..2].iter().all(|&x| x == 0.));
    assert_eq!(out[2047], 0.5);
    m.set_music_gain(0.).unwrap();
    m.render(s, &mut out[2048..]);
    assert!((out[2048] - 0.5).abs() < 0.005);
    assert!(out[8191] < 0.001 && out[8191] > 0.);
    m.stop_music();
    assert_eq!(m.music_stats(), Default::default());
    m.configure_music(1, 2.).unwrap();
    m.finish_music();
    assert!(m.music_stats().ended);
    assert_eq!(m.push_music(&[1., 1.]), 0);
}
