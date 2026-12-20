use crate::{
    math::{v, X, Y, ZERO},
    partition::{cook, Asset, Budget, Catalog, Cell, CellLevel, Request, Stream, MAX_MOVERS},
    scene::{kind::BOX, Actor, Surface, FIXED, GHOST, NO_SHADOW},
};

fn deck(grid: i32) -> Cell {
    let center = X * (grid as f32 * 16.);
    let mut c = Cell::new(grid, 0);
    for mut a in [
        Actor {
            size: v(8., 1., 8.),
            ..Actor::new(BOX, center + Y * 0.5)
        },
        Actor {
            size: v(2., 0.5, 2.),
            body: GHOST,
            mat: Surface {
                glow: 4.,
                ..Surface::default()
            },
            ..Actor::new(BOX, center + Y * 4.)
        },
        Actor {
            body: GHOST,
            flags: NO_SHADOW,
            ..Actor::new(BOX, center + v(2.5, 1.5, 2.5))
        },
    ] {
        a.id = c.push(a).unwrap();
        c.proxy(a).unwrap();
    }
    c
}
fn policy() -> Budget {
    Budget {
        near: 4.,
        far: 50.,
        hysteresis: 2.,
        cells: 1,
        actors: 3,
        proxies: 3,
        ..Budget::default()
    }
}
fn delayed(bytes: &[u8]) -> Stream {
    let end = Catalog::prefix_len(bytes).unwrap();
    let mut s = Stream::with_budget(Asset::external(&bytes[..end]).unwrap(), policy()).unwrap();
    s.link_cell(0, 2, 1, 20.).unwrap();
    s
}
fn reply(s: &mut Stream, bytes: &[u8], r: Request) -> bool {
    s.finish_request(r, &bytes[r.offset as usize..(r.offset + r.length) as usize])
        .unwrap()
}
fn count(s: &Stream, cell: u32, local: u32) -> usize {
    s.actors()
        .iter()
        .zip(s.actor_cells())
        .chain(s.proxies().iter().zip(s.proxy_cells()))
        .filter(|(a, c)| **c == cell && a.id == local)
        .count()
}

#[test]
fn nested_levels_have_hysteresis_and_never_reserve_half_a_structure() {
    let bytes = cook(16., &[deck(0)]).unwrap();
    let mut s = delayed(&bytes);
    assert!(s.update(X * 17.));
    assert_eq!(s.cell_level(0), CellLevel::Proxy);
    assert_eq!(s.proxies().len(), 3);
    let revision = s.detail_revision();
    assert!(!s.update(X * 25.)); // 21 metres from the box, within the retention band.
    assert!(s.update(X * 27.));
    assert_eq!(s.cell_level(0), CellLevel::Horizon);
    assert_eq!(s.proxies().len(), 2);
    assert!(!s.update(X * 25.));
    assert!(s.update(X * 23.));
    assert_eq!(s.detail_revision(), revision);
    s.set_budget(Budget {
        proxies: 2,
        ..policy()
    })
    .unwrap();
    assert_eq!(s.cell_level(0), CellLevel::Horizon);
    assert_eq!(s.stats().proxies, 2);
    s.set_budget(Budget {
        proxies: 1,
        ..policy()
    })
    .unwrap();
    assert_eq!(s.cell_level(0), CellLevel::Culled);
    assert_eq!(s.stats().proxies, 0);
    s.set_budget(policy()).unwrap();
    s.update(X * 55.);
    assert_eq!(s.cell_level(0), CellLevel::Culled);
    assert_eq!(s.stats().total_requests, 0);
}

#[test]
fn delayed_fault_and_stale_reply_keep_exactly_one_support_until_commit() {
    let bytes = cook(16., &[deck(0)]).unwrap();
    let mut s = delayed(&bytes);
    assert!(s.update(ZERO));
    assert_eq!(s.cell_level(0), CellLevel::Fallback);
    assert_eq!(s.stats().supports, 1);
    assert_eq!(s.stats().promoted, 2);
    assert_eq!((s.stats().actors, s.stats().proxies), (0, 3));
    assert_eq!(s.actors()[0].body, FIXED);
    assert_eq!(s.actors()[1].body, GHOST);
    assert!(s.actors().iter().all(|a| a.flags & NO_SHADOW == 0));
    let before = s.actors().iter().map(Actor::encode).collect::<Vec<_>>();
    let broken = s.take_requests()[0];
    assert!(s.finish_request(broken, &[]).is_err());
    for _ in 0..30 {
        s.update(ZERO);
        assert_eq!(count(&s, 0, 1), 1);
        assert_eq!(s.stats().supports, 1);
    }
    let old = s.take_requests()[0];
    s.update(X * 60.);
    assert_eq!(count(&s, 0, 1), 0);
    s.update(ZERO);
    let current = s.take_requests()[0];
    assert!(!reply(&mut s, &bytes, old));
    assert!(reply(&mut s, &bytes, current));
    assert_eq!(s.cell_level(0), CellLevel::Fallback);
    assert!(s.update(ZERO));
    assert_eq!(s.cell_level(0), CellLevel::Detail);
    assert_eq!(s.stats().promoted, 0);
    assert_eq!((s.stats().actors, s.stats().proxies), (3, 0));
    for (i, stored) in before.iter().enumerate() {
        assert_eq!(*stored, s.actors()[i].encode());
        assert_eq!(count(&s, 0, i as u32 + 1), 1);
    }
}

#[test]
fn mover_identity_follows_signed_grid_visibility_and_edits_after_source_eviction() {
    let bytes = cook(16., &[deck(0), deck(12)]).unwrap();
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), policy()).unwrap();
    s.link_cell(0, 2, 1, 20.).unwrap();
    assert!(s.handoff(0, 2, [0.; 3]).is_err());
    s.update(ZERO);
    for x in [-0.001, 0., 15.999, 16., 16.001, 192., 16., 0.] {
        let world = [x, 4., 0.];
        s.handoff(0, 2, world).unwrap();
        s.update(X * x as f32);
        assert_eq!(s.actor_grid(0, 2), Some(((x / 16.).floor() as i32, 0)));
        assert_eq!(s.actor_position(0, 2), Some(world));
        assert_eq!(count(&s, 0, 2), 1);
        assert_eq!(s.stats().movers, 1);
        assert!(s.stats().actors <= s.budget().actors && s.stats().proxies <= s.budget().proxies);
        if x == 192. {
            assert!(!s.has_cell(0) && s.has_cell(1));
            assert_eq!(count(&s, 1, 2), 1);
            s.set_hidden(0, 2, true).unwrap();
            assert!(s.update(X * 192.));
            assert_eq!(count(&s, 0, 2), 0);
            assert_eq!(count(&s, 1, 2), 1);
            s.set_hidden(0, 2, false).unwrap();
            s.set_material(
                0,
                2,
                Surface {
                    glow: 9.,
                    ..Surface::default()
                },
            )
            .unwrap();
            assert!(s.update(X * 192.));
            assert_eq!(s.actors().last().unwrap().mat.glow, 9.);
            #[cfg(feature = "renderer")]
            assert_eq!(s.emitters().map(|a| a.mat.glow).collect::<Vec<_>>(), [9.]);
        }
    }
    assert!(s.return_actor(0, 2));
    assert!(!s.return_actor(0, 2));
    s.update(ZERO);
    assert_eq!(s.actor_grid(0, 2), None);
    assert_eq!(s.stats().movers, 0);
    assert_eq!(s.actors()[1].mat.glow, 9.);
    assert_eq!(count(&s, 0, 2), 1);
}

#[test]
fn relative_positions_preserve_motion_but_cannot_restore_bits_lost_in_the_pack() {
    let base = 786432.;
    let coordinate = base + 4.24;
    let mut c = deck(49152);
    c.actors[2].pos.x = coordinate as f32;
    c.proxies[2].pos.x = coordinate as f32;
    let bytes = cook(16., &[deck(0), c]).unwrap();
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), policy()).unwrap();
    s.update(ZERO);
    let home = s.actors()[0].encode();
    s.set_origin([base, 0., 0.]).unwrap();
    s.update(ZERO);
    assert_eq!(s.actors()[2].pos.x, 4.25); // 4.24 m was quantized before packing.
    s.handoff(1, 3, [coordinate, 1.5, 2.5]).unwrap();
    s.update(ZERO);
    assert_eq!(s.actors().last().unwrap().pos.x, 4.24);
    for i in -64..=64 {
        let x = i as f64 / 1024.;
        let pos = s.local_position([base + x, 2., 0.]);
        assert_eq!(pos.x, x as f32);
        s.handoff(1, 3, [coordinate + x, 1.5, 2.5]).unwrap();
        s.update(pos);
        assert_eq!(
            s.actors().last().unwrap().pos.x,
            (coordinate + x - base) as f32
        );
    }
    s.set_origin([0.; 3]).unwrap();
    s.update(ZERO);
    assert_eq!(s.actors()[0].encode(), home);
    assert_eq!(s.stats().movers, 0);
    assert_eq!(count(&s, 1, 3), 0);
    // Updating an off-camera mover does not invalidate local shading.
    s.handoff(1, 3, [base, 2., 0.]).unwrap();
    assert!(!s.update(ZERO));
}

#[test]
fn invalid_hierarchy_and_placement_inputs_do_not_mutate_a_live_view() {
    let mut c = deck(0);
    c.proxies[2].id = 0;
    let bytes = cook(16., &[c]).unwrap();
    let mut s = delayed(&bytes);
    s.update(ZERO);
    for args in [
        (0, 1, 2, 4.),
        (0, 3, 3, 4.),
        (1, 1, 1, 4.),
        (0, 1, 1, f32::NAN),
        (0, 4, 0, 4.),
    ] {
        assert!(s.link_cell(args.0, args.1, args.2, args.3).is_err());
    }
    for p in [
        [0., 0., f64::NAN],
        [1_000_001., 0., 0.],
        [0., f64::INFINITY, 0.],
    ] {
        assert!(s.set_origin(p).is_err());
        assert!(s.handoff(0, 1, p).is_err());
    }
    assert_eq!(s.origin(), [0.; 3]);
    assert!(!s.update(ZERO));
    assert_eq!(s.stats().supports, 1);
    s.link_cell(0, 0, 0, 0.).unwrap();
    assert!(s.update(ZERO));
    assert!(s.actors().is_empty());
    assert_eq!(s.proxies().len(), 3);
}

#[test]
fn independent_mover_pool_is_bounded_and_reusable() {
    let mut c = deck(0);
    while c.actors.len() <= MAX_MOVERS {
        c.push(Actor::new(BOX, Y)).unwrap();
    }
    let mut s = Stream::new(Asset::from_bytes(cook(16., &[c]).unwrap()).unwrap());
    s.update(ZERO);
    for local in 1..=MAX_MOVERS as u32 {
        s.handoff(0, local, [0.; 3]).unwrap();
    }
    let excess = MAX_MOVERS as u32 + 1;
    assert!(s.handoff(0, excess, [0.; 3]).is_err());
    assert!(s.return_actor(0, 1));
    s.handoff(0, excess, [0.; 3]).unwrap();
    s.update(ZERO);
    assert_eq!(s.stats().movers, MAX_MOVERS as u32);
    assert_eq!(s.stats().actors, 1);
    assert_eq!(count(&s, 0, 1), 1);
}

#[cfg(feature = "gameplay")]
#[test]
fn support_handoff_preserves_ground_and_moved_collision_with_no_duplicate_body() {
    use crate::{
        player::Input,
        runtime::Game,
        scene::{Camera, Scene},
        terrain::STAGE,
    };
    let bytes = cook(16., &[deck(0)]).unwrap();
    let mut s = delayed(&bytes);
    let mut scene = Scene::blank(STAGE, 0);
    scene.camera = Camera::new(Y * 2.61, Y * 2.61 - v(0., 0., 1.), 60.);
    let mut game = Game::new(&scene, &[], false);
    s.update(ZERO);
    game.sync_partition(&s);
    for _ in 0..80 {
        game.tick(&scene, 1. / 60., Input::default());
    }
    assert!(game.player.grounded);
    assert!((game.player.feet.y - 1.).abs() < 0.01);
    let body = game.player.support.unwrap();
    let r = s.take_requests()[0];
    reply(&mut s, &bytes, r);
    s.update(ZERO);
    game.sync_partition(&s);
    assert_eq!(game.player.support, Some(body));
    assert_eq!(game.physics.partition_bodies().len(), 1);
    s.handoff(0, 1, [16., 0.5, 0.]).unwrap();
    s.update(X * 16.);
    game.sync_partition(&s);
    let bodies = game.physics.partition_bodies();
    assert_eq!(bodies.len(), 1);
    assert_eq!(game.physics.bodies[bodies.start].p.x, 16.);
    assert!(game.player.support.is_none());
}

#[cfg(feature = "radiance")]
#[test]
fn linked_lit_deck_produces_the_same_radiance_atlas_before_and_after_the_read() {
    use crate::{gpu::Frame, math::ONE, radiance::Field, scene::Scene, terrain::VOID};
    let bytes = cook(16., &[deck(0)]).unwrap();
    let mut s = delayed(&bytes);
    s.set_hidden(0, 3, true).unwrap();
    s.update(ZERO);
    let atlas = |s: &Stream| {
        let mut field = Field::new(&Scene::blank(VOID, 0));
        let mut f = Frame {
            eye: (Y * 2.).with(0.),
            sun: Y.with(4.),
            sunlight: ONE.with(1.),
            ..Frame::default()
        };
        field.set_partition(s.actors());
        field.update(&[], &[], &[], &mut f);
        assert!(field.stats.occupied > 0);
        assert_eq!(s.emitters().count(), 1);
        field.upload().unwrap().2.to_vec()
    };
    let before = atlas(&s);
    let r = s.take_requests()[0];
    reply(&mut s, &bytes, r);
    s.update(ZERO);
    let after = atlas(&s);
    assert!(before == after);
    s.set_hidden(0, 2, true).unwrap();
    s.update(ZERO);
    assert_eq!(s.emitters().count(), 0);
}
