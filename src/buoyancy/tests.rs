use super::*;

#[test]
fn curved_trail_offsets_keep_centimetre_precision_and_reject_bad_history() {
    let mut p = [
        -30., 4., 1.8, 2., 1.5, -31.125, 3.5, -32., 4.65, -33., 8., -32.5, 11.,
    ];
    let [head, trail] = pack_wake(p).unwrap();
    assert_eq!(f32::from_bits(head[0]), p[0]);
    assert_eq!(head[3] >> 16, 1536);
    for (word, pair) in trail.iter().zip(p[5..].chunks_exact(2)) {
        let dx = *word as i16 as f32 / 128.;
        let dz = (*word >> 16) as i16 as f32 / 128.;
        assert!((dx + p[0] - pair[0]).abs() < 0.004);
        assert!((dz + p[1] - pair[1]).abs() < 0.004);
    }
    for bad in [226., f32::NAN, f32::INFINITY] {
        p[7] = bad;
        assert!(pack_wake(p).is_err());
    }
}

fn drive(seconds: f32, throttle: f32, steer: f32) -> Drive {
    Drive {
        seconds,
        sea_level: 4.,
        throttle,
        steer,
    }
}

fn replay(hz: u32, seconds: u32, sea: Option<&Swell>, throttle: f32, steer: f32) -> Boat {
    let mut b = Boat::default();
    for frame in 1..=hz * seconds {
        b.step(
            &Hull::default(),
            sea,
            1. / hz as f32,
            drive(frame as f32 / hz as f32, throttle, steer),
        )
        .unwrap();
    }
    b
}

#[test]
fn attachments_and_mesh_rotation_match_actor() {
    let h = Hull::default();
    let mut b = Boat::default();
    assert_eq!(b.mesh_rotation(), v(0., 90., 0.));
    let expected = [
        v(-14.5, 3.9, 22.),
        v(-14.5, 3.9, 25.6),
        v(-18., 3.9, 22.),
        v(-18., 3.9, 25.6),
        v(-22.7, 4.4, 25.6),
        v(-22.7, 4.4, 22.),
    ];
    for (&local, world) in h.points.iter().zip(expected) {
        assert!((b.world_point(local) - world).len() < 1e-5);
    }
    assert!((b.world_point(h.propeller) - v(-21.7, 4., 23.8)).len() < 1e-5);
    b.heading = 1.3;
    b.pitch = 0.25;
    b.roll = 0.15;
    let [f, u, s] = b.orientation().axes();
    let [x, y, z] = Quat::euler(b.mesh_rotation()).axes();
    assert!(f.y > 0. && f.z > 0. && s.y < 0.);
    assert!((x + s).len() + (y - u).len() + (z - f).len() < 1e-5);
}

#[test]
fn wet_springs_support_weight_and_match_calm_cruise() {
    let b = replay(60, 12, None, 0., 0.);
    let h = Hull::default();
    let mean_depth = h
        .points
        .iter()
        .map(|&p| (4. - b.world_point(p).y).max(0.))
        .sum::<f32>()
        / h.points.len() as f32;
    assert!((mean_depth * h.buoyancy_strength / (h.mass * 9.8) - 1.).abs() < 0.001);
    assert!((b.position.y - 3.321).abs() < 0.005 && b.velocity.len() < 0.001);
    assert!(b.roll.abs() < 0.001 && b.pitch.abs() < 0.02);
    let b = replay(60, 10, None, 1., 0.);
    let terminal = h.engine_force / h.mass / (h.water_drag + h.linear_damping);
    assert!((b.velocity.x - terminal).abs() < 0.02 && b.velocity.z.abs() < 0.001);
    assert!(b.pitch > 0. && b.pitch < 0.1);
}

#[test]
fn steering_gates_and_reverse() {
    let stopped = replay(60, 5, None, 0., 1.);
    let forward = replay(60, 5, None, 1., 1.);
    let reverse = replay(60, 5, None, -1., 1.);
    assert!(stopped.heading.abs() < 0.001);
    assert!(forward.heading > 0.5 && forward.position.z > 25.);
    assert!(reverse.heading < -0.5 && reverse.position.z > 25.);
    for (input, speed) in [(1., 12.), (-1., -4.)] {
        let mut b = Boat {
            velocity: X * speed,
            ..Boat::default()
        };
        let mut coast = b;
        b.step(&Hull::default(), None, DT, drive(DT, input, 0.))
            .unwrap();
        coast
            .step(&Hull::default(), None, DT, drive(DT, 0., 0.))
            .unwrap();
        assert_eq!(b, coast);
    }
}

#[test]
fn choppy_water_lifts_the_hull_with_natural_lag() {
    let sea = Swell {
        amplitude: 2.5,
        ..Swell::default()
    };
    let mut b = Boat::default();
    let (mut sy, mut ss, mut yy) = (0., 0., 0.);
    let mut peak = ZERO;
    for frame in 1..=2400 {
        let t = frame as f32 / 60.;
        b.step(&Hull::default(), Some(&sea), 1. / 60., drive(t, 0., 0.))
            .unwrap();
        if frame > 180 {
            let height = sea.sample(b.position.x, b.position.z, t).height;
            let y = b.position.y - 3.321;
            sy += height * y;
            ss += height * height;
            yy += y * y;
            peak = peak.max(v(y, b.pitch, b.roll).abs());
        }
    }
    let correlation = sy / (ss * yy).sqrt();
    assert!((0.8..0.98).contains(&correlation));
    assert!((1.3..2.6).contains(&peak.x));
    assert!((0.12..0.4).contains(&peak.y) && (0.08..0.4).contains(&peak.z));
}

#[test]
fn frame_partitions_and_repeated_drives_agree() {
    let sea = Swell {
        amplitude: 1.75,
        ..Swell::default()
    };
    let reference = replay(120, 12, Some(&sea), 1., 0.7);
    for hz in [24, 30, 60, 90, 120, 144, 240] {
        let b = replay(hz, 12, Some(&sea), 1., 0.7);
        assert_eq!(b, replay(hz, 12, Some(&sea), 1., 0.7));
        assert!(
            (b.position - reference.position).len() < 0.002,
            "{hz}: {b:?} vs {reference:?}"
        );
        assert!((b.velocity - reference.velocity).len() < 0.002);
        assert!((b.heading - reference.heading).abs() < 0.0005);
    }
}

#[test]
fn invalid_hulls_and_inputs_are_atomic() {
    let mut b = Boat::default();
    let initial = b;
    for h in [
        Hull {
            points: &[],
            ..Hull::default()
        },
        Hull {
            inertia: ZERO,
            ..Hull::default()
        },
        Hull {
            mass: 0.,
            ..Hull::default()
        },
        Hull {
            buoyancy_damping: 1e10,
            ..Hull::default()
        },
        Hull {
            yaw_drag_strength: f32::NAN,
            ..Hull::default()
        },
    ] {
        assert!(b.step(&h, None, DT, drive(DT, 1., 0.)).is_err());
    }
    for dt in [1.01, -1., f32::INFINITY, f32::NAN] {
        assert!(b
            .step(&Hull::default(), None, dt, drive(DT, 0., 0.))
            .is_err());
    }
    assert_eq!(b, initial);
}
