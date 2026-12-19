use super::*;
use crate::{
    math::{v, ZERO},
    scene::{Camera, Surface},
    virtual_geometry::tests::{external, model, reply, step},
};

fn prepare(p: &mut Plan, c: &Cache) {
    // The test driver's collect() also sorts the direct draws. Restore the
    // planner's contiguous terminal run for each placement before packing.
    let mut draws = c.draws.clone();
    draws.sort_unstable_by_key(|d| d.instance);
    assert!(p.build(&c.models, &c.work, &draws, 7, c.budget.error_px, true));
    assert!(
        p.nodes.len() >= c.draws.len() && p.nodes.len() <= c.work.len() + c.budget.pages as usize
    );
    assert!(p.triangles >= c.stats.drawn_triangles);
    let mut first = 0;
    for group in &p.groups {
        assert_eq!(group.first, first);
        assert!((1..=GROUP_SIZE as u32).contains(&group.count));
        let logical = p.nodes[first as usize].links[2];
        let m = &c.models[&(logical >> 18)];
        let page = (logical & PAGE_MASK) as usize;
        assert_ne!(group.handle, 0);
        assert_eq!(group.handle, m.handles[page]);
        assert_eq!(group.indices, m.catalog.nodes[page].triangles * 3);
        for n in &p.nodes[first as usize..(first + group.count) as usize] {
            assert_eq!(n.links[2], logical);
            let view = &p.views[n.links[1] as usize];
            let work = &c.work[n.links[1] as usize];
            assert_eq!(view.meta, [7 + n.links[1], work.object, m.generation, 1]);
            assert_eq!(view.eye_focal, work.eye.with(work.focal));
            assert_eq!(
                n.center_error,
                m.catalog.nodes[page]
                    .center
                    .with(m.catalog.nodes[page].error)
            );
            if n.links[0] == NONE {
                assert_eq!(page, 0);
            } else {
                let parent = &p.nodes[n.links[0] as usize];
                assert_eq!(n.links[1], parent.links[1]);
                assert_eq!(n.links[3], parent.links[3] + 1);
                assert_eq!(
                    parent.links[2],
                    (logical & !PAGE_MASK) | m.catalog.nodes[page].parent
                );
                assert!(parent.extent_threshold[3] >= 0.);
            }
        }
        first += group.count;
    }
    assert_eq!(first as usize, p.nodes.len());
    assert_eq!(
        p.nodes
            .iter()
            .filter(|n| n.extent_threshold[3] < 0.)
            .count(),
        draws.len()
    );
}

#[test]
fn parent_is_terminal_while_a_visible_sibling_is_missing() {
    let bytes = model();
    let mut c = Cache::default();
    let mut p = Plan::default();
    c.install(0, external(&bytes)).unwrap();
    step(&mut c, 1);
    let q = c.take_requests();
    assert_eq!(q.len(), 2);
    assert!(reply(&mut c, q[0], &bytes).unwrap());
    step(&mut c, 1);
    prepare(&mut p, &c);
    assert_eq!(p.nodes.len(), 1);
    assert!(p.nodes[0].extent_threshold[3] < 0.);
    assert!(reply(&mut c, q[1], &bytes).unwrap());
    step(&mut c, 1);
    prepare(&mut p, &c);
    assert_eq!(p.nodes.len(), 3);
    assert_eq!(p.nodes[0].extent_threshold[3], c.budget.error_px);
    let prior = p.views[0].meta[2];
    c.install(0, external(&bytes)).unwrap();
    step(&mut c, 1);
    prepare(&mut p, &c);
    assert_ne!(p.views[0].meta[2], prior);
    assert_eq!(p.nodes.len(), 1);
}

#[test]
fn mixed_frontiers_are_bounded_and_cover_every_admitted_leaf_once() {
    let mut c = Cache::default();
    c.install(0, Asset::from_bytes(model()).unwrap()).unwrap();
    let mut p = Plan::default();
    let mut seed = 7u32;
    for pages in [4, 11, 23, 49, 97, 227, 9, 42] {
        c.set_budget(Budget {
            pages,
            error_px: 0.,
            uploads: 7,
            ..Budget::default()
        })
        .unwrap();
        for _ in 0..8 {
            step(&mut c, 3);
            prepare(&mut p, &c);
            assert!(p.triangles <= c.budget.triangles);
            // Any mixture of GPU stops is safe, even a nonmonotone sequence.
            let stop: Vec<_> = p
                .nodes
                .iter()
                .map(|n| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    n.extent_threshold[3] < 0. || seed >> 29 == 0
                })
                .collect();
            let mut selected = BTreeSet::new();
            for (i, node) in p.nodes.iter().enumerate() {
                let mut parent = node.links[0];
                let mut eligible = stop[i];
                while parent != NONE {
                    eligible &= !stop[parent as usize];
                    parent = p.nodes[parent as usize].links[0];
                }
                if eligible {
                    assert!(selected.insert((node.links[1], node.links[2])));
                }
            }
            let catalog = &c.models[&0].catalog;
            for leaf in &c.draws {
                let mut count = 0;
                let mut id = leaf.logical;
                while id != NONE {
                    count += u32::from(selected.contains(&(leaf.instance, id)));
                    id = catalog.nodes[id as usize].parent;
                }
                assert_eq!(count, 1);
            }
            let sum: u32 = selected
                .iter()
                .map(|&(_, i)| catalog.nodes[i as usize].triangles)
                .sum();
            assert!(sum <= p.triangles);
        }
    }
}

#[test]
fn stable_order_and_chunk_limits_survive_multiple_models_and_reused_scratch() {
    assert!(!fits(0, 1));
    assert!(fits(4096, 4096));
    assert!(!fits(4097, 4096));
    let bytes = model();
    let mut c = Cache::default();
    for slot in [0, 255] {
        c.install(slot, external(&bytes)).unwrap();
    }
    let mut p = Plan::default();
    let eye = v(0., 2., 4.);
    let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
    for count in [65, 1, 33, 2, 68] {
        c.set_budget(Budget {
            pages: 2,
            ..Budget::default()
        })
        .unwrap();
        c.begin();
        for i in (0..count).rev() {
            for slot in [255, 0] {
                assert!(c.place(
                    slot,
                    Instance::new(M4::IDENTITY, Surface::default(), i + 1),
                    clip,
                    eye
                ));
            }
        }
        c.collect(&mut List::new(), &mut Vec::new(), |_, _| false);
        prepare(&mut p, &c);
        assert_eq!(p.groups.len(), 2 * (count as usize).div_ceil(GROUP_SIZE));
        assert_eq!(p.nodes.len(), 2 * count as usize);
        let keys: Vec<_> = p
            .nodes
            .iter()
            .map(|n| (n.links[2], p.views[n.links[1] as usize].meta[1]))
            .collect();
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    }
    let first = c.draws[0];
    assert!(!p.build(&c.models, &c.work, &[first, first], 0, 1., false));
    c.models.get_mut(&0).unwrap().handles[0] = 0;
    assert!(!p.build(&c.models, &c.work, &[first], 0, 1., false));
}
