use super::*;
use crate::{
    math::{v, Frustum, M4, ONE, X, Y, Z, ZERO},
    mesh::{Vertex, BASE},
};
use std::collections::{BTreeMap, BTreeSet};

fn grid(n: u32) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let w = j as f32 / n as f32;
            let x = (u - 0.5) * 16.;
            let z = (w - 0.5) * 16.;
            let height = (x * 0.67).sin() * (z * 0.74).cos() + 0.075 * (x * 3.1 + z * 2.7).sin();
            let k = m.vertex(v(x, height, z), Y, [u, w], BASE);
            m.verts[k as usize].tint = v(0.55 + u * 0.2, 0.2, w);
            if i > 0 && j > 0 {
                let d = n + 1;
                m.quad(k - d - 1, k - 1, k, k - d);
            }
        }
    }
    m.normals();
    m
}
fn cfg() -> BuildOptions {
    BuildOptions {
        leaf_triangles: 96,
        ..BuildOptions::default()
    }
}
fn fixture() -> (Vec<u8>, Catalog) {
    let bytes = build_with(&grid(31), cfg()).unwrap();
    let catalog = Catalog::parse(&bytes).unwrap();
    (bytes, catalog)
}

#[test]
fn independent_pages_survive_lossless_round_trip() {
    let mesh = grid(33);
    let bytes = build_with(&mesh, cfg()).unwrap();
    assert_eq!(build_with(&mesh, cfg()).unwrap(), bytes);
    let size = Catalog::prefix_len(&bytes[..HEADER_BYTES]).unwrap();
    let catalog = Catalog::parse(&bytes[..size]).unwrap();
    assert_eq!(catalog.file_len, bytes.len());
    assert_eq!(catalog.nodes[0].range().start, size);
    assert_eq!(catalog.nodes.last().unwrap().range().end, bytes.len());
    assert!(catalog.nodes[0].triangles < catalog.source_triangles / 4);
    let mut restored = Vec::new();
    for (id, n) in catalog.nodes.iter().enumerate().rev() {
        let m = catalog.decode(id as u32, &bytes[n.range()]).unwrap();
        assert_eq!(m.verts.len(), n.vertices as usize);
        assert_eq!(m.indices.len(), n.triangles as usize * 3);
        if n.is_leaf() {
            restored.extend(
                m.indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(|i| codec::components(&m.verts[i as usize]))),
            );
        }
    }
    let mut original = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| codec::components(&mesh.verts[i as usize])))
        .collect::<Vec<_>>();
    original.sort_unstable();
    restored.sort_unstable();
    assert_eq!(restored, original);
}

type Position = [u32; 3];
type Edge = (Position, Position);
/// Compare oriented exterior edges after cancelling internal pairs.
/// Each plane of constant UV here is a height field, so every rendered
/// triangle must point up even when its slope varies.
fn boundary(pages: &[&Mesh]) -> BTreeSet<Edge> {
    let mut edges = BTreeMap::<Edge, i32>::new();
    let mut hits = BTreeMap::<Edge, u32>::new();
    for page in pages {
        for face in page.indices.as_chunks::<3>().0 {
            let [a, b, c] = face.map(|i| page.verts[i as usize]);
            assert!((b.p - a.p).cross(c.p - a.p).y > 0.);
            let [a, b, c] = [a, b, c].map(|x| x.p.array().map(f32::to_bits));
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let edge = (p.min(q), p.max(q));
                *edges.entry(edge).or_default() += if p < q { 1 } else { -1 };
                *hits.entry(edge).or_default() += 1;
            }
        }
    }
    let mut result = BTreeSet::new();
    for (edge, sign) in edges {
        assert!(hits[&edge] <= 2, "non-manifold edge");
        match sign {
            1 => {
                result.insert(edge);
            }
            -1 => {
                result.insert((edge.1, edge.0));
            }
            0 => {}
            _ => panic!("winding mismatch"),
        }
    }
    result
}

#[test]
fn every_level_preserves_shared_borders_in_both_codecs() {
    let source = grid(37);
    for build in [build_with, build_compact, build_graph, build_graph_compact] {
        let bytes = build(&source, cfg()).unwrap();
        let catalog = Catalog::parse(&bytes).unwrap();
        let meshes = (0..catalog.nodes.len())
            .map(|i| catalog.mesh(i as u32, &bytes).unwrap())
            .collect::<Vec<_>>();
        let mut attributes = BTreeMap::<Position, [u32; 12]>::new();
        for (i, n) in catalog.nodes.iter().enumerate() {
            for x in &meshes[i].verts {
                let fields = codec::components(x);
                if let Some(other) = attributes.insert(x.p.array().map(f32::to_bits), fields) {
                    assert_eq!(
                        fields, other,
                        "a mixed-depth seam changed a vertex attribute"
                    );
                }
            }
            if !n.is_leaf() {
                let children = n.children.map(|id| &meshes[id as usize]);
                assert_eq!(boundary(&[&meshes[i]]), boundary(&children));
            }
        }
        let base = boundary(&[&meshes[0]]);
        assert_eq!(base.len(), 4 * 37);
        let mut cut = Cut::default();
        for pages in [5, 17, 29, 71, 200] {
            cut.update(
                &catalog,
                View {
                    eye: v(3., 1., -5.),
                    pages,
                    threshold: 0.,
                    ..View::default()
                },
                |_| true,
            );
            let visible: Vec<_> = cut.draw.iter().map(|&j| &meshes[j as usize]).collect();
            assert_eq!(base, boundary(&visible));
        }
    }
}

// Nine adjoining UV strips. Every strip has a distinct material, mirrored
// tangent sign on alternate strips, and different normals along every seam.
fn strips() -> Mesh {
    strip_rows(48)
}

fn strip_rows(rows: u32) -> Mesh {
    let mut m = Mesh::default();
    for strip in 0..9 {
        let sign = if strip % 2 == 0 { 1. } else { -1. };
        for z in 0..=rows {
            let t = z as f32 / rows as f32;
            for x in 0..=4 {
                let i = m.vertex(
                    v((4 * strip + x) as f32, 0., z as f32 * (48. / rows as f32)),
                    v(0.1 * sign, 1., 0.).norm(),
                    [sign * x as f32 / 4., t],
                    BASE,
                );
                m.verts[i as usize].style = 32. + strip as f32;
                m.verts[i as usize].tint = v(0., 0., sign);
                if x > 0 && z > 0 {
                    m.quad(i - 6, i - 1, i, i - 5);
                }
            }
        }
    }
    m
}

#[test]
fn authored_root_preserves_both_meshes_and_never_appears_beside_detail() {
    // Independent UV borders, alternating mirrored tangents and materials,
    // a different silhouette, and a source larger than the normal leaf cap.
    let source = strip_rows(96);
    let mut proxy = strip_rows(4);
    proxy.verts[0].p.y = 0.125;
    let opts = BuildOptions {
        leaf_triangles: 6550,
        ..cfg()
    };
    let packed = build_graph_with_proxy(&source, opts, &proxy, 0.125).unwrap();
    assert_eq!(
        packed,
        build_graph_with_proxy(&source, opts, &proxy, 0.125).unwrap()
    );
    let faces = |pages: &[&Mesh]| {
        let mut result = Vec::new();
        for m in pages {
            for f in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = f.map(|i| codec::components(&m.verts[i as usize]));
                result.push([a, b, c].min([b, c, a]).min([c, a, b]));
            }
        }
        result.sort_unstable();
        result
    };
    for data in [&packed, &repack_pages(&packed).unwrap()] {
        let c = Catalog::parse(data).unwrap();
        assert_eq!(c.nodes.len(), 3);
        assert_eq!(c.nodes[0].error, 0.125);
        assert!(c.nodes[0].extent.y >= 0.0625);
        let [root, left, right] = [0, 1, 2].map(|i| c.mesh(i, data).unwrap());
        assert_eq!(faces(&[&root]), faces(&[&proxy]));
        assert_eq!(faces(&[&left, &right]), faces(&[&source]));
        let view = View {
            threshold: 0.,
            pages: 3,
            triangles: c.source_triangles,
            ..View::default()
        };
        let mut cut = Cut::default();
        for cap in [
            View { pages: 2, ..view },
            View {
                triangles: c.source_triangles - 1,
                ..view
            },
        ] {
            cut.update(&c, cap, |i| i == ROOT);
            assert_eq!(cut.draw, [ROOT]);
            assert!(cut.requests.is_empty());
        }
        let bytes = c.nodes.iter().map(Node::gpu_bytes).sum::<u64>();
        cut.update_bounded(&c, view, |_| true, |_| false, bytes - 1);
        assert_eq!(cut.draw, [ROOT]);
        cut.update(&c, view, |i| i != 1);
        assert_eq!(cut.draw, [ROOT]);
        assert_eq!(cut.requests, [1]);
        cut.update_bounded(&c, view, |_| true, |_| false, bytes);
        cut.draw.sort_unstable();
        assert_eq!(cut.draw, [1, 2]);
    }
}

#[test]
fn reject_unusable_authored_roots() {
    let m = grid(9);
    let mut proxy = grid(2);
    for error in [f32::NAN, -1., f32::INFINITY] {
        assert!(build_graph_with_proxy(&m, cfg(), &proxy, error).is_err());
    }
    // No split, root heavier than its replacement, invalid attributes or indices.
    assert!(build_graph_with_proxy(&proxy, cfg(), &proxy, 0.).is_err());
    assert!(build_graph_with_proxy(&m, cfg(), &grid(11), 0.).is_err());
    proxy.verts[0].uv[0] = f32::NAN;
    assert!(build_graph_with_proxy(&m, cfg(), &proxy, 1.).is_err());
    proxy.verts[0].uv[0] = 0.;
    proxy.indices[0] = u32::MAX;
    assert!(build_graph_with_proxy(&m, cfg(), &proxy, 1.).is_err());
}

#[test]
fn graph_contracts_both_sides_of_internal_seams_and_keeps_mixed_cuts_closed() {
    let source = strips();
    let baseline = build_with(&source, cfg()).unwrap();
    let baseline = Catalog::parse(&baseline).unwrap().nodes[0];
    for cook in [build_graph, build_graph_compact] {
        let bytes = cook(&source, cfg()).unwrap();
        assert_eq!(bytes, cook(&source, cfg()).unwrap());
        let catalog = Catalog::parse(&bytes).unwrap();
        assert!(catalog.nodes[0].triangles < baseline.triangles);
        let meshes = (0..catalog.nodes.len())
            .map(|i| catalog.mesh(i as u32, &bytes).unwrap())
            .collect::<Vec<_>>();
        for (i, n) in catalog.nodes.iter().enumerate() {
            if n.is_leaf() {
                assert!(n.triangles <= cfg().leaf_triangles);
            } else {
                let children = n.children.map(|id| &meshes[id as usize]);
                assert_eq!(boundary(&[&meshes[i]]), boundary(&children));
                for child in n.children {
                    assert!(catalog.nodes[child as usize].error <= n.error);
                }
            }
        }
        let outline = boundary(&[&source]);
        let mut cut = Cut::default();
        for pages in [1, 3, 7, 17, 29, 53, 128] {
            cut.update(
                &catalog,
                View {
                    pages,
                    threshold: 0.,
                    eye: v(3., 4., 5.),
                    ..View::default()
                },
                |_| true,
            );
            let visible = cut
                .draw
                .iter()
                .map(|&id| &meshes[id as usize])
                .collect::<Vec<_>>();
            assert_eq!(outline, boundary(&visible));
            let mut sides = BTreeMap::<Position, u32>::new();
            for m in visible {
                for face in m.indices.as_chunks::<3>().0 {
                    let [a, b, c] = face.map(|i| m.verts[i as usize]);
                    let sign = a.tint.z;
                    assert!(simplify::uv_area(a.uv, b.uv, c.uv) * sign < 0.);
                    for x in [a, b, c] {
                        assert_eq!(x.style, a.style);
                        assert_eq!(x.tint.z, sign);
                        assert!(x.n.x * sign > 0.);
                        let strip = x.style as u32 - 32;
                        assert_eq!(x.uv[0], (x.p.x - 4. * strip as f32) * sign / 4.);
                        if x.p.x % 4. == 0. && x.p.x > 0. && x.p.x < 36. {
                            *sides.entry(x.p.array().map(f32::to_bits)).or_default() |= 1 << strip;
                        }
                    }
                }
            }
            assert!(sides.len() >= 16);
            assert!(sides.values().all(|s| s.count_ones() == 2));
            if pages == 1 {
                assert!(sides.len() < 8 * 49);
            }
        }
    }
}

#[test]
fn graph_no_weld_pins_independent_triangle_soup() {
    let grid = grid(16);
    let mut soup = Mesh::default();
    for i in grid.indices {
        soup.indices.push(soup.verts.len() as u32);
        soup.verts.push(grid.verts[i as usize]);
    }
    let count = soup.indices.len() / 3;
    for weld in [false, true] {
        let bytes = build_graph(&soup, BuildOptions { weld, ..cfg() }).unwrap();
        let root = Catalog::parse(&bytes).unwrap().nodes[0];
        assert_eq!(root.triangles as usize == count, !weld);
    }
}

#[test]
fn graph_keeps_disconnected_fans_and_ambiguous_edges_stationary() {
    let mut source = grid(28);
    let center = 14 * 29 + 14;
    let p = source.verts[center].p;
    // Two disks touch at one point. Each alone would be a contractible fan.
    let mut other = grid(10);
    let offset = source.verts.len() as u32;
    for x in &mut other.verts {
        x.p = p + x.p * 0.125;
        x.p.y += (x.p - p).len();
        x.style = 7.;
    }
    source.verts.extend(other.verts);
    source
        .indices
        .extend(other.indices.into_iter().map(|i| offset + i));
    // Add a third incident face on an interior edge of the large grid.
    let a = 4 * 29 + 8;
    let b = a + 1;
    let ends = [a, b].map(|i| source.verts[i as usize].p);
    let top = source.vertex(ends[0] + Y, X, [0., 0.], BASE);
    source.tri(a, b, top);
    let bytes = build_graph(&source, cfg()).unwrap();
    let c = Catalog::parse(&bytes).unwrap();
    let root = c.mesh(0, &bytes).unwrap();
    assert!(root.indices.len() < source.indices.len() / 2);
    assert_eq!(root.verts.iter().filter(|v| v.p == p).count(), 2);
    let incident = root
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|f| {
            let positions = f.map(|i| root.verts[i as usize].p);
            ends.iter().all(|p| positions.contains(p))
        })
        .count();
    assert_eq!(incident, 3);
}

#[test]
fn compact_precision_and_page_independence() {
    let source = grid(27);
    let bytes = build_compact(&source, cfg()).unwrap();
    assert!(bytes.len() < build_with(&source, cfg()).unwrap().len());
    let cat = Catalog::parse(&bytes).unwrap();
    let mut pos_error = 0f32;
    let mut normal_error = 0f32;
    for (i, n) in cat.nodes.iter().enumerate() {
        if !n.is_leaf() {
            continue;
        }
        let m = cat.decode(i as u32, &bytes[n.range()]).unwrap();
        for x in m.verts {
            let [u, w] = x.uv.map(|f| (27. * f).round() as usize);
            let orig = source.verts[u + w * 28];
            assert_eq!(orig.uv, x.uv);
            assert_eq!(orig.tint.array(), x.tint.array());
            pos_error = pos_error.max((orig.p - x.p).len());
            normal_error = normal_error.max((orig.n - x.n).len());
        }
    }
    assert!(pos_error < 3.0e-5, "{pos_error}");
    assert!(normal_error < 0.0022, "{normal_error}");
}

#[test]
fn queue_converges_on_a_full_nonoverlapping_cover() {
    let (_, catalog) = fixture();
    for pages in 1..=35 {
        let mut cut = Cut::default();
        let mut ready = BTreeSet::new();
        let view = View {
            eye: v(-3., 3., 1.),
            pages,
            threshold: 0.,
            triangles: 740,
            ..View::default()
        };
        cut.update(&catalog, view, |_| false);
        assert_eq!(cut.requests, [0]);
        assert!(cut.draw.is_empty());
        ready.insert(ROOT);
        for _ in 0..catalog.nodes.len() * 3 {
            cut.update(&catalog, view, |id| ready.contains(&id));
            assert!(cut.keep.len() + cut.requests.len() <= pages as usize);
            assert!(cut.triangles <= view.triangles);
            assert_eq!(
                cut.draw
                    .iter()
                    .map(|&id| catalog.nodes[id as usize].source_triangles)
                    .sum::<u32>(),
                catalog.source_triangles
            );
            let chosen = cut.draw.iter().copied().collect::<BTreeSet<_>>();
            assert_eq!(chosen.len(), cut.draw.len());
            for &id in &chosen {
                assert!(ready.contains(&id));
                let mut n = catalog.nodes[id as usize];
                while n.parent != NONE {
                    assert!(!chosen.contains(&n.parent));
                    n = catalog.nodes[n.parent as usize];
                }
            }
            let Some(&next) = cut.requests.first() else {
                break;
            };
            ready.retain(|id| cut.keep.contains(id));
            assert!(ready.insert(next));
        }
        assert!(cut.requests.is_empty(), "cache thrashing at {pages} pages");
        if pages >= 3 {
            assert!(cut.draw.len() >= 2);
        }
    }
}

#[test]
fn never_replace_parent_with_half_a_split() {
    let (_, catalog) = fixture();
    let mut cut = Cut::default();
    let view = View {
        threshold: 0.,
        pages: 3,
        ..View::default()
    };
    cut.update(&catalog, view, |id| id < 2);
    assert_eq!(cut.draw, [0]);
    assert_eq!(cut.requests, [2]);
    assert_eq!(cut.keep, [0, 1]);
    assert_eq!(cut.fallbacks, 1);
    cut.update(&catalog, view, |_| true);
    cut.draw.sort_unstable();
    assert_eq!(cut.draw, [1, 2]);
    cut.update_filtered(&catalog, view, |id| id != 1, |id| id == 1);
    assert_eq!(cut.draw, [2]);
    assert!(cut.requests.is_empty());
    assert_eq!(cut.culled, 1);
    let eye = Z * 20.;
    let f =
        Frustum::new(M4::perspective(0.9, 1.4, 0.01, 100., [0., 0.]).0 * M4::view(eye, -X, Y, -Z));
    cut.update(
        &catalog,
        View {
            frustum: Some(&f),
            ..view
        },
        |_| panic!("offscreen request"),
    );
    assert!(cut.draw.is_empty() && cut.requests.is_empty());
    assert_eq!((cut.tested, cut.culled), (1, 1));
}

#[test]
fn hysteresis_prevents_popping_on_a_threshold() {
    let (_, catalog) = fixture();
    let mut cut = Cut::default();
    let mut view = View {
        eye: Z * 22.,
        pages: 3,
        ..View::default()
    };
    let e = catalog.nodes[0].projected_error(view.eye, view.focal_px);
    assert!(e > 0.);
    for (scale, count) in [(1.04, 1), (0.99, 2), (1.04, 2), (1.2, 1), (1.04, 1)] {
        view.threshold = e * scale;
        cut.update(&catalog, view, |_| true);
        assert_eq!(cut.draw.len(), count);
    }
}

#[test]
fn weld_preserves_material_discontinuities() {
    let mut mesh = Mesh::default();
    mesh.cuboid(ZERO, ONE, BASE);
    let welded = triplanar(&mesh).unwrap();
    assert_eq!(welded.verts.len(), 8);
    assert!(welded
        .verts
        .iter()
        .all(|x| x.uv == [0.; 2] && x.n.len2() > 0.99));
    mesh.verts[0].style = 2.;
    mesh.verts[1].tint = Y;
    assert_eq!(triplanar(&mesh).unwrap().verts.len(), 10);
    let page = build(&mesh).unwrap();
    assert_eq!(Catalog::parse(&page).unwrap().nodes[0].vertices, 24);
}

#[test]
fn binary_input_is_bounded_and_checked_before_use() {
    let (bytes, cat) = fixture();
    for i in 0..HEADER_BYTES {
        assert!(Catalog::prefix_len(&bytes[..i]).is_err());
        let mut damaged = bytes.clone();
        damaged[i] ^= 1;
        assert!(Catalog::parse(&damaged).is_err());
    }
    let prefix = Catalog::prefix_len(&bytes).unwrap();
    assert!(Catalog::parse(&bytes[..prefix - 1]).is_err());
    let mut broken = bytes.clone();
    broken[prefix - 1] ^= 1;
    assert!(Catalog::parse(&broken).is_err());
    assert!(cat.mesh(0, &bytes[..prefix]).is_err());
    assert!(cat.mesh(NONE, &bytes).is_err());
    let root = &cat.nodes[0];
    let mut data = bytes[root.range()].to_vec();
    assert!(cat.decode(0, &data[1..]).is_err());
    data[8] ^= 0x40;
    assert!(cat.decode(0, &data).is_err());
}

#[test]
fn singular_and_invalid_inputs_do_not_panic() {
    assert!(build(&Mesh::default()).is_err());
    let mut lone = Mesh::default();
    lone.verts.push(Vertex::default());
    lone.tri(0, 0, 0);
    for make in [build_with, build_compact, build_graph, build_graph_compact] {
        let data = make(&lone, cfg()).unwrap();
        let cat = Catalog::parse(&data).unwrap();
        assert_eq!(cat.mesh(0, &data).unwrap().indices, [0, 0, 0]);
    }
    lone.indices[0] = 1;
    assert!(build(&lone).is_err());
    assert!(build_graph(&lone, cfg()).is_err());
    assert!(triplanar(&lone).is_err());
    lone.indices[0] = 0;
    lone.verts[0].n.x = f32::NAN;
    assert!(build(&lone).is_err());
    assert!(build_compact(&lone, cfg()).is_err());
    assert!(build_graph_compact(&lone, cfg()).is_err());
}

#[cfg(feature = "scans")]
#[test]
fn scanned_rocks_decode_at_mixed_levels() {
    for mesh in crate::mesh::formations().into_iter().step_by(3) {
        let joined = triplanar(&mesh).unwrap();
        let bytes = build_compact(&joined, BuildOptions::default()).unwrap();
        let catalog = Catalog::parse(&bytes).unwrap();
        let root = &catalog.nodes[0];
        assert!(root.triangles < catalog.source_triangles);
        let mut cut = Cut::default();
        for d in [400., 30., 2., 0.5] {
            cut.update(
                &catalog,
                View {
                    eye: root.center + Z * (root.radius * d),
                    ..View::default()
                },
                |_| true,
            );
            for &id in &cut.draw {
                catalog.mesh(id, &bytes).unwrap();
            }
        }
    }
}
#[test]
fn gpu_budget_pins_ancestors_and_all_pending_children() {
    let (_, catalog) = fixture();
    let mut cut = Cut::default();
    let view = View {
        threshold: 0.,
        ..View::default()
    };
    let bytes = |id: u32| catalog.nodes[id as usize].gpu_bytes();
    let required = bytes(0) + bytes(1) + bytes(2);
    cut.update_bounded(&catalog, view, |id| id < 2, |_| false, required - 1);
    assert_eq!(cut.keep, [0]);
    assert!(cut.requests.is_empty());
    assert_eq!(cut.working_bytes, bytes(0));
    cut.update_bounded(&catalog, view, |id| id < 2, |_| false, required);
    assert_eq!(cut.keep, [0, 1]);
    assert_eq!(cut.requests, [2]);
    assert_eq!(cut.working_bytes, required);
    cut.update_bounded(&catalog, view, |_| true, |_| false, required);
    assert_eq!(cut.draw.len(), 2);
    assert_eq!(cut.working_bytes, required);
    cut.update_bounded(&catalog, view, |_| true, |id| id == 1, bytes(0) + bytes(2));
    assert_eq!(cut.draw, [2]);
    assert_eq!(cut.working_bytes, bytes(0) + bytes(2));
    for i in 1..160u64 {
        let cap = i * 5000;
        cut.update_bounded(&catalog, view, |id| id % 7 != 4, |id| id % 17 == 9, cap);
        let cost = cut
            .keep
            .iter()
            .chain(&cut.requests)
            .map(|&id| bytes(id))
            .sum::<u64>();
        assert_eq!(cut.working_bytes, cost);
        assert!(cost <= cap.max(bytes(0)));
    }
}

mod envelope;
