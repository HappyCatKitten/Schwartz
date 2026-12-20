use super::*;
use crate::{
    math::{v, X, ZERO},
    scene::WORLD_SIZE,
};

fn street() -> Settings {
    let mut s = [0.; WORLD_SIZE];
    s[field::WATER_ON] = 2.;
    s[field::WIND] = 1.89;
    s[field::MOTES] = 1.65;
    s
}

#[test]
fn film_is_opt_in_and_lakes_keep_their_water() {
    let mut s = street();
    let mut w = Weather::from_settings(&s);
    assert_eq!(w.current().wetness, 1.);
    assert_eq!(w.current().rain, 0.825);
    assert_eq!(w.sample(&s, 0., ZERO, 2, true).water, 2.);
    s[field::MOTES] = 0.;
    let wet = w.sample(&s, 1., ZERO, 2, false);
    assert_eq!(wet.rain_particles, Some(0));
    assert_eq!(wet.water, 2.);
    w.set(Conditions::CLEAR);
    let dry = w.sample(&s, 2., ZERO, 2, false);
    assert_eq!(dry.water, 0.);
    assert_eq!(dry.rain_particles, Some(0));
    s[field::WATER_ON] = 1.;
    s[field::MOTES] = 1.;
    w.follow_scene();
    let lake = w.sample(&s, 3., ZERO, 2, false);
    assert_eq!(lake.water, 1.);
    assert_eq!(lake.rain_particles, None);
    assert_eq!(lake.uniforms.weather, [0.; 4]);
    w.set(Conditions::from_settings(&street()));
    assert_eq!(w.sample(&s, 4., ZERO, 2, false).water, 1.);
    s[field::WATER_ON] = 0.;
    assert_eq!(w.sample(&s, 5., ZERO, 2, false).water, 2.);
    w.follow_scene();
    w.sync_scene(&s);
    assert_eq!(w.current().wetness, 0.);
    assert_eq!(w.sample(&s, 6., ZERO, 2, false).water, 0.);
}

#[test]
fn transition_integrates_wind_across_the_end_of_a_fade() {
    fn run(times: &[f32]) -> Weather {
        let s = street();
        let mut w = Weather::default();
        w.set(Conditions {
            wind: [-6., 12.],
            ..Conditions::CLEAR
        });
        w.sample(&s, 0., ZERO, 2, true);
        w.transition(
            Conditions {
                wind: [14., -2.],
                rain: 1.,
                ..Conditions::CLEAR
            },
            2.,
        );
        for &t in times {
            w.sample(&s, t, ZERO, 2, false);
        }
        w
    }
    let half = run(&[1.]);
    assert_eq!(half.current().wind, [4., 5.]);
    assert_eq!(half.current().rain, 0.5);
    let slow = run(&[3.]);
    let fast = run(&(1..=270).map(|k| k as f32 / 90.).collect::<Vec<_>>());
    assert_eq!(fast.current(), slow.current());
    for (n, expected) in [22., 8.].iter().enumerate() {
        assert!((slow.wind_travel[n] - expected).abs() < 1e-10);
        assert!((fast.wind_travel[n] - expected).abs() < 1e-10);
    }
}

#[test]
fn camera_motion_excludes_teleports_and_pauses() {
    let mut w = Weather::default();
    let mut capture = |time, eye, reset| {
        w.sample(&street(), time, eye, 2, reset)
            .uniforms
            .weather_motion
    };
    assert_eq!(capture(0., ZERO, false), [0.; 4]);
    assert_eq!(capture(0.0625, X, false), [16., 0., 0., 0.0625]);
    assert_eq!(capture(0.0625, X, false), [0.; 4]);
    assert_eq!(capture(0.125, X * 500., false), [0.; 4]);
    assert_eq!(capture(0.1875, X * 501., true), [0.; 4]);
    assert_eq!(capture(3., X * 502., false), [0.; 4]);
    assert_eq!(capture(3.0625, v(f32::NAN, 0., 0.), false), [0.; 4]);
    assert_eq!(capture(0., ZERO, false), [0.; 4]);
}

#[test]
fn retarget_pause_and_rewind_preserve_continuity() {
    let s = street();
    let mut w = Weather::from_settings(&s);
    let initial = w.current();
    let clear = Conditions::CLEAR;
    w.sample(&s, 0., ZERO, 2, true);
    w.transition(clear, 2.);
    let mid = w.sample(&s, 1., ZERO, 2, false);
    assert_eq!(w.current(), initial.lerp(clear, 0.5));
    let wet = Conditions {
        wetness: 1.,
        ..clear
    };
    w.transition(wet, 1.);
    let still = w.sample(&s, 1., ZERO, 2, false);
    assert_eq!(mid, still);
    w.sync_scene(&[0.; WORLD_SIZE]);
    let pose = w.sample(&s, 1.5, ZERO, 2, false);
    assert_eq!(pose.uniforms.weather[1], 0.75);
    w.rewind();
    assert_eq!(w.current(), initial.lerp(clear, 0.5));
    assert_eq!(w.sample(&s, 0., ZERO, 2, true).uniforms.weather_flow[0], 0.);
    assert_eq!(
        w.sample(&s, 0.5, ZERO, 2, false).uniforms.weather,
        pose.uniforms.weather
    );
    assert_eq!(w.sample(&s, 1., ZERO, 2, false).water, 2.);
    assert_eq!(w.current(), wet);
    w.transition(clear, -1.);
    assert_eq!(w.current(), clear);
}

#[test]
fn phase_wraps_are_continuous_across_all_three_bands() {
    let mut w = Weather::default();
    let s = street();
    w.set(Conditions {
        wind: [32., -16.],
        rain: 1.,
        ..Conditions::CLEAR
    });
    let a = w.sample(&s, 127.984375, ZERO, 2, true).uniforms;
    let b = w.sample(&s, 128., ZERO, 2, false).uniforms;
    assert_eq!(b.weather_flow[2], 0.);
    let delta = |after: f32, before: f32, period: f32| {
        (after - before + 0.5 * period).rem_euclid(period) - 0.5 * period
    };
    for (band, wind) in [(16., 0.75), (32., 1.), (64., 1.5)] {
        assert_eq!(
            delta(b.weather_wind[2] * wind, a.weather_wind[2] * wind, band),
            0.5 * wind
        );
        assert_eq!(
            delta(b.weather_wind[3] * wind, a.weather_wind[3] * wind, band),
            -0.25 * wind
        );
        let height = 0.5 * band;
        let fall = (8.75_f32 * 128. / height).round() * height / 128.;
        let dy = delta(-fall * b.weather_flow[2], -fall * a.weather_flow[2], height);
        assert!((dy + fall / 64.).abs() < 1e-4);
    }
    assert_eq!(delta(b.weather_flow[0], a.weather_flow[0], 4096.), 1.5);
    assert_eq!(delta(b.weather_flow[1], a.weather_flow[1], 4096.), -0.75);
}

#[test]
fn controls_and_particle_budgets_are_bounded() {
    let mut w = Weather::default();
    let s = street();
    w.transition(
        Conditions {
            rain: 37.,
            wetness: f32::NAN,
            clouds: f32::INFINITY,
            mist: -1.,
            wind: [-33., 48.],
        },
        f32::NAN,
    );
    let c = w.current();
    assert_eq!(
        c,
        Conditions {
            rain: 1.,
            wind: [-32., 32.],
            ..Conditions::CLEAR
        }
    );
    for (q, n) in [3200, 8400, 16800, 26400, 26400].into_iter().enumerate() {
        for t in [f32::NAN, -f32::MAX, 0., f32::MAX, f32::INFINITY] {
            let frame = w.sample(&s, t, ZERO, q as u32, false);
            assert_eq!(frame.rain_particles, Some(n));
            assert_eq!(frame.water, 0.);
            let u = frame.uniforms;
            for row in [u.weather, u.weather_motion, u.weather_flow, u.weather_wind] {
                assert!(row.into_iter().all(f32::is_finite));
            }
        }
    }
}

#[test]
fn uniform_layout_matches_the_shader() {
    use std::mem::{offset_of, size_of};
    assert_eq!(offset_of!(Uniforms, weather), 0);
    assert_eq!(offset_of!(Uniforms, weather_wind), 16);
    assert_eq!(offset_of!(Uniforms, weather_flow), 32);
    assert_eq!(offset_of!(Uniforms, weather_motion), 48);
    assert_eq!(offset_of!(Uniforms, mist_lights), 64);
    assert_eq!(size_of::<Uniforms>(), 576);
    assert_eq!(offset_of!(crate::gpu::Frame, weather) % 16, 0);
    assert!(size_of::<crate::gpu::Frame>() <= 16384);
}

#[test]
fn masks_cover_every_sampled_mist_intersection() {
    use crate::{
        gpu::Frame,
        math::{smooth, Y},
        noise::Rng,
        scene::Camera,
    };
    // Independent ray/ellipsoid intersections, including rays starting
    // inside a lobe and rays one subpixel from tile boundaries.
    let mut random = Rng(7782);
    let mut hits = 0;
    let mut marked = 0;
    for _ in 0..40 {
        let eye = random.disc(40.) + Y * random.range(0.25, 8.);
        let camera = Camera::new(eye, random.disc(40.), random.range(25., 102.));
        let aspect = random.range(0.48, 2.4);
        let jitter = [random.range(-0.003, 0.003), random.range(-0.003, 0.003)];
        let mut f = Frame {
            clip: camera.matrices(aspect, jitter).0,
            eye: eye.with(0.),
            options: [2., 0., 32., 0.],
            ..Frame::default()
        };
        f.weather.weather[3] = 0.5;
        let mut volumes = [(ZERO, ZERO); 32];
        for (i, (light, volume)) in f.lights.iter_mut().zip(&mut volumes).enumerate() {
            let source = if i == 31 {
                eye
            } else {
                eye + random.disc(19.) + Y * random.range(-3., 8.)
            };
            let range = random.range(0.5, 25.);
            light.pos_radius = source.with(range);
            let t = smooth(1.25, 5.6, source.y);
            let center = source - eye - Y * t * (range * 0.14).min(1.8);
            let r = (range * 0.29).min(4.2);
            *volume = (center, v(1., 2.42 - 1.91 * t, 1.) / r);
        }
        bin_mist(&mut f);
        for (y, row) in f.weather.mist_lights.iter().enumerate() {
            for (x, &bits) in row.iter().enumerate() {
                marked += bits.count_ones();
                for (u, v) in [
                    (0.01, 0.01),
                    (0.99, 0.01),
                    (0.01, 0.99),
                    (0.99, 0.99),
                    (0.5, 0.5),
                ] {
                    let ray = camera.ray(
                        (x as f32 + u) / 8. - 1. + jitter[0],
                        (y as f32 + v) / 4. - 1. + jitter[1],
                        aspect,
                    );
                    for (i, &(center, inv)) in volumes.iter().enumerate() {
                        let c = center * inv;
                        let d = (ray * inv).norm();
                        let near = c - d * c.dot(d).max(0.);
                        if near.len2() < 1. {
                            hits += 1;
                            assert_ne!(bits & (1 << i), 0, "Missed lobe {i} in tile ({x},{y})");
                        }
                    }
                }
            }
        }
        f.weather.weather[3] = 0.;
        bin_mist(&mut f);
        assert_eq!(f.weather.mist_lights, [[0; 16]; 8]);
    }
    assert!(hits > 20000);
    assert!(marked < 40 * 32 * 16 * 8 / 2);
    eprintln!("{hits} valid ray/volume intersections, {marked} marked tile/light pairs");
}

#[test]
#[cfg(feature = "storm_sky")]
fn strikes_are_explicit_and_fit_one_existing_float() {
    let s = street();
    let mut w = Weather::from_settings(&s);
    let sample =
        |state: &mut Weather, q| state.sample(&s, 0., ZERO, q, false).uniforms.weather_flow[3];
    assert_eq!(sample(&mut w, 3), 0.);
    for (angle, expected) in [(0., 0), (90., 1024), (-90., 3072), (450., 1024)] {
        w.set_lightning(angle, 0.187, 0.48);
        for q in 0..4 {
            let code = sample(&mut w, q) as u32;
            assert_eq!(code & 4095, expected);
            assert_eq!((code >> 12) & 127, 19);
            assert_eq!(code >> 19, 15);
        }
    }
    w.set_lightning(359.91, 1.199, 1.);
    assert_eq!(w.lightning as f32 as u32, w.lightning);
    assert!(w.lightning < 1 << 24);
    let baseline = w.current();
    for (azimuth, age, power) in [
        (f32::NAN, 0.02, 1.),
        (0., -0.5, 1.),
        (0., 1.2, 1.),
        (0., 0.04, 0.),
        (0., 0.04, f32::INFINITY),
    ] {
        w.set_lightning(azimuth, age, power);
        assert_eq!(sample(&mut w, 3), 0.);
    }
    assert_eq!(baseline, w.current());
}
