use super::*;
use crate::math::{v, X};
use std::collections::BTreeSet;

fn fixture(q: usize) -> (Camera, Frame, ShadowPages) {
    let c = Camera::new(v(-1.9, 3.8, 11.), v(-1.9, 3.8, 0.), 55.);
    let f = Frame {
        options: [q as f32, 0., 0., 0.],
        sun: v(1., 0.42, 0.24).norm().with(4.),
        size: [960., 540., 1. / 960., 1. / 540.],
        eye: c.pos.with(0.),
        ..Default::default()
    };
    let mut pages = ShadowPages::default();
    pages.set_stable_sun(true);
    (c, f, pages)
}

#[test]
fn atlas_and_shader_transforms_agree_at_both_pitches() {
    for (q, &side) in SIDE.iter().enumerate() {
        let (c, f, _) = fixture(q);
        let key = Key {
            sun: V3::from(&f.sun).norm(),
            layer: 0.,
            side,
        };
        let grid = Grid::new(&c, key).split(&c);
        for id in 0..END {
            let job = grid.job(id, 11);
            let mut slots = [None; SLOTS];
            slots[11] = Some(Page {
                cell: grid.world_cell(id),
                outer: id >= FAR,
                fade: 15,
                wind: false,
                last_used: 1,
                rendered_at: 0.,
            });
            let t = grid.table(&slots);
            let [dx, dy, ratio, _] = t.entries[63].map(f32::from_bits);
            assert_eq!(t.entries[63][3], 1);
            assert_eq!(t.entries[id / 4][id % 4] & 255, 12);
            let [_, x, y, side] = job.param;
            assert_eq!(side * 8., atlas_size(q as u32) as f32);
            assert_eq!(x >= 16., id >= FAR);
            for p in [c.pos, ZERO, v(-8., 3., 5.)] {
                let a = t.clip.transform(p);
                let pitch = 2. * t.params[0];
                let (u, w) = if x >= 16. {
                    ((a.x + dx) / ratio - (x - 16.), (a.y + dy) / ratio - y)
                } else {
                    (a.x - x, a.y - y)
                };
                let expected = v((u - 0.5) * pitch, (w - 0.5) * pitch, a.z);
                assert!((job.clip.transform(p) - expected).len() < 0.00002);
            }
        }
    }
}

#[test]
fn cuts_and_changes_never_alias_active_slots() {
    let (mut c, mut f, mut cache) = fixture(2);
    for elapsed in 0..230 {
        let x = elapsed as f32 * 0.07;
        c.pos.x = (x * 0.44).sin() * 17.;
        c.pos.z = if elapsed % 45 < 20 { 8. } else { 60. };
        f.eye = c.pos.with(x);
        c.yaw = x * 0.36;
        let jobs = cache.plan(&c, &mut f, false);
        assert!(jobs.len() <= 3 && cache.stats.requested <= 44);
        let state = cache.stability_stats();
        assert_eq!(state.near + state.far, cache.stats.requested);
        let mut slots = BTreeSet::new();
        let mut cells = BTreeSet::new();
        for entry in f.shadow_pages.entries.iter().flatten().take(END) {
            if *entry == 0 {
                continue;
            }
            let n = entry & 255;
            assert!((1..=64).contains(&n) && slots.insert(n));
        }
        for page in cache.slots.iter().flatten() {
            assert!(cells.insert((page.cell, page.outer)));
        }
        assert_eq!(cells.len() as u32, cache.stats.resident);
        assert!(cells.len() <= 64);
    }
    cache.set_stable_sun(false);
    cache.plan(&c, &mut f, false);
    assert_eq!(cache.stats.hits, 0);
    assert_ne!(f.shadow_pages.entries[63][3], 1);
}

#[test]
fn narrow_lens_corrects_coincident_near_votes() {
    let (mut c, mut f, mut cache) = fixture(2);
    c.fov = 16.;
    c.pos.z = 60.;
    f.eye = c.pos.with(0.);
    let jobs = cache.plan(&c, &mut f, false);
    assert!(jobs.iter().all(|job| job.param[1] >= 16.));
    let s = cache.stability_stats();
    assert!(s.far > s.near && s.near > 0);
}

#[test]
fn cumulative_solar_change_cannot_hold_stale_shadows_forever() {
    let (c, mut f, mut cache) = fixture(2);
    let initial = V3::from(&f.sun);
    for _ in 0..24 {
        cache.plan(&c, &mut f, false);
    }
    let mut resets = 0;
    for i in 1..=100 {
        f.sun = (initial + Y * (i as f32 * 0.00001)).norm().with(2.);
        let jobs = cache.plan(&c, &mut f, false);
        let s = cache.stability_stats();
        if s.held_sun {
            let angular_limit = TILE_M * 0.5 / (SIDE[2] - 2 * BORDER) as f32 / 45.;
            assert!(s.sun_error_radians > 0. && s.sun_error_radians <= angular_limit);
        } else {
            resets += 1;
            assert_eq!(cache.stats.hits, 0);
            assert_eq!(jobs.len(), 3);
        }
    }
    assert!(resets > 1 && resets < 40);
    f.sun = X.with(3.);
    cache.plan(&c, &mut f, false);
    assert!(!cache.stability_stats().held_sun);
    assert_eq!(cache.stats.hits, 0);
}

#[cfg(feature = "shadow_feedback")]
#[test]
fn reproject_far_receivers_without_writing_the_header() {
    let (mut camera, mut frame, mut cache) = fixture(1);
    camera.pos = v(-5.95, 4., 60.);
    frame.sun = Y.with(3.);
    cache.set_feedback(true);
    cache.plan(&camera, &mut frame, false);
    let mut bins = [0; FEEDBACK_WORDS];
    bins[END * 2] = 1;
    assert!(!cache.receive_feedback(1, &bins));
    bins[END * 2] = 0;
    let id = FAR + 5 * FAR_WIDTH + 6;
    bins[id * 2] = 55000;
    assert!(cache.receive_feedback(1, &bins));
    camera.pos.x = -6.05;
    let jobs = cache.plan(&camera, &mut frame, false);
    assert!(cache.feedback_stats().active);
    assert!(jobs.iter().any(|j| j.param[1] == 21. && j.param[2] == 5.));
    camera.pos.z = 0.;
    cache.plan(&camera, &mut frame, false);
    assert!(!cache.feedback_stats().active);
    assert!(!cache.receive_feedback(2, &bins));
}

#[cfg(not(feature = "desktop"))]
#[test]
fn changed_rotated_caster_expires_both_positions_and_guard_band() {
    use crate::{
        scene::{kind::BOX, Actor, DYNAMIC},
        visibility::Visibility,
    };
    let (c, mut f, mut cache) = fixture(2);
    let mut vis = Visibility::new();
    let mut a = Actor::new(BOX, v(1., 3., 1.5));
    a.rot.y = 65.;
    a.size = v(0.2, 0.3, 1.4);
    vis.begin(&[a], &[], &[]);
    assert!(vis.casters_changed());
    let mut cache_fixture = || {
        cache.key = Some(Key {
            sun: Y,
            layer: 0.,
            side: SIDE[2],
        });
        for (i, &(cell, outer)) in [
            ([-1, 0], false),
            ([1, 0], false),
            ([0, 0], false),
            ([-1, 0], true),
            ([8, 3], true),
        ]
        .iter()
        .enumerate()
        {
            cache.slots[i] = Some(Page {
                cell,
                outer,
                last_used: 1,
                rendered_at: 0.,
                wind: false,
                fade: 15,
            });
        }
    };
    cache_fixture();
    a.pos.x = -3.63;
    vis.begin(&[a], &[], &[]);
    assert!(vis.casters_changed());
    assert!(!vis.update_sun_pages(&mut cache));
    assert!(cache.slots[..4].iter().all(Option::is_none));
    assert!(cache.slots[4].is_some());
    f.sun = Y.with(3.);
    cache.plan(&c, &mut f, false);
    assert_eq!(cache.stability_stats().invalidated, 4);
    a.body = DYNAMIC;
    vis.begin(&[a], &[], &[]);
    assert!(vis.casters_changed());
    a.pos.x += 1.;
    vis.begin(&[a], &[], &[]);
    assert!(!vis.casters_changed());
}
