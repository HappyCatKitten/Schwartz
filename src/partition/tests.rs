//! Format invariants, bounded streaming, cancellation and save compatibility.
use super::{codec::*, *};
use crate::{
    math::{v, ONE, X, Y, ZERO},
    scene::{kind, Actor, Surface, DYNAMIC, GHOST, HIDDEN, NO_SHADOW, SPIN},
};

fn block(x: f32, z: f32) -> Actor {
    let mut a = Actor::new(kind::BOX, v(x, 1., z));
    a.size = ONE * 2.;
    a
}
fn cell(x: i32, z: i32, count: usize) -> Cell {
    let mut c = Cell::new(x, z);
    let mut a = block(x as f32 * 32., z as f32 * 32.);
    for _ in 0..count {
        c.push(a).unwrap();
        a.pos.y += 2.;
    }
    let mut p = block(x as f32 * 32., z as f32 * 32.);
    p.id = 1;
    p.size.y = count as f32 * 2.;
    p.pos.y = count as f32;
    c.proxy(p).unwrap();
    c
}
fn pack(n: i32) -> Vec<u8> {
    cook(32., &(0..n).map(|x| cell(x, 0, 2)).collect::<Vec<_>>()).unwrap()
}
fn external(bytes: &[u8], b: Budget) -> Stream {
    let n = Catalog::prefix_len(bytes).unwrap();
    Stream::with_budget(Asset::external(&bytes[..n]).unwrap(), b).unwrap()
}
fn reply(s: &mut Stream, bytes: &[u8], r: Request) -> Result<bool, String> {
    s.finish_request(r, &bytes[r.offset as usize..(r.offset + r.length) as usize])
}
fn sign(data: &mut [u8]) {
    let n = u32_at(data, 8) as usize;
    let crc = excluding(&data[..n], CHECKSUM);
    put(data, CHECKSUM, crc);
}

#[test]
fn signed_order_and_random_access() {
    assert_eq!(checksum(b"123456789"), 0xcbf43926);
    let mut cells = vec![
        cell(-2, 1, 1),
        cell(7, 3, 7),
        cell(3, -2, 3),
        cell(-4, 1, 5),
    ];
    let a = cook(32., &cells).unwrap();
    cells.reverse();
    assert_eq!(a, cook(32., &cells).unwrap());
    assert_eq!(a.len(), HEADER_BYTES + 4 * CELL_BYTES + 20 * ACTOR_BYTES);
    let n = Catalog::prefix_len(&a[..HEADER_BYTES]).unwrap();
    assert_eq!(n, HEADER_BYTES + 4 * (CELL_BYTES + ACTOR_BYTES));
    let cat = Catalog::parse(&a[..n]).unwrap();
    assert_eq!((cat.actors, cat.proxies, cat.cell_size), (16, 4, 32.));
    assert_eq!(cat.find(3, -2), Some(0));
    assert_eq!(cat.find(-4, 1), Some(1));
    assert_eq!(cat.find(-2, 1), Some(2));
    assert_eq!(cat.find(7, 3), Some(3));
    assert_eq!(cat.find(7, -2), None);
    assert!(cat.decode(u32::MAX, &[]).is_err());
    let last = cat.cells()[3];
    assert_eq!(last.range().end, a.len());
    let decoded = cat.decode(3, &a[last.range()]).unwrap();
    assert_eq!(decoded.len(), 7);
    for (i, detail) in decoded.iter().enumerate() {
        assert_eq!(detail.id, i as u32 + 1);
        assert_eq!(detail.pos, v(224., 1. + 2. * i as f32, 96.))
    }
    assert!(Asset::from_bytes(a[..n].to_vec()).is_err());
    assert!(Asset::external(&a).is_err());
    assert_eq!(cat.proxies(3).count(), 1);
    let proxy = cat.proxies(3).next().unwrap();
    assert_eq!(proxy.body, GHOST);
    assert_eq!(proxy.flags & NO_SHADOW, NO_SHADOW);
}

#[test]
fn static_properties_and_materials_round_trip() {
    let mut c = cell(-2, 1, 1);
    let a = &mut c.actors[0];
    a.rot = v(19., -82., 48.);
    a.size = v(1.75, 9.52, 0.008);
    a.mat = Surface {
        color: v(1.2, 0.4, 0.09),
        rough: 0.91,
        metal: 0.44,
        glow: 1.75,
        texture: -5,
    };
    a.group = 0xdead_beef;
    a.shape = 2;
    a.friction = 1.5;
    a.bounce = 0.28;
    a.flags = HIDDEN | NO_SHADOW;
    a.range = 20.;
    let expected = *a;
    let bytes = cook(32., &[c]).unwrap();
    let mut asset = Asset::from_bytes(bytes).unwrap();
    let got = asset.read(0).unwrap()[0];
    assert_eq!(got.encode(), expected.encode());
    assert_eq!(got.group, expected.group);
    assert!(asset.read(1).is_err());
}
#[test]
fn cooker_rejects_transient_or_invalid_records() {
    assert!(cook(32., &[]).is_err());
    assert!(cook(32., &[cell(1, 2, 1), cell(1, 2, 1)]).is_err());
    assert!(cook(f32::NAN, &[cell(1, 2, 1)]).is_err());
    let mut c = Cell::new(0, 0);
    let a = block(0., 0.);
    for bad in [
        Actor {
            pos: v(f32::NAN, 0., 0.),
            ..a
        },
        Actor { size: ZERO, ..a },
        Actor { body: DYNAMIC, ..a },
        Actor { link: 1, ..a },
        Actor {
            kind: kind::POINT,
            ..a
        },
        Actor { action: SPIN, ..a },
        Actor {
            kind: u32::MAX,
            ..a
        },
        Actor { id: 4, ..a },
        Actor { flags: 0x100, ..a },
        Actor {
            mat: Surface {
                texture: 7,
                ..a.mat
            },
            ..a
        },
    ] {
        assert!(c.push(bad).is_err());
    }
    assert!(c.actors.is_empty());
    c.push(a).unwrap();
    assert!(cook(32., &[c.clone()]).is_err());
    c.proxy(Actor { id: 3, ..a }).unwrap();
    assert!(cook(32., &[c.clone()]).is_err());
    c.proxies[0].id = 0;
    c.actors[0].kind = kind::CUSTOM;
    assert!(cook(32., &[c]).is_err());
}
#[test]
fn malformed_and_truncated_ranges_are_not_decoded() {
    let bytes = pack(2);
    let prefix = Catalog::prefix_len(&bytes).unwrap();
    for n in 0..bytes.len() {
        if n != prefix {
            assert!(Catalog::parse(&bytes[..n]).is_err());
        }
    }
    for i in 0..prefix {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert!(Catalog::parse(&bad).is_err(), "corrupt directory byte {i}");
    }
    let cat = Catalog::parse(&bytes).unwrap();
    for (id, c) in cat.cells().iter().enumerate() {
        let mut data = bytes[c.range()].to_vec();
        assert!(cat.decode(id as u32, &data[1..]).is_err());
        for i in 0..data.len() {
            data[i] ^= 2;
            assert!(cat.decode(id as u32, &data).is_err());
            data[i] ^= 2;
        }
    }
}
#[test]
fn structural_validation_survives_recomputed_checksums() {
    let bytes = pack(2);
    let n = Catalog::prefix_len(&bytes).unwrap();
    let proxy = HEADER_BYTES + 2 * CELL_BYTES;
    for (at, value) in [
        (HEADER_BYTES + CELL_BYTES, 0), // duplicate address
        (HEADER_BYTES + 8, f32::NAN.to_bits()),
        (HEADER_BYTES + 20, 0.1f32.to_bits()),
        (HEADER_BYTES + 32, u32::MAX),
        (HEADER_BYTES + 36, 0),
        (HEADER_BYTES + 40, u32::MAX),
        (HEADER_BYTES + 44, 2),
        (HEADER_BYTES + 48, u32::MAX),
        (HEADER_BYTES + 56, 1),
        (proxy, 77),
        (proxy + 4, 0),
        (proxy + 8, f32::INFINITY.to_bits()),
        (proxy + 56, 0),
    ] {
        let mut bad = bytes.clone();
        put(&mut bad, at, value);
        sign(&mut bad);
        assert!(
            Catalog::parse(&bad).is_err(),
            "invalid descriptor field {at}"
        );
    }
    for (at, value) in [
        (0, 2),
        (8, 700f32.to_bits()),
        (20, f32::NAN.to_bits()),
        (32, 0),
        (48, 4f32.to_bits()),
        (56, 0),
    ] {
        let mut bad = bytes.clone();
        put(&mut bad, n + at, value);
        let crc = checksum(&bad[n..n + 2 * ACTOR_BYTES]);
        put(&mut bad, HEADER_BYTES + 52, crc);
        sign(&mut bad);
        let mut asset = Asset::from_bytes(bad).unwrap();
        assert!(asset.read(0).is_err(), "invalid cell field {at}");
        assert!(asset.read(1).is_ok());
    }
}

#[test]
fn sparse_index_matches_horizontal_brute_force() {
    let mut cells = Vec::new();
    for x in -18..=17 {
        for z in -8..=12 {
            if (x * z + 1) % 3 == 0 {
                continue;
            }
            let mut c = cell(x * 3, z, 1);
            c.actors[0].size.x = 4. + (x * x % 10) as f32;
            c.actors[0].rot.y = x as f32 * 7.;
            cells.push(c);
        }
    }
    let bytes = cook(32., &cells).unwrap();
    let cat = Catalog::parse(&bytes).unwrap();
    for n in 0..160 {
        let eye = v(
            (n * 657 % 2500 - 1250) as f32,
            500.,
            (n * 313 % 920 - 440) as f32,
        );
        let radius = (n * 31 % 201) as f32;
        let mut actual = vec![];
        cat.visit(eye, radius, |id, _| actual.push(id));
        actual.sort_unstable();
        let expected = cat
            .cells()
            .iter()
            .enumerate()
            .filter_map(|(id, c)| {
                let delta = eye.min(c.max).max(c.min) - eye;
                (delta.horiz().len2() <= radius * radius).then_some(id as u32)
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}
fn narrow() -> Budget {
    Budget {
        near: 8.,
        far: 160.,
        hysteresis: 4.,
        cells: 2,
        actors: 4,
        requests: 1,
        pending: 1,
        ..Default::default()
    }
}

#[test]
fn local_budget_and_hysteresis_churn_only_at_boundaries() {
    let bytes = pack(6);
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), narrow()).unwrap();
    let prefix = s.catalog().directory_bytes as u64;
    assert_eq!(s.stats().total_read, prefix);
    assert!(s.update(ZERO));
    assert_eq!(s.active_cells(), [0]);
    assert_eq!(s.actor_cells(), [0, 0]);
    assert_eq!(s.proxy_cells(), [1, 2, 3, 4, 5]);
    assert_eq!(s.stats().total_read, prefix + 2 * ACTOR_BYTES as u64);
    assert_eq!(s.stats().bytes, 2 * size_of::<Actor>() as u32);
    let rev = s.revision();
    assert!(!s.update(Y * 9999.));
    assert!(!s.update(X * 11.));
    assert_eq!(s.revision(), rev);
    assert_eq!(s.stats().loaded, 0);
    assert_eq!(s.stats().requested, 0);
    assert_eq!(s.stats().bytes_read, 0);
    assert!(s.update(X * 14.));
    assert!(s.actors().is_empty());
    assert_eq!(s.stats().evicted, 1);
    assert_eq!(s.proxy_cells(), [0, 1, 2, 3, 4, 5]);
    assert!(!s.update(X * 11.));
    assert!(s.update(X * 8.));
    assert!(s.update(X * 500.));
    assert!(s.actors().is_empty() && s.proxies().is_empty());
    assert_eq!(s.stats().resident, 0);
    assert_eq!(s.stats().bytes, 0);
    assert_eq!(s.stats().total_evictions, 2);
}
#[test]
fn actor_byte_proxy_and_transfer_caps_are_independent() {
    let bytes = pack(10);
    let mut b = Budget {
        near: 350.,
        far: 400.,
        hysteresis: 0.,
        requests: 8,
        proxies: 3,
        actors: 6,
        transfer_bytes: 2 * ACTOR_BYTES as u32,
        ..Default::default()
    };
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), b).unwrap();
    for loaded in 1..=3 {
        assert!(s.update(ZERO));
        assert_eq!(s.stats().limited, 7);
        assert_eq!(s.stats().resident, loaded);
        assert_eq!(s.stats().actors, 2 * loaded);
        assert_eq!(s.stats().fallbacks, 3);
        assert_eq!(s.stats().proxies, 3);
        assert_eq!(s.stats().bytes_read, b.transfer_bytes);
    }
    assert_eq!(s.active_cells(), [0, 1, 2]);
    assert_eq!(s.proxy_cells(), [3, 4, 5]);
    assert!(!s.update(ZERO));
    let before = s.stats();
    assert!(s.set_budget(Budget { far: 0., ..b }).is_err());
    assert_eq!(s.stats(), before);
    assert_eq!(s.budget(), b);
    b.bytes = 2 * size_of::<Actor>() as u32;
    s.set_budget(b).unwrap();
    assert_eq!(s.stats().resident, 1);
    assert_eq!(s.stats().bytes, b.bytes);
    assert!(s.update(ZERO));
    assert_eq!(s.stats().evicted, 2);
    b.bytes -= 1;
    s.set_budget(b).unwrap();
    assert!(s.update(ZERO));
    assert_eq!(s.stats().resident, 0);
    assert_eq!(s.stats().wanted, 0);
    assert_eq!(s.stats().limited, 10);
    assert_eq!(s.proxy_cells(), [0, 1, 2]);
    b.bytes = 1 << 20;
    b.transfer_bytes -= 1;
    s.set_budget(b).unwrap();
    assert!(!s.update(ZERO));
    assert_eq!(s.stats().requested, 0);
    b.transfer_bytes = 1 << 20;
    b.cells = 2;
    s.set_budget(b).unwrap();
    s.update(ZERO);
    assert_eq!(s.active_cells(), [0, 1]);
}
#[test]
fn async_cancel_reenter_and_stale_or_duplicate_reply() {
    let bytes = pack(4);
    let mut s = external(&bytes, narrow());
    assert!(s.update(ZERO));
    assert_eq!(s.stats().pending, 1);
    assert_eq!(s.stats().fallbacks, 1);
    assert_eq!(s.proxy_cells(), [0, 1, 2, 3]);
    let first = s.take_requests()[0];
    assert!(s.take_requests().is_empty());
    assert!(s.pending(first));
    assert!(!s
        .finish_request(Request { offset: 0, ..first }, &[])
        .unwrap());
    assert!(s.pending(first));
    assert!(!s.update(X * 32.));
    assert_eq!(s.stats().canceled, 1);
    let second = s.take_requests()[0];
    assert_eq!(second.cell, 1);
    assert!(!reply(&mut s, &bytes, first).unwrap());
    assert!(!s.fail_request(first));
    assert!(s.cancel_request(second));
    assert!(!s.cancel_request(second));
    s.update(ZERO);
    let fresh = s.take_requests()[0];
    assert_ne!(fresh.ticket, first.ticket);
    assert_eq!(fresh.cell, first.cell);
    assert!(!reply(&mut s, &bytes, first).unwrap());
    assert!(reply(&mut s, &bytes, fresh).unwrap());
    assert!(!reply(&mut s, &bytes, fresh).unwrap());
    assert!(s.actors().is_empty());
    assert_eq!(s.stats().pending, 0);
    assert!(s.update(ZERO));
    assert_eq!(s.stats().loaded, 1);
    assert_eq!(s.stats().faults, 0);
    assert_eq!(s.stats().resident, 1);
    assert_eq!(s.active_cells(), [0]);
    assert_eq!(s.proxy_cells(), [1, 2, 3]);
    let mut other = external(&bytes, narrow());
    other.update(ZERO);
    let req = other.take_requests()[0];
    assert_ne!(req.generation, first.generation);
    assert!(!reply(&mut other, &bytes, first).unwrap());
    assert!(other.pending(req))
}
#[test]
fn failed_cell_keeps_proxy_then_retries_with_a_fresh_ticket() {
    let bytes = pack(2);
    let mut s = external(&bytes, narrow());
    s.update(ZERO);
    let a = s.take_requests()[0];
    assert!(s
        .finish_request(a, &bytes[a.offset as usize..a.offset as usize + 4])
        .is_err());
    assert_eq!(s.stats().total_faults, 1);
    assert!(!s.update(ZERO));
    assert_eq!(s.stats().faults, 1);
    assert_eq!(s.stats().bytes_read, 4);
    assert_eq!(s.stats().fallbacks, 1);
    for _ in 0..28 {
        assert!(!s.update(ZERO));
        assert_eq!(s.stats().pending, 0);
    }
    assert!(!s.update(ZERO));
    let b = s.take_requests()[0];
    assert_eq!(a.cell, b.cell);
    assert_ne!(a.ticket, b.ticket);
    assert!(s.fail_request(b));
    for _ in 0..30 {
        s.update(ZERO);
    }
    let c = s.take_requests()[0];
    assert!(reply(&mut s, &bytes, c).unwrap());
    assert!(s.update(ZERO));
    assert_eq!(s.actors().len(), 2);
    assert_eq!(s.stats().total_requests, 3);
    assert_eq!(s.stats().total_faults, 2);
}
#[test]
fn reverse_order_completions_are_reserved_and_published_once() {
    let bytes = pack(16);
    let bytes_per_cell = 2 * size_of::<Actor>() as u32;
    let budget = Budget {
        near: 512.,
        far: 512.,
        cells: 10,
        actors: 20,
        requests: 10,
        pending: 4,
        bytes: bytes_per_cell * 5,
        transfer_bytes: (8 * ACTOR_BYTES) as u32,
        ..Default::default()
    };
    let mut s = external(&bytes, budget);
    s.update(ZERO);
    let batch = s.take_requests();
    assert_eq!(batch.len(), 4);
    assert_eq!(s.stats().wanted, 5);
    assert!(!s.update(ZERO));
    assert!(s.take_requests().is_empty());
    let rev = s.detail_revision();
    for r in batch.into_iter().rev() {
        assert!(reply(&mut s, &bytes, r).unwrap())
    }
    assert!(s.update(ZERO));
    assert_eq!(s.active_cells(), [0, 1, 2, 3]);
    assert_eq!(s.detail_revision(), rev + 1);
    assert_eq!(s.stats().loaded, 4);
    let last = s.take_requests()[0];
    assert!(reply(&mut s, &bytes, last).unwrap());
    assert!(s.update(ZERO));
    assert_eq!(s.stats().bytes, budget.bytes);
    assert_eq!(s.stats().pending, 0);
    assert_eq!(s.active_cells(), [0, 1, 2, 3, 4]);
    assert!(s.update(X * 480.));
    let batch = s.take_requests();
    assert_eq!(batch.len(), 4);
    s.set_budget(Budget {
        cells: 2,
        pending: 1,
        ..budget
    })
    .unwrap();
    assert_eq!(s.stats().pending, 1);
    assert!(s.pending(batch[0]));
    assert!(!s.pending(batch[1]));
    assert!(!reply(&mut s, &bytes, batch[1]).unwrap());
    assert!(reply(&mut s, &bytes, batch[0]).unwrap());
    s.update(X * 480.);
    assert_eq!(s.stats().canceled, 3);
    assert_eq!(s.active_cells(), [15]);
}
#[test]
fn priority_uses_overhangs_and_never_partially_installs_a_cell() {
    let mut c = cell(-100, 0, 1);
    c.actors[0].pos.x = 20.;
    c.actors[0].size.x = 42.;
    c.proxies[0] = c.actors[0];
    let regular = cell(1, 0, 3);
    let bytes = cook(32., &[c, regular]).unwrap();
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), narrow()).unwrap();
    s.update(ZERO);
    assert_eq!(s.active_cells(), [0]);
    let prior = s.stats();
    assert!(!s.update(v(f32::NAN, 0., 0.)));
    assert_eq!(s.stats(), prior);
    s.update(X * 32.);
    assert_eq!(s.stats().resident, 2);
    assert_eq!(s.stats().actors, 4);
    assert_eq!(s.stats().proxies, 0);
}
#[test]
fn local_corruption_does_not_remove_other_cells() {
    let mut bytes = pack(3);
    let n = Catalog::prefix_len(&bytes).unwrap();
    bytes[n + ACTOR_BYTES] ^= 5;
    let mut s = Stream::new(Asset::from_bytes(bytes).unwrap());
    s.update(ZERO);
    assert_eq!(s.stats().faults, 1);
    assert_eq!(s.active_cells(), [1, 2]);
    assert_eq!(s.proxy_cells(), [0]);
    assert_eq!(s.stats().actors, 4);
    assert_eq!(s.stats().fallbacks, 1);
}
#[test]
fn edits_survive_eviction_and_linked_proxies_and_restore_before_mounting() {
    let bytes = pack(4);
    let mut s = external(&bytes, narrow());
    let mut material = Surface::texture(-2);
    material.color = v(0.9, 0.3, 1.3);
    assert!(s.set_hidden(0, 1, true).unwrap());
    assert!(!s.set_hidden(0, 1, true).unwrap());
    assert!(s.set_material(0, 1, material).unwrap());
    assert!(s.set_hidden(0, 2, true).unwrap());
    assert!(s.set_material(2, 1, material).unwrap());
    assert_eq!(s.overrides().count(), 3);
    let saved = s.save_state();
    assert_eq!(saved.len(), 24 + 3 * 40);
    s.update(ZERO);
    assert_eq!(s.proxy_cells(), [1, 2, 3]);
    assert_eq!(s.proxies()[1].mat, material);
    let first = s.take_requests()[0];
    assert!(reply(&mut s, &bytes, first).unwrap());
    s.update(ZERO);
    assert!(s.actors().is_empty());
    assert_eq!(s.active_cells(), [0]);
    assert!(s.set_hidden(0, 1, false).unwrap());
    assert!(s.update(ZERO));
    assert_eq!(s.actors().len(), 1);
    assert_eq!(s.actors()[0].mat, material);
    s.update(X * 32.);
    assert_eq!(s.proxy_cells()[0], 0);
    assert_eq!(s.proxies()[0].mat, material);
    s.update(ZERO);
    let again = s.take_requests()[0];
    assert_eq!(again.cell, 0);
    assert!(reply(&mut s, &bytes, again).unwrap());
    assert!(s.update(ZERO));
    assert_eq!(s.actors().len(), 1);
    assert_eq!(s.actors()[0].mat, material);
    let mut fresh = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), narrow()).unwrap();
    fresh.restore_state(&saved).unwrap();
    assert_eq!(fresh.save_state(), saved);
    fresh.update(ZERO);
    assert!(fresh.actors().is_empty());
    assert!(fresh.clear_override(0, 2).unwrap());
    assert!(fresh.update(ZERO));
    assert_eq!(fresh.actors()[0].id, 2);
    fresh.clear_state();
    assert!(fresh.update(ZERO));
    assert_eq!(fresh.actors().len(), 2);
    assert_eq!(fresh.stats().overrides, 0);
    assert_eq!(fresh.save_state().len(), 24);
}
#[test]
fn malformed_saves_are_transactional_and_pack_specific() {
    let bytes = pack(3);
    let mut s = external(&bytes, narrow());
    s.set_hidden(0, 1, true).unwrap();
    s.set_material(0, 2, Surface::default()).unwrap();
    let saved = s.save_state();
    for n in 0..saved.len() {
        assert!(s.restore_state(&saved[..n]).is_err());
    }
    for i in 0..saved.len() {
        let mut bad = saved.clone();
        bad[i] ^= 7;
        assert!(s.restore_state(&bad).is_err());
    }
    for (offset, value) in [
        (12, u32::MAX),
        (24, 17),
        (28, 0),
        (32, 7),
        (36, 1),
        (68, 1),
        (76, f32::NAN.to_bits()),
        (100, 50),
    ] {
        let mut bad = saved.clone();
        put(&mut bad, offset, value);
        let tag = excluding(&bad, 20);
        put(&mut bad, 20, tag);
        assert!(s.restore_state(&bad).is_err(), "record {offset}");
        assert_eq!(s.save_state(), saved);
    }
    assert!(s
        .set_material(
            0,
            1,
            Surface {
                metal: 3.,
                ..Surface::default()
            }
        )
        .is_err());
    assert!(s.set_hidden(0, 0, false).is_err());
    assert!(s.set_hidden(u32::MAX, 1, false).is_err());
    assert!(s.set_hidden(1, 3, false).is_err());
    assert_eq!(s.save_state(), saved);
    let mut cell0 = cell(0, 0, 2);
    cell0.actors[0].mat.rough = 0.76;
    let other = cook(32., &[cell0, cell(1, 0, 2), cell(2, 0, 2)]).unwrap();
    let mut s2 = external(&other, narrow());
    assert_ne!(s.catalog().fingerprint(), s2.catalog().fingerprint());
    assert!(s2.restore_state(&saved).is_err());
    assert_eq!(s2.stats().overrides, 0);
}
#[test]
fn independent_proxy_and_authored_hidden_detail_have_distinct_visibility() {
    let mut c = cell(0, 0, 1);
    c.actors[0].flags |= HIDDEN;
    c.proxies[0].id = 0;
    let bytes = cook(32., &[c]).unwrap();
    let mut s = Stream::with_budget(Asset::from_bytes(bytes).unwrap(), narrow()).unwrap();
    s.update(ZERO);
    assert_eq!(s.actors().len(), 0);
    s.set_hidden(0, 1, false).unwrap();
    assert!(s.update(ZERO));
    assert_eq!(s.actors().len(), 1);
    s.set_hidden(0, 1, true).unwrap();
    s.update(X * 20.);
    assert_eq!(s.proxies()[0].id, 0);
    assert!(s.proxies()[0].is_visible());
}
#[test]
fn primitive_manifest_covers_near_and_far_but_cannot_be_bypassed() {
    let mut c = cell(0, 0, 1);
    c.actors[0].kind = kind::FIR;
    let mut bytes = cook(32., &[c]).unwrap();
    let cat = Catalog::parse(&bytes).unwrap();
    assert_eq!(cat.primitive_mask(), (1 << kind::BOX) | (1 << kind::FIR));
    put(&mut bytes, 52, 1 << kind::BOX);
    sign(&mut bytes);
    assert!(Asset::from_bytes(bytes.clone()).unwrap().read(0).is_err());
    put(&mut bytes, 52, 1 << kind::FIR);
    sign(&mut bytes);
    assert!(Catalog::parse(&bytes).is_err());
    put(&mut bytes, 52, u32::MAX);
    sign(&mut bytes);
    assert!(Catalog::parse(&bytes).is_err());
}
#[cfg(all(feature = "renderer", feature = "flora", feature = "scans"))]
#[test]
fn cooked_bounds_cover_every_builtin_detail_level() {
    use crate::{flora, mesh, prefabs, scene::kind::*};
    let scans = mesh::formations();
    for kind in 0..=BARREL {
        if matches!(kind, SPAWN | POINT) {
            continue;
        }
        let mut a = block(0., 0.);
        a.kind = kind;
        a.size = v(3., 1., 0.2);
        for lod in 0..3 {
            let generated;
            let mesh = match kind {
                BOULDER | SLAB | CLIFF => &scans[((kind - BOULDER) * 3 + lod) as usize],
                _ => {
                    generated = match kind {
                        FIR => flora::fir(lod),
                        GRASS | FLOWERS => flora::tufts(lod, kind == FLOWERS),
                        _ => prefabs::prop(kind, lod),
                    };
                    &generated
                }
            };
            for rotation in [ZERO, v(11., 18., 49.)] {
                a.rot = rotation;
                let q = crate::math::Quat::euler(rotation);
                let bounds = bounds::Bounds::actor(&a, &[]).unwrap();
                for vertex in &mesh.verts {
                    let p = a.pos + q.rotate(vertex.p * a.size);
                    assert!(
                        bounds.contains(bounds::Bounds { min: p, max: p }),
                        "kind {kind} lod {lod}"
                    );
                }
            }
        }
    }
}
#[cfg(feature = "levels")]
#[test]
fn custom_geometry_is_shared_and_checked_against_the_level() {
    use crate::{
        level::Level,
        mesh::{Mesh, BASE},
        terrain::VOID,
    };
    let mut level = Level::new(VOID, 1);
    let mut mesh = Mesh::default();
    mesh.cuboid(X * 2., v(2., 3., 1.), BASE);
    let slot = level.register(mesh).unwrap();
    let mut c = cell(0, 0, 1);
    c.actors[0].kind = slot;
    c.actors[0].size = ONE;
    let bytes = cook_with_level(32., &[c], &level).unwrap();
    let mut asset = Asset::from_bytes(bytes.clone()).unwrap();
    assert_eq!(asset.read(0).unwrap()[0].kind, slot);
    let cat = asset.catalog();
    assert_eq!(cat.custom_slots(), [0]);
    assert_eq!(cat.mesh_tag(0), Some(mesh_tag(&level.meshes[0])));
    assert_eq!(cat.mesh_tag(1), None);
    assert_eq!(cat.cells()[0].max.x, 3.);
    let mut decoded = Level::decode(&level.encode().unwrap()).unwrap();
    cat.validate_level(&decoded).unwrap();
    decoded.meshes[0].verts[0].p.x += 0.1;
    assert!(cat.validate_level(&decoded).is_err());
    assert!(cat.validate_level(&Level::new(VOID, 0)).is_err());
    let mut bad = bytes.clone();
    put(&mut bad, HEADER_BYTES, 256);
    sign(&mut bad);
    assert!(Catalog::parse(&bad).is_err());
    put(&mut bad, HEADER_BYTES, 7);
    sign(&mut bad);
    assert!(Asset::from_bytes(bad).unwrap().read(0).is_err());
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn local_file_mount_reads_only_the_requested_ranges() {
    use std::{
        fs::{remove_file, OpenOptions},
        io::Write,
    };
    let bytes = pack(64);
    let path = std::env::temp_dir().join(format!(
        "schwartz-partition-{}-{}.scpart",
        std::process::id(),
        checksum(&bytes)
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(&bytes).unwrap();
    file.flush().unwrap();
    let mut s = Stream::with_budget(Asset::open(&path).unwrap(), narrow()).unwrap();
    let prefix = s.catalog().directory_bytes as u64;
    assert_eq!(s.stats().total_read, prefix);
    s.update(X * (63. * 32.));
    assert_eq!(s.active_cells(), [63]);
    assert_eq!(s.stats().total_read, prefix + 2 * ACTOR_BYTES as u64);
    file.set_len(prefix).unwrap();
    assert!(Asset::open(&path).is_err());
    s.update(ZERO);
    assert_eq!(s.stats().resident, 0);
    assert_eq!(s.stats().faults, 1);
    assert_eq!(s.stats().fallbacks, 1);
    drop(s);
    drop(file);
    remove_file(path).unwrap();
}
#[test]
fn many_teleports_keep_memory_and_request_ownership_bounded() {
    let b = Budget {
        near: 49.,
        far: 192.,
        cells: 9,
        actors: 24,
        bytes: 18 * size_of::<Actor>() as u32,
        proxies: 55,
        requests: 3,
        pending: 5,
        transfer_bytes: 6 * ACTOR_BYTES as u32,
        ..Default::default()
    };
    let mut cells = Vec::new();
    for z in -20..20 {
        for x in -20..20 {
            cells.push(cell(x, z, 2))
        }
    }
    let bytes = cook(32., &cells).unwrap();
    let mut s = external(&bytes, b);
    let mut incoming = vec![];
    let mut canceled = 0;
    for frame in 0..300 {
        let eye = v(
            (frame / 3 * 223 % 1150 - 575) as f32,
            0.,
            (frame / 3 * 157 % 1150 - 575) as f32,
        );
        s.update(eye);
        let stats = s.stats();
        assert!(stats.resident + stats.pending <= b.cells);
        assert!(stats.bytes <= b.bytes && stats.actors <= b.actors && stats.proxies <= b.proxies);
        assert!(stats.requested <= b.requests && stats.pending <= b.pending);
        assert_eq!(s.actor_cells().len(), s.actors().len());
        assert_eq!(s.proxy_cells().len(), s.proxies().len());
        assert!(s
            .proxy_cells()
            .iter()
            .all(|id| !s.active_cells().contains(id)));
        let outgoing = s.take_requests();
        assert!(outgoing.iter().map(|r| r.length).sum::<u32>() <= b.transfer_bytes);
        incoming.extend(outgoing);
        // Hold the final batch of each visit across the next teleport.
        if frame % 3 != 2 {
            for r in incoming.drain(..) {
                let expected = s.pending(r);
                assert_eq!(reply(&mut s, &bytes, r).unwrap(), expected);
                if !expected {
                    canceled += 1
                }
            }
        }
        assert!(s.stats().bytes <= b.bytes);
    }
    assert!(s.stats().total_evictions > 100);
    assert_eq!(s.stats().total_faults, 0);
    assert!(canceled > 0);
}
