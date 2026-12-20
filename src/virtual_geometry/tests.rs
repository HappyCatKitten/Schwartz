use super::*;
use crate::{
    cluster::{build_with, BuildOptions},
    math::*,
    mesh::BASE as PLAIN,
    scene::{Camera, Surface},
};

pub(super) fn model() -> Vec<u8> {
    let mut m = Mesh::default();
    let n = 24;
    for z in 0..=n {
        for x in 0..=n {
            let u = x as f32 * 0.1 - 1.2;
            let v0 = z as f32 * 0.1 - 1.2;
            let i = m.vertex(
                v(u, 0.12 * (u * 4.).sin() * (v0 * 5.).cos(), v0),
                Y,
                [u, v0],
                PLAIN,
            );
            if x > 0 && z > 0 {
                m.quad(i - n - 2, i - 1, i, i - n - 1);
            }
        }
    }
    m.normals();
    build_with(
        &m,
        BuildOptions {
            leaf_triangles: 64,
            ..Default::default()
        },
    )
    .unwrap()
}
pub(super) fn external(data: &[u8]) -> Asset {
    let catalog = Catalog::parse(data).unwrap();
    let prefix = Catalog::prefix_len(data).unwrap();
    Asset::external(&data[..prefix], &data[catalog.nodes[0].range()]).unwrap()
}
pub(super) fn step(c: &mut Cache, copies: u32) -> List {
    let eye = v(0., 3.1, 2.4);
    let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
    c.height = 720;
    c.begin();
    for i in 0..copies {
        assert!(c.place(
            0,
            Instance::new(M4::IDENTITY, Surface::default(), i + 1),
            clip,
            eye
        ));
    }
    let mut list = List::new();
    let mut instances = Vec::new();
    c.collect(&mut list, &mut instances, |_, _| false);
    assert!(list
        .calls
        .iter()
        .all(|d| d.first + d.count <= instances.len() as u32));
    assert_eq!(
        list.calls.iter().map(|d| d.count).sum::<u32>(),
        c.stats().drawn_pages
    );
    assert!(list.calls.iter().all(|d| d.indices > 0));
    assert!(c.stats().gpu_bytes <= c.budget.bytes && c.stats().resident <= c.budget.pages);
    list
}
pub(super) fn reply(c: &mut Cache, req: Request, data: &[u8]) -> Result<bool, String> {
    let r = req.offset as usize;
    c.finish_request(req, &data[r..r + req.length as usize])
}
#[cfg(feature = "instancing")]
#[test]
fn mirrored_placements_share_page_reads_and_keep_separate_lod_histories() {
    use crate::visibility::{View as Pass, Visibility, OWNER_INSTANCES};
    let data = model();
    let mut scene = Visibility::new();
    let a = external(&data);
    let budget = Budget {
        pages: a.catalog.nodes.len() as u32,
        bytes: a.catalog.nodes.iter().map(size_of_page).sum(),
        error_px: 0.,
        ..Default::default()
    };
    let root = a.root;
    let meshes = std::slice::from_ref(&root);
    assert!(scene.mount_detail_geometry(0, external(&data)).is_err());
    scene.custom(CUSTOM, &root);
    scene.add_detail(0, 1, meshes).unwrap();
    scene.mount_detail_geometry(0, external(&data)).unwrap();
    assert!(scene.mount(0, external(&data)).is_err());
    assert!(scene.add_detail(0, 2, meshes).is_err());
    scene.virtual_geometry.set_budget(budget).unwrap();
    scene.virtual_geometry.height = 720;
    let row = |x| {
        [
            0., 8., 16., 40., 0., 0., 0., 0., 0., 0., 1., x, 1.2, 1., 0.9, 0.73,
        ]
    };
    let field = [row(-1.), row(1.)].concat();
    scene.set_instances(&field).unwrap();
    assert!(scene.mount_detail_geometry(0, external(&data)).is_err());
    let draw = |scene: &mut Visibility, pass, eye| {
        scene.begin(&[], &[], &[]);
        let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
        scene.collect(clip, pass, eye, 2)
    };
    let eye = v(0., 3.1, 2.4);
    let id = (CUSTOM * 3) + 1;
    assert_eq!(
        draw(&mut scene, Pass::Primary, Z * 20.).calls[0].geometry,
        id
    );
    assert_eq!(
        draw(&mut scene, Pass::Reflection, eye).calls[0].geometry,
        id + 1
    );
    assert!(scene.virtual_geometry.take_requests().is_empty());
    let coarse = draw(&mut scene, Pass::Primary, eye);
    assert_eq!(coarse.calls.len(), 1);
    assert_eq!(coarse.calls[0].geometry, id + 2);
    assert_eq!(coarse.calls[0].count, 2);
    assert_eq!(scene.virtual_geometry.models[&0].histories.len(), 2);
    let requests = scene.virtual_geometry.take_requests();
    assert_eq!(requests.len(), 2);
    assert_ne!(requests[0].page, requests[1].page);
    reply(&mut scene.virtual_geometry, requests[0], &data).unwrap();
    let partial = draw(&mut scene, Pass::Primary, eye);
    assert_eq!(partial.calls.len(), 1);
    assert_eq!(partial.calls[0].geometry, id + 2);
    let sun = v(0., 2.8, 1.9);
    let shadow = draw(&mut scene, Pass::SunNear, sun);
    assert_eq!(shadow.calls.len(), 1);
    assert_eq!(shadow.calls[0].geometry, id + 2);
    assert!(!scene.virtual_geometry.secondary_changed());
    reply(&mut scene.virtual_geometry, requests[1], &data).unwrap();
    assert!(scene.virtual_geometry.secondary_changed());
    assert!(!scene.virtual_geometry.secondary_changed());
    let detailed = draw(&mut scene, Pass::Primary, eye);
    assert_eq!(detailed.calls.len(), 2);
    for batch in detailed.calls {
        assert_eq!(batch.count, 2);
        let pair = &scene.instances[batch.first as usize..][..2];
        assert_eq!(pair[0].rows[0][0] * pair[1].rows[0][0], -1.);
        for item in pair {
            assert_eq!(item.color_id, [0.9, 0.9, 0.9, OWNER_INSTANCES as f32]);
            assert_eq!(item.material[1], 0.73);
        }
    }
    let pending = scene.virtual_geometry.stats().pending;
    let shadow = draw(&mut scene, Pass::SunNear, sun);
    assert_eq!(shadow.calls.len(), 4);
    assert!(shadow.calls.iter().all(|d| d.geometry >= BASE));
    assert_eq!(shadow.triangles, detailed.triangles);
    assert_eq!(scene.virtual_geometry.stats().pending, pending);
    assert!(!scene.virtual_geometry.secondary_changed());
    scene.virtual_geometry.set_enabled(false);
    assert!(scene.virtual_geometry.secondary_changed());
    assert_eq!(
        draw(&mut scene, Pass::Primary, eye).calls[0].geometry,
        id + 2
    );
    assert_eq!(scene.virtual_geometry.stats().resident, 1);
    scene.virtual_geometry.set_enabled(true);
    draw(&mut scene, Pass::Primary, eye);
    assert!(scene.set_instances(&[0.]).is_err());
    assert_eq!(scene.virtual_geometry.models[&0].histories.len(), 2);
    scene.set_instances(&field).unwrap();
    assert!(scene.virtual_geometry.models[&0].histories.is_empty());
}

#[cfg(feature = "instancing")]
#[test]
fn virtual_base_accepts_placements_without_a_near_tier() {
    use crate::visibility::{View as Pass, Visibility};
    let data = model();
    let mut scene = Visibility::new();
    scene.mount(0, external(&data)).unwrap();
    scene
        .set_instances(&[
            0., 0., 0., 40., 0., 0., 0., 0., 0., 0., 1., 1., 1., 1., 1., 1.,
        ])
        .unwrap();
    scene.virtual_geometry.height = 720;
    let eye = v(0., 3.1, 2.4);
    let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
    scene.collect(clip, Pass::Primary, eye, 2);
    assert_eq!(scene.virtual_geometry.stats().instances, 1);
    assert_eq!(scene.virtual_geometry.take_requests().len(), 2);
}
#[test]
fn fallback_until_both_children_arrive_and_ignore_old_or_corrupt_pages() {
    let data = model();
    let mut c = Cache::default();
    c.install(0, external(&data)).unwrap();
    let first = step(&mut c, 1);
    let initial = c.take_requests();
    assert_eq!(initial.len(), 2);
    assert!(reply(&mut c, initial[1], &data).unwrap());
    assert_eq!(step(&mut c, 1).triangles, first.triangles);
    assert!(c.take_requests().is_empty());
    assert!(c.finish_request(initial[0], &[0, 1, 2]).is_err());
    assert_eq!(c.stats().faults, 1);
    assert_eq!(step(&mut c, 1).calls.len(), 1);
    c.install(0, external(&data)).unwrap();
    step(&mut c, 1);
    let new = c.take_requests();
    assert_eq!(new.len(), 2);
    assert_ne!(new[0].generation, initial[0].generation);
    assert!(!reply(&mut c, initial[0], &data).unwrap());
    for req in new {
        assert!(reply(&mut c, req, &data).unwrap());
    }
    assert_eq!(step(&mut c, 1).calls.len(), 2);
    c.clear();
    assert_eq!(c.stats().resident, 0);
    assert_eq!(c.stats().gpu_bytes, 0);
}
#[test]
fn byte_limit_avoids_pointless_requests_and_invalid_updates_are_atomic() {
    let data = model();
    let mut c = Cache::default();
    c.install(0, external(&data)).unwrap();
    let n = &c.catalog(0).unwrap().nodes;
    let limit = size_of_page(&n[0]) + size_of_page(&n[1]) + size_of_page(&n[2]) - 1;
    let b = Budget {
        bytes: limit,
        ..Default::default()
    };
    c.set_budget(b).unwrap();
    for _ in 0..5 {
        assert_eq!(step(&mut c, 1).calls.len(), 1);
        assert!(c.take_requests().is_empty());
        assert_eq!(c.stats().limited, 1);
    }
    assert!(c.set_budget(Budget { bytes: 1024, ..b }).is_err());
    assert!(c
        .set_budget(Budget {
            error_px: f32::NAN,
            ..b
        })
        .is_err());
    assert!(c.install(300, external(&data)).is_err());
    assert_eq!(c.budget(), b);
    assert!(c.has(0));
}
#[test]
fn all_leaves_are_instanced_and_shrinking_the_cache_preserves_root() {
    let data = model();
    let catalog = Catalog::parse(&data).unwrap();
    let mut c = Cache::default();
    c.install(0, Asset::from_bytes(data).unwrap()).unwrap();
    c.set_budget(Budget {
        error_px: 0.,
        uploads: 2,
        ..Default::default()
    })
    .unwrap();
    for _ in 0..64 {
        step(&mut c, 2);
        assert!(c.stats().uploads <= 2);
        if c.stats().requested == 0 {
            break;
        }
    }
    assert_eq!(c.stats().drawn_triangles, catalog.source_triangles * 2);
    assert_eq!(c.stats().draw_calls * 2, c.stats().drawn_pages);
    assert_eq!(c.stats().resident, catalog.nodes.len() as u32);
    c.set_budget(Budget {
        pages: 1,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(c.stats().resident, 1);
    assert_eq!(step(&mut c, 2).triangles, catalog.nodes[0].triangles * 2);
    c.flush();
    assert_eq!(c.stats().resident, 1);
    c.remove(0);
    assert_eq!(c.stats().resident, 0);
}
#[test]
fn a_small_part_gets_full_detail_when_the_whole_model_fits() {
    let data = model();
    let mut c = Cache::default();
    c.install(0, Asset::from_bytes(data).unwrap()).unwrap();
    c.set_budget(Budget {
        error_px: 0.,
        ..Default::default()
    })
    .unwrap();
    let eye = v(0., 3.1, 2.4);
    let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
    c.height = 720;
    for _ in 0..64 {
        c.begin();
        for (i, scale) in [1., 0.025].into_iter().enumerate() {
            let m = M4::trs(ZERO, Quat::IDENTITY, ONE * scale);
            assert!(c.place(
                0,
                Instance::new(m, Surface::default(), i as u32 + 1),
                clip,
                eye
            ));
        }
        c.collect(&mut List::new(), &mut Vec::new(), |_, _| false);
        if c.stats().requested == 0 {
            break;
        }
    }
    let stats = c.stats();
    assert_eq!(
        stats.drawn_triangles,
        2 * c.catalog(0).unwrap().source_triangles
    );
    assert_eq!(stats.limited, 0);
    assert!(stats.gpu_bytes <= c.budget().bytes);
}
#[test]
fn file_reads_are_lazy_and_truncation_cannot_replace_the_coarse_mesh() {
    let path =
        std::env::temp_dir().join(format!("schwartz-page-test-{}.scmesh", std::process::id()));
    let data = model();
    let cat = Catalog::parse(&data).unwrap();
    std::fs::write(&path, &data).unwrap();
    let mut c = Cache::default();
    c.install(0, Asset::open(&path).unwrap()).unwrap();
    std::fs::write(&path, &data[..cat.nodes[0].range().end]).unwrap();
    assert_eq!(step(&mut c, 1).triangles, cat.nodes[0].triangles);
    assert!(c.stats().faults > 0);
    assert!(Asset::open(&path).is_err());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn asynchronous_arrival_order_cannot_choose_a_different_cover() {
    let data = model();
    let run = |order: u32, pages: u32| {
        let mut c = Cache::default();
        c.install(0, external(&data)).unwrap();
        c.set_budget(Budget {
            pages,
            error_px: 0.,
            ..Default::default()
        })
        .unwrap();
        let mut tickets = Vec::new();
        for _ in 0..96 {
            let frame = step(&mut c, 1);
            tickets.extend(c.take_requests());
            if tickets.is_empty() {
                assert_eq!(c.stats().requested, 0);
                assert!(frame.calls.iter().all(|x| x.first == 0));
                return c.draws.iter().map(|d| d.logical).collect::<Vec<_>>();
            }
            if order == 0 {
                for t in tickets.drain(..) {
                    assert!(reply(&mut c, t, &data).unwrap());
                }
            } else {
                let i = if order == 1 { 0 } else { tickets.len() - 1 };
                let t = tickets.remove(i);
                assert!(reply(&mut c, t, &data).unwrap());
            }
        }
        panic!("Did not converge");
    };
    for pages in [9, 15, 23, 29, 39, 47] {
        let immediate = run(0, pages);
        for order in [1, 2] {
            assert_eq!(run(order, pages), immediate);
        }
    }
}

#[cfg(feature = "instancing")]
#[test]
fn gpu_quotas_count_shared_detail_bytes_once_but_reserve_each_dispatch() {
    let data = model();
    let mut c = Cache::default();
    c.install_detail(0, external(&data), 12).unwrap();
    let model = &c.models[&0];
    let nodes = &model.catalog.nodes;
    let full_bytes = nodes.iter().map(size_of_page).sum::<u32>();
    let full_pages = nodes.len() as u32;
    let full_triangles = nodes.iter().map(|n| n.triangles).sum::<u32>();
    let cap = Budget {
        pages: 2 * full_pages - 1,
        bytes: full_bytes,
        triangles: 2 * full_triangles,
        error_px: 0.,
        ..Default::default()
    };
    c.set_budget(cap).unwrap();
    let eye = v(0., 3.1, 2.4);
    let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
    c.height = 720;
    c.begin();
    for (row, scale) in [1., 0.025].into_iter().enumerate() {
        let m = M4::trs(ZERO, Quat::IDENTITY, ONE * scale);
        let placement = Instance::new(m, Surface::default(), row as u32);
        assert!(c.place_row(0, row, placement, clip, eye, true));
    }
    let quota = |c: &Cache, i: usize| c.quotas(true)(&c.work[i], &c.models[&0]);
    for i in 0..2 {
        assert_eq!(
            quota(&c, i),
            (full_pages, full_triangles, u64::from(full_bytes))
        );
    }
    // A smaller table or triangle budget must still constrain the second
    // placement even though all the physical mesh buffers fit exactly.
    c.set_budget(Budget {
        pages: full_pages,
        triangles: full_triangles,
        ..cap
    })
    .unwrap();
    let (pages, triangles, bytes) = quota(&c, 1);
    assert!(pages < full_pages && triangles < full_triangles);
    assert_eq!(bytes, u64::from(full_bytes));
    // Do not admit a full cover when physical storage really is too small.
    c.set_budget(Budget {
        bytes: full_bytes - 1,
        ..cap
    })
    .unwrap();
    assert!(quota(&c, 1).2 < u64::from(full_bytes));
}

#[cfg(feature = "delivery")]
mod delivery {
    use super::*;
    use crate::cluster::Node;
    fn words(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|u| u.to_le_bytes()).collect()
    }
    fn decode(c: &mut Cache, r: Request, data: &[u8]) -> Vec<u8> {
        let mut bytes = words(&c.delivery_pending(r).unwrap());
        bytes.extend_from_slice(&data[r.offset as usize..(r.offset + r.length) as usize]);
        let raw = words(&Node::decode_delivery(&bytes).unwrap());
        bytes[44] ^= 1;
        assert!(Node::decode_delivery(&bytes).is_err());
        assert!(Node::decode_delivery(&bytes[..43]).is_err());
        raw
    }
    #[test]
    fn worker_roundtrip_matches_native_mesh_and_rejects_bad_packets() {
        for data in [model(), crate::cluster::repack_pages(&model()).unwrap()] {
            let mut c = Cache::default();
            c.install(0, external(&data)).unwrap();
            step(&mut c, 1);
            let reqs = c.take_requests();
            assert!(!reqs.is_empty());
            for r in reqs {
                let raw = decode(&mut c, r, &data);
                let node = c.catalog(0).unwrap().nodes[r.page as usize];
                let native = c.catalog(0).unwrap().mesh(r.page, &data).unwrap();
                let mesh = node.delivery_mesh(&raw).unwrap();
                assert_eq!(native.indices, mesh.indices);
                assert_eq!(native.verts, mesh.verts);
                assert!(node.delivery_mesh(&raw[1..]).is_err());
                for i in [0, 4, raw.len() - 4] {
                    let mut invalid = raw.clone();
                    invalid[i..i + 4].fill(0xff);
                    assert!(node.delivery_mesh(&invalid).is_err());
                }
                assert!(c.finish_delivery(r, &raw).unwrap());
                assert!(!c.finish_delivery(r, &raw).unwrap());
            }
        }
    }

    #[test]
    fn reversal_retires_old_tickets_and_preserves_coarse_draw() {
        let data = model();
        let mut c = Cache::default();
        c.install(0, external(&data)).unwrap();
        step(&mut c, 1);
        let old = c.take_requests();
        assert!(!old.is_empty());
        let late = decode(&mut c, old[0], &data);
        step(&mut c, 0);
        for &r in &old {
            assert!(c.delivery_pending(r).is_none());
        }
        assert!(c.pending.is_empty());
        assert!(!c.finish_delivery(old[0], &late).unwrap());
        assert!(step(&mut c, 1).triangles > 0);
        let first = c.take_requests()[0];
        let packet = decode(&mut c, first, &data);
        c.install(0, external(&data)).unwrap();
        assert!(!c.finish_delivery(first, &packet).unwrap());
        assert_eq!(c.stats().faults, 0);
    }
}
