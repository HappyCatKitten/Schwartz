use super::*;
use crate::{
    math::{v, X, Y, Z},
    scene::HIDDEN,
};
use std::mem::{offset_of, size_of};

fn object(id: u32, x: f32) -> Actor {
    let mut a = Actor::new(BOX, X * x);
    a.id = id;
    a.size = v(4., 2., 0.2);
    a.mat.color = v(1., 0.5, 0.);
    a.mat.glow = 2.;
    a.mat.metal = 0.25;
    a
}

#[test]
fn uniform_layout_and_oriented_bounds() {
    assert_eq!(size_of::<Block>(), 544);
    assert_eq!(offset_of!(Block, objects), 32);
    assert_eq!(size_of::<Obstacle>(), 64);
    let mut block = Block::default();
    let a = object(1, 3.);
    let q = Quat::euler(v(23., 71., 40.));
    block.add(&a, a.pos, q, 0.5);
    let b = &block.objects[0];
    assert_eq!(b.center, [3., 0., 0., 1.]);
    assert_eq!(b.half, [2., 1., 0.1, 1.]);
    assert!((b.base[0] - 1.).abs() < 1e-6);
    assert!((b.base[1] - 0.214).abs() < 0.002);
    assert_eq!(&b.base[2..], &[0., 0.75]);
    let (mut lo, mut hi) = (a.pos, a.pos);
    for i in 0..8 {
        let s = |k| if i & k == 0 { -0.5 } else { 0.5 };
        let corner = a.pos + q.rotate(a.size * v(s(1), s(2), s(4)));
        lo = lo.min(corner);
        hi = hi.max(corner);
    }
    assert!((V3::from(&block.lo) - lo).len() < 1e-5);
    assert!((V3::from(&block.hi) - hi).len() < 1e-5);
}

#[test]
fn physics_visibility_and_streaming_follow_stable_ids() {
    let mut records = Occluders::default();
    records.ids[..2].copy_from_slice(&[21, 22]);
    let mut actors = [object(22, 2.), object(21, 1.)];
    actors[0].flags |= NO_SHADOW;
    records.sample(&actors, &[], &[], 0.);
    let authored = records.current.clone();
    assert_eq!(authored.lo[3], 2.);
    assert_eq!(authored.hi[3], 1.);
    assert_eq!(authored.objects[0].center[0], 1.);
    actors.swap(0, 1);
    records.sample(&actors, &[], &[], 0.);
    assert_eq!(records.current, authored);
    let q = Quat::euler(Y * 90.);
    records.sample(&actors, &[(Z * 3., q)], &[false, true], 0.);
    assert_eq!(records.current.lo[3], 1.);
    assert_eq!(records.current.objects[0].center[2], 3.);
    assert_eq!(records.current.objects[0].rotation, q.xyz.with(q.w));
    actors[0].flags = HIDDEN;
    records.sample(&actors[..1], &[], &[], 0.);
    assert_eq!(records.current, Block::default());
    actors[0].flags = GLASS;
    actors[1].mat.texture = 1;
    records.sample(&actors, &[], &[], 0.);
    assert_eq!(records.current, Block::default());
}

#[test]
fn old_and_new_casters_dirty_only_reachable_lights() {
    let mut lights = Lighting {
        count: 3,
        ..Lighting::default()
    };
    lights.lamps[0].pos_radius = [-8., 0., 0., 2.];
    lights.lamps[1].pos_radius = [9., 0., 0., 1.];
    lights.lamps[2].pos_radius = [0., 80., 0., 3.];
    let mut a = object(1, -8.);
    let mut old = Block::default();
    old.add(&a, a.pos, Quat::IDENTITY, 1.);
    let mut now = Block::default();
    now.add(&a, X * 9., Quat::IDENTITY, 1.);
    let mut change = None;
    now.footprints(&old, &lights, 0.1, &mut change);
    assert_eq!(change, Some((v(-10., -2., -2.), v(10., 2., 2.))));
    lights.count = 0;
    lights.sun.direction = Y.with(3.);
    let mut change = None;
    now.footprints(&old, &lights, 0.1, &mut change);
    let (lo, hi) = change.unwrap();
    assert!(lo.y < -13. && hi.y > 1. && lo.x < -10. && hi.x > 11.);
    let mut tint = Block::default();
    a.mat.color = ZERO;
    tint.add(&a, X * 9., Quat::IDENTITY, 1.);
    let mut change = None;
    tint.footprints(&now, &lights, 0.1, &mut change);
    assert_eq!(change, None);
}

#[test]
#[cfg(not(feature = "desktop"))]
fn selection_is_transactional_and_clearing_drops_history() {
    use crate::scene::{kind::SPHERE, Scene};
    let mut engine = Engine::new(Scene::new(0));
    let mut actors: Vec<_> = (1..=9).map(|id| object(id, 0.)).collect();
    actors[8].kind = SPHERE;
    engine.scene.actors = actors;
    assert!(engine.set_surface_occluders(&[1]).is_err());
    engine.renderer.cache.stats.cards = 10;
    engine
        .set_surface_occluders(&[1, 2, 3, 4, 5, 6, 7, 8])
        .unwrap();
    for invalid in [&[0][..], &[1, 1], &[9], &[88], &[1, 2, 3, 4, 5, 6, 7, 8, 9]] {
        assert!(engine.set_surface_occluders(invalid).is_err());
    }
    let lights = Lighting::default();
    let records = &mut engine.renderer.cache.occluders;
    records.sample(&engine.scene.actors, &[], &[], 0.);
    assert_eq!(records.current.lo[3], 8.);
    assert!(records.synchronize(&lights, 0.1, None, false).1);
    assert!(!records.synchronize(&lights, 0.1, None, false).1);
    engine.set_surface_occluders(&[]).unwrap();
    let records = &mut engine.renderer.cache.occluders;
    records.sample(&engine.scene.actors, &[], &[], 0.);
    assert!(records.synchronize(&lights, 0.1, None, false).1);
    assert_eq!(records.current, Block::default());
}
