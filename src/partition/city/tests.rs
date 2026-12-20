use super::*;
use crate::{
    math::{v, ONE, ZERO},
    mesh::Finish,
    terrain::STAGE,
};

fn words(dst: &mut Vec<u8>, values: &[u32]) {
    dst.extend(values.iter().flat_map(|x| x.to_le_bytes()));
}
fn floats(dst: &mut Vec<u8>, values: &[f32]) {
    dst.extend(values.iter().flat_map(|x| x.to_le_bytes()));
}
fn model(style: f32) -> Vec<u8> {
    let mut level = Level::new(STAGE, 0);
    let mut mesh = Mesh::empty(24, 36);
    mesh.cuboid(ZERO, ONE, Finish(ONE, style));
    level.register(mesh).unwrap();
    level.encode().unwrap()
}

struct Fixture {
    directory: Vec<u8>,
    pages: Vec<Vec<u8>>,
    offset: u64,
}
impl Fixture {
    fn new() -> Self {
        let base = model(0.);
        let mut d = b"SCDIR\0\0\x01".to_vec();
        words(&mut d, &[4, 2, 2, 2, 3, base.len() as u32]);
        d.extend(base);
        let mut pages = vec![
            vec![100; texture_bytes(4)],
            vec![200; texture_bytes(4)],
            model(32.),
            model(32.),
        ];
        for i in [0., 100., 200.] {
            let mut rows = vec![];
            floats(
                &mut rows,
                &[
                    0., 0., 0., 1e6, i, 2., 0., 0., 0., 0., 1., 1., 1., 1., 0.9, 1.,
                ],
            );
            pages.push(rows);
        }
        let mut offset = 32u64;
        for bytes in &pages {
            d.extend(offset.to_le_bytes());
            words(&mut d, &[10, bytes.len() as u32, checksum(bytes)]);
            offset += 10;
        }
        for i in 0..2 {
            floats(
                &mut d,
                &[1., 0.6, 0.5, i as f32, 1., 0.7, 0., 0., 0., 0., 1., 1.],
            );
        }
        words(&mut d, &[1, 0, 1, 1]);
        for (x, id) in [(0., 0), (100., 0), (200., 1)] {
            floats(&mut d, &[x - 5., 0., -5., x + 5., 10., 5.]);
            words(&mut d, &[1, id, 1]);
            floats(&mut d, &[x, 5., 0., 10., 10., 10., 1., 0.]);
        }
        Self {
            directory: d,
            pages,
            offset,
        }
    }
    fn range(&self) -> Range {
        Range {
            offset: self.offset,
            length: 100,
            decoded: self.directory.len() as u32,
            checksum: checksum(&self.directory),
        }
    }
    fn stream(&self, b: Budget) -> Stream {
        Stream::open(self.range(), &self.directory, b).unwrap().0
    }
    fn finish(&self, stream: &mut Stream, r: Request) -> bool {
        stream
            .finish(r.key, r.ticket, &self.pages[r.key], |upload| {
                match upload {
                    Upload::Mesh(slot, m) => {
                        assert!((1..=255).contains(&slot));
                        assert!(m.verts.iter().all(|v| v.style >= 33. && v.style < 1056.));
                    }
                    Upload::Layer(slot, bytes) => {
                        assert!(slot < 2);
                        assert_eq!(bytes.len(), texture_bytes(4));
                    }
                }
                true
            })
            .unwrap()
    }
}
#[test]
fn shared_mesh_once_and_atomic_visibility() {
    let f = Fixture::new();
    let mut s = f.stream(Budget {
        near: 60.,
        meshes: 1,
        layers: 1,
        ..Budget::default()
    });
    s.update(v(50., 1., 0.), ZERO);
    let r = s.requests(20);
    assert_eq!(r.len(), 4);
    assert_eq!(s.stats().selected, 2);
    assert_eq!(s.stats().meshes, 1);
    assert_eq!(s.stats().layers, 1);
    assert_eq!(s.take_instances().unwrap().len(), 3 * 16);
    assert_eq!(s.stats().proxies, 3);
    assert_eq!(s.take_table().unwrap()[4 + 12 + 3], 0.);
    for item in r.iter().rev().filter(|x| x.kind != Kind::Layer) {
        assert!(f.finish(&mut s, *item));
        assert!(s.take_instances().is_none());
    }
    let layer = *r.iter().find(|x| x.kind == Kind::Layer).unwrap();
    assert!(f.finish(&mut s, layer));
    assert!(!f.finish(&mut s, layer));
    let rows = s.take_instances().unwrap();
    assert_eq!((rows[0], rows[16], rows[32]), (1., 1., 0.));
    assert_eq!(s.stats().detailed, 2);
    assert_eq!(s.stats().pending, 0);
    assert_eq!(s.stats().staging_bytes, 0);
    s.update(v(50., 1., 0.), ZERO);
    assert!(s.requests(8).is_empty());
    assert!(s.take_instances().is_none());
    assert!(s.take_table().is_none());
}

#[test]
fn teleport_reuses_slots_but_rejects_all_expired_tickets() {
    let f = Fixture::new();
    let mut s = f.stream(Budget {
        cells: 1,
        meshes: 1,
        layers: 1,
        near: 50.,
        ..Budget::default()
    });
    s.update(ZERO, ZERO);
    let stale = s.requests(8);
    let mesh = *stale.iter().find(|x| x.kind == Kind::Mesh).unwrap();
    assert!(f.finish(&mut s, mesh));
    s.update(v(200., 0., 0.), ZERO);
    assert_eq!(s.stats().canceled, 2);
    assert_eq!(s.stats().evicted, 1);
    assert_eq!(s.take_releases(), [1]);
    assert_eq!(s.stats().staging_bytes, 0);
    let current = s.requests(8);
    for r in stale {
        assert!(!f.finish(&mut s, r));
    }
    assert_eq!(s.stats().pending, 3);
    for r in current {
        assert!(f.finish(&mut s, r));
    }
    let rows = s.take_instances().unwrap();
    assert_eq!(rows[32], 1.);
    assert_eq!(rows[36], 200.);
    s.update(v(200., 500., 0.), ZERO);
    assert_eq!(s.stats().selected, 0);
    assert_eq!(s.take_releases(), [1]);
    assert_eq!(s.take_instances().unwrap().len(), 48);
    assert_eq!(s.stats().proxies, 3);
}

#[test]
fn malformed_and_failed_uploads_keep_skyline_then_retry() {
    let f = Fixture::new();
    let mut s = f.stream(Budget {
        cells: 1,
        ..Budget::default()
    });
    s.update(ZERO, ZERO);
    for r in s.requests(8) {
        if r.kind == Kind::Layer {
            assert!(s
                .finish(r.key, r.ticket, &f.pages[r.key], |_| false)
                .is_err());
        } else if r.kind == Kind::Mesh {
            assert!(s.finish(r.key, r.ticket, &[0; 7], |_| panic!()).is_err());
        } else {
            f.finish(&mut s, r);
        }
    }
    s.take_instances();
    assert_eq!(
        (s.stats().faults, s.stats().detailed, s.stats().pending),
        (2, 0, 0)
    );
    for _ in 0..29 {
        s.update(ZERO, ZERO);
        assert!(s.requests(8).is_empty());
    }
    s.update(ZERO, ZERO);
    let retry = s.requests(8);
    assert_eq!(retry.len(), 2);
    for r in retry {
        f.finish(&mut s, r);
    }
    s.take_instances();
    assert_eq!(s.stats().detailed, 1);
}

#[test]
fn camera_lead_never_displaces_immediate_detail() {
    let f = Fixture::new();
    let mut s = f.stream(Budget {
        near: 18.,
        lookahead: 90.,
        cells: 2,
        ..Budget::default()
    });
    s.update(ZERO, v(5000., 0., 0.));
    assert_eq!(s.active, [0, 1]);
    s.update(ZERO, ZERO);
    assert_eq!(s.active, [0]);
    s.update(v(24., 0., 0.), ZERO);
    assert_eq!(s.active, [0]);
    s.update(v(27., 0., 0.), ZERO);
    assert!(s.active.is_empty());
    s.update(v(24., 0., 0.), ZERO);
    assert!(s.active.is_empty());
}

#[test]
fn reservations_and_proxy_limits_are_hard_bounds() {
    let f = Fixture::new();
    for b in [
        Budget {
            geometry_bytes: 32,
            ..Budget::default()
        },
        Budget {
            staging_bytes: 100,
            ..Budget::default()
        },
    ] {
        let mut s = f.stream(b);
        s.update(ZERO, ZERO);
        assert_eq!(s.stats().limited, 2);
        assert_eq!(s.stats().selected, 0);
        assert!(s.requests(8).is_empty());
        assert_eq!(s.take_instances().unwrap().len(), 48);
    }
    let mut s = f.stream(Budget {
        pending: 1,
        proxies: 1,
        instances: 1,
        texture_bytes: texture_bytes(4),
        ..Budget::default()
    });
    s.update(v(201., 0., 0.), ZERO);
    assert_eq!(s.stats().selected, 1);
    assert_eq!(s.take_instances().unwrap()[4], 200.);
    assert_eq!(s.stats().omitted, 2);
    assert_eq!(s.requests(9).len(), 1);
    assert!(s.requests(9).is_empty());
    let mut b = Budget {
        texture_bytes: 1,
        ..Budget::default()
    };
    assert!(Stream::open(f.range(), &f.directory, b).is_err());
    b.near = f32::NAN;
    assert!(b.validate().is_err());
}

#[test]
fn directory_checks_use_64_bit_offsets_and_bounded_allocations() {
    let mut f = Fixture::new();
    let off = (1u64 << 33) + 15;
    let mut header = b"SCCITY\0\x01".to_vec();
    header.extend(off.to_le_bytes());
    words(&mut header, &[22, 44, 55, 0]);
    assert_eq!(Range::directory(&header, off + 22).unwrap().offset, off);
    assert!(Range::directory(&header, off + 23).is_err());
    let dir = f.range();
    f.directory[10] ^= 1;
    assert!(Catalog::parse(dir, &f.directory).is_err());
    assert!(Catalog::parse(f.range(), &f.directory).is_err());
    f.directory[10] ^= 1;
    let start = 32 + model(0.).len();
    f.directory[start..start + 8].copy_from_slice(&33u64.to_le_bytes());
    assert!(Catalog::parse(f.range(), &f.directory).is_err());
    f.directory[start..start + 8].copy_from_slice(&32u64.to_le_bytes());
    let valid = f.directory.clone();
    for n in 0..valid.len() {
        f.directory.truncate(n);
        assert!(Catalog::parse(f.range(), &f.directory).is_err());
        f.directory = valid.clone();
    }
}

#[test]
fn corrupt_but_checksummed_placements_are_rejected_before_publication() {
    let f = Fixture::new();
    for (field, bad) in [(0, 2.), (7, 3.), (11, 0.), (15, f32::NAN)] {
        let mut s = f.stream(Budget {
            cells: 1,
            ..Budget::default()
        });
        s.update(ZERO, ZERO);
        let r = s
            .requests(8)
            .into_iter()
            .find(|r| r.kind == Kind::Placements)
            .unwrap();
        let mut bytes = f.pages[r.key].clone();
        bytes[field * 4..field * 4 + 4].copy_from_slice(&bad.to_le_bytes());
        s.catalog.pages[r.key].checksum = checksum(&bytes);
        assert!(s.finish(r.key, r.ticket, &bytes, |_| panic!()).is_err());
        assert_eq!(s.take_instances().unwrap()[0], 0.);
    }
}

#[test]
fn shared_skyline_textures_survive_eviction_and_respect_tiny_budgets() {
    let mut f = Fixture::new();
    let base = model(32.);
    f.directory[32..32 + base.len()].copy_from_slice(&base);
    let b = Budget {
        near: 20.,
        ..Budget::default()
    };
    let (mut s, level) = Stream::open(f.range(), &f.directory, b).unwrap();
    assert_eq!(level.meshes[0].verts[0].style, 33.);
    // The highest camera needs only the permanently pinned surface. Until
    // that transfer finishes the shader uses a constant albedo.
    s.update(v(0., 500., 0.), ZERO);
    assert_eq!(s.take_table().unwrap()[4 + 12 + 3], -1.);
    let only = s.requests(6);
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].key, 0);
    assert!(f.finish(&mut s, only[0]));
    assert_eq!(s.take_table().unwrap()[4 + 12 + 3], 0.);
    s.update(ZERO, ZERO);
    assert_eq!(
        s.coverage().collect::<Vec<_>>(),
        vec![[-5., -5., 5., 5., 0.]]
    );
    for r in s.requests(8) {
        assert_ne!(r.kind, Kind::Layer);
        assert!(f.finish(&mut s, r));
    }
    assert_eq!(s.coverage().next().unwrap()[4], 1.);
    s.update(v(200., 0., 0.), ZERO);
    assert_eq!(s.stats().layers, 2);
    assert_eq!(s.take_table().unwrap()[4 + 12 + 3], 0.);
    let requests = s.requests(8);
    assert!(requests.iter().any(|r| r.key == 1));
    assert!(requests.iter().all(|r| r.key != 0));

    let b = Budget { layers: 1, ..b };
    let (mut s, level) = Stream::open(f.range(), &f.directory, b).unwrap();
    assert_eq!(level.meshes[0].verts[0].style, 0.);
    s.update(v(200., 0., 0.), ZERO);
    assert_eq!(s.stats().selected, 1);
    assert_eq!(s.stats().layers, 1);
    assert!(s.requests(8).iter().all(|r| r.key != 0));

    let invalid = model(34.);
    f.directory[32..32 + invalid.len()].copy_from_slice(&invalid);
    assert!(Stream::open(f.range(), &f.directory, b).is_err());
}

#[test]
fn unchanged_fields_survive_motion_and_a_failed_publication_can_retry() {
    use crate::{scene::kind::CUSTOM, visibility::Visibility};
    let f = Fixture::new();
    let (mut s, level) = Stream::open(
        f.range(),
        &f.directory,
        Budget {
            near: 20.,
            far: 400.,
            lookahead: 50.,
            ..Budget::default()
        },
    )
    .unwrap();
    let mut scene = Visibility::new();
    s.update(ZERO, ZERO);
    assert!(scene.sync_city(&mut s).is_err());
    scene.custom(CUSTOM, &level.meshes[0]);
    assert!(scene.sync_city(&mut s).unwrap());
    assert_eq!(s.stats().proxies, 3);
    assert!(!scene.sync_city(&mut s).unwrap());
    for r in s.requests(8) {
        s.finish(r.key, r.ticket, &f.pages[r.key], |upload| {
            if let Upload::Mesh(slot, m) = upload {
                scene.custom(CUSTOM + slot, &m);
            }
            true
        })
        .unwrap();
    }
    assert!(scene.sync_city(&mut s).unwrap());
    assert_eq!(s.stats().detailed, 1);
    // A changed view and the same occupants need no new transform packets.
    s.update(v(5., 1., 0.), ZERO);
    assert!(!scene.sync_city(&mut s).unwrap());
    // Move by less than one skyline refresh step at a time. Never miss
    // a nearby block or keep drawing a stale copy after the trip.
    for i in 1..=140 {
        let eye = v(i as f32 * 5., 2., 0.);
        s.update(eye, v(47., 0., 0.));
        for &id in &s.active {
            assert!(s.visible.contains(&id));
        }
        scene.sync_city(&mut s).unwrap();
    }
    assert_eq!(s.stats().instances, 0);
    assert!(!scene.sync_city(&mut s).unwrap());
}

#[test]
fn moving_instances_follow_source_ids_across_slot_reuse_and_layer_delays() {
    let f = Fixture::new();
    let mut s = f.stream(Budget {
        near: 25.,
        meshes: 1,
        layers: 1,
        cells: 1,
        ..Budget::default()
    });
    let row = [
        0., 0., 0., 400., 1., 2., 3., 0., 0., 0., 1., 1., 1., 1., 0.81, 0.65,
    ];
    s.set_moving(&row).unwrap();
    s.update(ZERO, ZERO);
    let mut later = None;
    for r in s.requests(8) {
        if r.kind == Kind::Layer {
            later = Some(r);
        } else {
            assert!(f.finish(&mut s, r));
        }
    }
    assert_eq!(s.moving_instances().count(), 0);
    assert!(f.finish(&mut s, later.unwrap()));
    let old = s.moving_instances().next().unwrap();
    assert_eq!(old[0], 1.);
    assert_eq!(&old[1..], &row[1..]);
    for (field, bad) in [(0, 2.), (0, 0.5), (4, f32::NAN), (10, 0.), (15, -1.)] {
        let mut malformed = row;
        malformed[field] = bad;
        assert!(s.set_moving(&malformed).is_err());
    }
    assert!(s.set_moving(&row[..15]).is_err());
    assert!(s.set_moving(&row.repeat(4097)).is_err());
    assert_eq!(s.moving_instances().next(), Some(old));
    s.update(v(200., 0., 0.), ZERO);
    for r in s.requests(8) {
        assert!(f.finish(&mut s, r));
    }
    assert_eq!(s.moving_instances().count(), 0);
    let mut other = row;
    other[0] = 1.;
    s.set_moving(&other).unwrap();
    assert_eq!(s.moving_instances().next(), Some(old));
    s.set_moving(&[]).unwrap();
    assert_eq!(s.moving_instances().count(), 0);
}
