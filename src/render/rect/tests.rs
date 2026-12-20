use super::*;
use crate::scene::{RECT_LIGHT, SPOT_LIGHT};

fn panel(id: u32) -> Actor {
    let mut a = Actor::new(POINT, v(2., 4., 5.));
    a.id = id;
    a.flags = RECT_LIGHT;
    a.mat.glow = 18.;
    a.size = v(0.32, 0.01, 1.);
    a.range = 9.;
    a
}

#[test]
fn dimensions_roll_and_direction_survive_projection() {
    for rotation in [ZERO, v(25., -122., 64.), v(-90., 0., 0.)] {
        let mut a = panel(1);
        a.rot = rotation;
        let a = Actor::decode(&a.encode()).unwrap();
        let mut frame = Frame::default();
        local_lights(&mut frame, &[a], &[], &[], 0., std::iter::empty());
        let lamp = &frame.lights[0];
        let q = Quat::euler(rotation);
        let right = q.rotate(X);
        let up = q.rotate(Y);
        let forward = q.rotate(-Z);
        assert!(lamp.cone[3] < 0.);
        assert!((V3::from(&lamp.rect_u) - right * 0.16).len() < 1e-6);
        assert!((V3::from(&lamp.rect_v) - up * 0.005).len() < 1e-6);
        let clip = projection(lamp);
        let p = a.pos + forward * 2. + right * 4. - up * 2.;
        let ndc = clip.project(p);
        assert!((ndc.x - 0.5).abs() < 1e-5 && (ndc.y + 0.25).abs() < 1e-5);
        assert!((clip.project(a.pos + forward * NEAR).z + 1.).abs() < 1e-4);
        assert!((clip.project(a.pos + forward * a.range).z - 1.).abs() < 1e-5);
        assert!(!Frustum::new(clip).visible(a.pos - forward, 0.001));
    }
}

#[test]
fn invalid_panel_flags_are_not_silently_combined() {
    let mut a = panel(1);
    a.flags |= SPOT_LIGHT;
    assert!(Actor::decode(&a.encode()).is_none());
    a.flags = RECT_LIGHT;
    a.kind = crate::scene::kind::BOX;
    assert!(Actor::decode(&a.encode()).is_none());
}

#[test]
#[cfg(not(feature = "desktop"))]
fn atlas_reuses_stationary_geometry_and_evicts_only_one_light() {
    let mut cache = Atlas::default();
    let mut vis = Visibility::new();
    let mut actors: Vec<_> = (1..=17)
        .map(|id| {
            let mut a = panel(id);
            a.mat.glow = id as f32;
            a
        })
        .collect();
    let mut frame = Frame::default();
    let mut run = |sources: &[Actor], eye: V3| {
        frame.eye = eye.with(0.);
        local_lights(&mut frame, sources, &[], &[], 0., std::iter::empty());
        cache.configure(&mut frame);
        cache.prepare(&mut vis, &mut frame, 1, false);
        cache.stats
    };
    let cold = run(&actors, ZERO);
    assert_eq!((cold.lights, cold.resident, cold.refreshed), (17, 16, 16));
    actors.reverse();
    assert_eq!(run(&actors, X).refreshed, 0);
    actors.last_mut().unwrap().mat.glow = 25.;
    assert_eq!(run(&actors, X).refreshed, 1);
    actors[2].rot.z = 90.;
    assert_eq!(run(&actors, X).refreshed, 1);
    actors[2].flags |= NO_SHADOW;
    assert_eq!(run(&actors, X).refreshed, 1);
    assert_eq!(run(&[], X).resident, 0);
}
