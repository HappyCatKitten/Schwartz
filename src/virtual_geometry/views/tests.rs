use super::super::tests::{external, model, reply};
use super::*;
use crate::{
    math::{X, Y, Z, ZERO},
    scene::Surface,
};

fn cache(data: &[u8], count: u32) -> Cache {
    let mut c = Cache::default();
    c.height = 720;
    for slot in 0..count {
        c.install(slot, external(data)).unwrap();
    }
    c.set_budget(Budget {
        error_px: 0.,
        uploads: 4,
        ..Budget::default()
    })
    .unwrap();
    c
}

fn frame(
    c: &mut Cache,
    main: Option<u32>,
    views: &[(Pass, u32)],
    mirror: bool,
    probes: bool,
) -> Vec<Request> {
    let data = Instance::new(M4::IDENTITY, Surface::default(), 1);
    let clip = M4::basis(X * 0.5, Y * 0.5, Z * 0.5, ZERO);
    c.begin();
    if let Some(slot) = main {
        assert!(c.place(slot, data, clip, Z * 4.));
    }
    let mut list = List::new();
    let mut rows = Vec::new();
    c.collect(&mut list, &mut rows, |_, _| false);
    if main.is_some() {
        assert!(list.triangles > 0);
    }
    let camera = c.stats();
    for &(pass, slot) in views {
        c.view_pass(pass, 2);
        let mut draws = List::new();
        let detailed = c.draw_cached(slot, data, clip, &mut draws, &mut rows, false);
        if detailed {
            assert!(draws.triangles > 0);
            assert!(draws
                .calls
                .iter()
                .all(|d| d.geometry >= BASE && d.indices != 0));
        } else {
            assert!(draws.calls.is_empty());
        }
    }
    c.finish_views(mirror, probes);
    let s = c.stats();
    assert_eq!(camera.drawn_pages, s.drawn_pages);
    assert_eq!(camera.drawn_triangles, s.drawn_triangles);
    assert!(s.resident <= c.budget.pages && s.gpu_bytes <= c.budget.bytes);
    let reads = c.take_requests();
    assert!(reads.len() <= c.budget.uploads as usize);
    assert!(
        reads.len() <= 1 || reads.iter().map(|r| r.length).sum::<u32>() <= c.budget.transfer_bytes
    );
    reads
}

fn fill(c: &mut Cache, data: &[u8], main: Option<u32>, views: &[(Pass, u32)]) {
    let mut seen = BTreeSet::new();
    for _ in 0..128 {
        let reads = frame(c, main, views, true, true);
        if reads.is_empty() {
            assert_eq!(c.stats().requested, 0);
            return;
        }
        for r in reads.into_iter().rev() {
            assert!(
                seen.insert((r.slot, r.page)),
                "Repeated read during a stable cut"
            );
            assert!(reply(c, r, data).unwrap());
        }
    }
    panic!("failed to settle");
}

#[test]
fn shared_secondary_frontier_loads_once_and_reuses_all_camera_pages() {
    let data = model();
    let mut c = cache(&data, 1);
    let views = [
        (Pass::SunNear, 0),
        (Pass::SunFar, 0),
        (Pass::MovingShadow, 0),
        (Pass::Reflection, 0),
        #[cfg(feature = "probes")]
        (Pass::Probe, 0),
    ];
    fill(&mut c, &data, None, &views);
    let n = c.models[&0].catalog.nodes.len() as u32;
    assert_eq!(c.stats().resident, n);
    let s = c.view_stats();
    assert_eq!(
        (s.resident, s.shared, s.shadow, s.reflection),
        (n - 1, n - 1, n - 1, n - 1)
    );
    assert_eq!(s.camera, 0);
    assert!(s.reflection_draws > 1 && s.shadow_draws > s.reflection_draws);
    #[cfg(feature = "probes")]
    assert_eq!(s.capture, n - 1);
    let before = c.stats().total_read;
    fill(&mut c, &data, Some(0), &views);
    assert_eq!(c.stats().total_read, before);
    assert_eq!(c.view_stats().camera, n - 1);
    assert_eq!(
        c.stats().drawn_triangles,
        c.models[&0].catalog.source_triangles
    );
}

#[test]
fn cold_camera_displaces_a_full_mirror_cache_with_page_and_byte_limits() {
    let data = model();
    let mut c = cache(&data, 2);
    let nodes = &c.models[&0].catalog.nodes;
    let n = nodes.len() as u32;
    let bytes = c.root_bytes + nodes[1..].iter().map(size_of_page).sum::<u32>();
    c.set_budget(Budget {
        pages: n + 1,
        bytes,
        uploads: 2,
        ..c.budget()
    })
    .unwrap();
    let views = [(Pass::Reflection, 0), (Pass::SunNear, 0)];
    fill(&mut c, &data, None, &views);
    assert_eq!(c.stats().gpu_bytes, bytes);
    fill(&mut c, &data, Some(1), &views);
    assert_eq!(c.stats().resident, n + 1);
    assert_eq!(c.stats().gpu_bytes, bytes);
    assert_eq!(
        c.stats().drawn_triangles,
        c.models[&1].catalog.source_triangles
    );
    assert_eq!(c.view_stats().camera, n - 1);
    assert_eq!(c.view_stats().resident, 0);
    assert!(c.view_stats().limited > 0);
    assert!(c.slots.iter().flatten().all(|p| p.key.0 == 1));
    let evictions = c.stats().total_evictions;
    fill(&mut c, &data, Some(1), &views);
    assert_eq!(c.stats().total_evictions, evictions);
}

#[test]
fn old_mirror_replies_cannot_steal_a_new_camera_reservation() {
    let data = model();
    let mut c = cache(&data, 2);
    c.set_budget(Budget {
        pages: 4,
        ..c.budget()
    })
    .unwrap();
    let mirror = [(Pass::Reflection, 0)];
    let held = frame(&mut c, None, &mirror, true, false);
    assert_eq!(held.len(), 2);
    let camera = frame(&mut c, Some(1), &mirror, true, false);
    assert_eq!(camera.len(), 2);
    assert!(camera.iter().all(|r| r.slot == 1));
    for r in held {
        assert!(!reply(&mut c, r, &data).unwrap());
    }
    for r in camera {
        assert!(reply(&mut c, r, &data).unwrap());
    }
    assert_eq!(c.stats().pending, 0);
    assert_eq!(c.stats().resident, 4);
    assert_eq!(c.stats().faults, 0);
}

#[test]
fn never_admit_a_partial_pair_or_refetch_while_a_sibling_is_delayed() {
    let data = model();
    let mut c = cache(&data, 1);
    let mirror = [(Pass::Reflection, 0)];
    c.set_budget(Budget {
        pages: 2,
        ..c.budget()
    })
    .unwrap();
    assert!(frame(&mut c, None, &mirror, true, false).is_empty());
    assert_eq!(c.view_stats().limited, 1);
    c.set_budget(Budget {
        pages: 3,
        uploads: 1,
        transfer_bytes: 1024,
        ..c.budget()
    })
    .unwrap();
    let first = frame(&mut c, None, &mirror, true, false);
    let second = frame(&mut c, None, &mirror, true, false);
    assert_eq!((first.len(), second.len()), (1, 1));
    assert_ne!(first[0].page, second[0].page);
    assert!(reply(&mut c, second[0], &data).unwrap());
    assert!(frame(&mut c, None, &mirror, true, false).is_empty());
    assert_eq!(c.view_stats().reflection_draws, 0);
    assert!(reply(&mut c, first[0], &data).unwrap());
    assert!(frame(&mut c, None, &mirror, true, false).is_empty());
    assert_eq!(c.view_stats().reflection_draws, 2);
}

#[test]
fn cached_image_retains_frontier_only_until_disabled_or_replaced() {
    let data = model();
    let mut c = cache(&data, 1);
    c.set_views(false);
    let mirror = [(Pass::Reflection, 0)];
    assert!(frame(&mut c, None, &mirror, true, false).is_empty());
    c.set_views(true);
    let reads = frame(&mut c, None, &mirror, true, false);
    assert_eq!(reads.len(), 2);
    assert!(frame(&mut c, None, &[], true, false).is_empty());
    assert_eq!(c.view_stats().requested, 2);
    assert!(frame(&mut c, None, &[], false, false).is_empty());
    assert_eq!(c.view_stats().requested, 0);
    for r in reads {
        assert!(!reply(&mut c, r, &data).unwrap());
    }
    let stale = frame(&mut c, None, &mirror, true, false);
    c.install(0, external(&data)).unwrap();
    assert!(frame(&mut c, None, &[], true, false).is_empty());
    for r in stale {
        assert!(!reply(&mut c, r, &data).unwrap());
    }
}

#[test]
fn slow_secondary_requests_leave_slots_for_primary_demand() {
    let data = model();
    let mut c = cache(&data, 12);
    c.set_budget(Budget {
        uploads: 32,
        ..c.budget()
    })
    .unwrap();
    let views = (0..11).map(|id| (Pass::SunNear, id)).collect::<Vec<_>>();
    let stalled = frame(&mut c, None, &views, false, false);
    assert_eq!(stalled.len(), MAX_IN_FLIGHT / 4);
    let camera = frame(&mut c, Some(11), &views, false, false);
    assert_eq!(camera.len(), 2);
    assert!(camera.iter().all(|r| r.slot == 11));
    assert_eq!(c.view_stats().issued, 0);
}

#[test]
fn disabling_shared_views_rejects_late_pages_and_preserves_gpu_wait_counts() {
    let data = model();
    let mut c = cache(&data, 1);
    let stale = frame(&mut c, None, &[(Pass::Reflection, 0)], true, false);
    c.set_views(false);
    for r in stale {
        assert!(!reply(&mut c, r, &data).unwrap());
    }
    assert_eq!(c.stats().resident, 1);
    c.set_views(true);
    c.begin();
    c.stats.requested = 3;
    c.finish_views(true, true);
    assert_eq!(c.stats().requested, 3);
}

#[cfg(feature = "probes")]
#[test]
fn a_partial_probe_update_keeps_the_other_faces_resident() {
    let data = model();
    let mut c = cache(&data, 2);
    c.view_face(2);
    fill(&mut c, &data, None, &[(Pass::Probe, 0)]);
    let count = c.stats().resident - 2;
    c.view_face(4);
    fill(&mut c, &data, None, &[(Pass::Probe, 1)]);
    assert_eq!(c.view_stats().capture, 2 * count);
    assert_eq!(c.view_stats().resident, 2 * count);
    assert!(frame(&mut c, None, &[], false, false).is_empty());
    assert_eq!(c.view_stats().capture, 0);
}

#[test]
fn actor_outside_primary_frustum_is_refined_in_actual_mirror_and_shadow_lists() {
    use crate::{
        math::v,
        scene::{Actor, Camera, NO_SHADOW},
        visibility::Visibility,
    };
    let data = model();
    let mut scene = Visibility::new();
    scene.mount(0, Asset::from_bytes(data).unwrap()).unwrap();
    scene.virtual_geometry.height = 540;
    scene
        .virtual_geometry
        .set_budget(Budget {
            error_px: 0.,
            ..Budget::default()
        })
        .unwrap();
    let mut a = Actor::new(CUSTOM, v(0., 6., -6.));
    a.id = 1;
    let eye = v(0., 2.1, 10.);
    let clip = Camera {
        pos: eye,
        pitch: -0.50,
        yaw: 0.,
        fov: 40.,
    }
    .matrices(16. / 9., [0., 0.])
    .0;
    let reflected = clip * M4::basis(X, -Y, Z, ZERO);
    let sun = M4::ortho(38., 160.);
    let source = scene.virtual_geometry.models[&0].catalog.source_triangles;
    for _ in 0..24 {
        scene.begin(&[a], &[], &[]);
        let main = scene.collect(clip, Pass::Primary, eye, 2);
        let mirror = scene.collect(reflected, Pass::Reflection, eye, 2);
        let shadow = scene.collect(sun, Pass::SunNear, eye, 2);
        assert!(main.calls.is_empty());
        assert!(mirror.triangles > 0 && shadow.triangles > 0);
        scene.virtual_geometry.finish_views(true, false);
        if scene.virtual_geometry.stats().requested == 0 {
            assert_eq!(mirror.triangles, source);
            assert_eq!(shadow.triangles, source);
            a.flags = NO_SHADOW;
            scene.begin(&[a], &[], &[]);
            assert!(scene.collect(sun, Pass::SunNear, eye, 2).calls.is_empty());
            return;
        }
    }
    panic!("Mirror never reached the full cut");
}
