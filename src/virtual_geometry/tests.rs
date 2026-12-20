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
