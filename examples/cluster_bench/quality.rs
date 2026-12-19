//! Independent, offline quality checks. These are deliberately outside the
//! runtime. Check every LOD interface and compare decoded triangles against
//! the original input in both directions. No renderer or GPU is involved.
use schwartz::{
    cluster::{Catalog, Cut, View},
    math::{ONE, V3, Y, Z},
    mesh::{Mesh, Vertex},
};
use std::collections::HashMap;
use std::time::Instant;

type Key = [u32; 12];
fn key(x: &Vertex) -> Key {
    [
        x.p.x, x.p.y, x.p.z, x.n.x, x.n.y, x.n.z, x.uv[0], x.uv[1], x.tint.x, x.tint.y, x.tint.z,
        x.style,
    ]
    .map(f32::to_bits)
}
fn net_edges(m: &Mesh, map: &mut HashMap<(Key, Key), i32>, sign: i32) {
    for f in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = f.map(|i| key(&m.verts[i as usize]));
        for (u, w) in [(a, b), (b, c), (c, a)] {
            if u != w {
                *map.entry((u.min(w), u.max(w))).or_default() += if u < w { sign } else { -sign };
            }
        }
    }
}
fn check_borders(catalog: &Catalog, blob: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let mut edges = HashMap::new();
    let mut checks = 0;
    for (i, n) in catalog.nodes.iter().enumerate() {
        if n.is_leaf() {
            continue;
        }
        edges.clear();
        net_edges(&catalog.mesh(i as u32, blob)?, &mut edges, 1);
        for id in n.children {
            net_edges(&catalog.mesh(id, blob)?, &mut edges, -1);
        }
        if edges.values().any(|v| *v != 0) {
            return Err(format!("Page {i} and its replacement disagree at their boundary").into());
        }
        checks += 1;
    }
    println!(
        "Passed {checks} complete parent/replacement boundary checks including vertex attributes"
    );
    Ok(())
}

type Face = [V3; 3];
fn append(m: &Mesh, faces: &mut Vec<Face>) {
    faces.extend(
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| m.verts[i as usize].p)),
    );
}
fn centroid([a, b, c]: Face) -> V3 {
    (a + b + c) * (1. / 3.)
}

/// Split the nearest-surface search by spatial extent. Every triangle
/// belongs to exactly one leaf and the bounding boxes prune empty regions.
#[derive(Clone, Copy, Default)]
struct Group {
    lo: V3,
    hi: V3,
    child: usize,
    start: usize,
    end: usize,
}
impl Group {
    fn lower_bound(&self, p: V3) -> f32 {
        ((self.lo - p).max(p - self.hi).max(V3::default())).len2()
    }
}
struct Index {
    faces: Vec<Face>,
    groups: Vec<Group>,
}
impl Index {
    fn new(faces: Vec<Face>) -> Self {
        let mut b = Self {
            faces,
            groups: vec![Group::default()],
        };
        b.split(0, 0, b.faces.len());
        b
    }
    fn split(&mut self, group: usize, start: usize, end: usize) {
        let mut lo = ONE * f32::INFINITY;
        let mut hi = -lo;
        for f in &self.faces[start..end] {
            for &p in f {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let mut item = Group {
            lo,
            hi,
            start,
            end,
            child: 0,
        };
        if end - start > 8 {
            let span = hi - lo;
            let axis = if span.x >= span.y && span.x >= span.z {
                0
            } else if span.y >= span.z {
                1
            } else {
                2
            };
            let mid = (start + end) / 2;
            self.faces[start..end].select_nth_unstable_by(mid - start, |a, b| {
                centroid(*a).array()[axis].total_cmp(&centroid(*b).array()[axis])
            });
            item.child = self.groups.len();
            self.groups.extend([Group::default(); 2]);
            self.split(item.child, start, mid);
            self.split(item.child + 1, mid, end);
        }
        self.groups[group] = item;
    }
    fn closest(&self, id: usize, p: V3, mut best: f32) -> f32 {
        let item = self.groups[id];
        if item.child == 0 {
            for &tri in &self.faces[item.start..item.end] {
                best = best.min(distance_sq(p, tri));
            }
        } else {
            let a = item.child;
            let b = item.child + 1;
            let da = self.groups[a].lower_bound(p);
            let db = self.groups[b].lower_bound(p);
            let (first, second) = if da <= db {
                ((a, da), (b, db))
            } else {
                ((b, db), (a, da))
            };
            if first.1 < best {
                best = self.closest(first.0, p, best);
            }
            if second.1 < best {
                best = self.closest(second.0, p, best);
            }
        }
        best
    }
}
fn edge_sq(p: V3, a: V3, b: V3) -> f32 {
    let ab = b - a;
    let d = (p - a).dot(ab) / ab.len2().max(1.0e-30);
    ((p - a) - ab * d.clamp(0., 1.)).len2()
}
fn distance_sq(p: V3, [a, b, c]: Face) -> f32 {
    let n = (b - a).cross(c - a);
    let nn = n.len2();
    if nn > 1.0e-30
        && (b - a).cross(p - a).dot(n) >= 0.
        && (c - b).cross(p - b).dot(n) >= 0.
        && (a - c).cross(p - c).dot(n) >= 0.
    {
        let d = (p - a).dot(n);
        return (d / nn.sqrt()).powi(2);
    }
    edge_sq(p, a, b).min(edge_sq(p, b, c)).min(edge_sq(p, c, a))
}

#[derive(Default)]
struct Errors {
    distances: Vec<f32>,
    sum: f64,
    peak: f32,
    peak_px: f32,
}
impl Errors {
    fn record(&mut self, source: &Index, target: &Index, eye: V3, full: bool) {
        let stride = if full {
            1
        } else {
            source.faces.len().div_ceil(8192)
        };
        for &face in source.faces.iter().step_by(stride) {
            for p in [face[0], face[1], face[2], centroid(face)] {
                let d = target.closest(0, p, f32::INFINITY).sqrt();
                assert!(d.is_finite());
                self.sum += f64::from(d);
                self.distances.push(d);
                self.peak = self.peak.max(d);
                self.peak_px = self.peak_px.max(d * 720. / (p - eye).len().max(1.0e-6));
            }
        }
    }
    fn print(mut self, label: &str, count: usize) {
        let size = self.distances.len();
        let p95 = self
            .distances
            .select_nth_unstable_by(size * 95 / 100, f32::total_cmp)
            .1;
        println!(
            "{label:9} {count:8} {size:10}  {:11.7} {p95:11.7} {:11.7} {:8.4}",
            self.sum / size as f64,
            self.peak,
            self.peak_px
        );
    }
}

pub(super) fn check(
    source: &Mesh,
    catalog: &Catalog,
    bytes: &[u8],
    full: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    check_borders(catalog, bytes)?;
    let mut faces = Vec::with_capacity(source.indices.len() / 3);
    append(source, &mut faces);
    let original = Index::new(faces);
    println!("Nearest-surface errors for sampled corners and centroids, both directions, in mesh units and angular pixel estimates");
    println!("Cut       Triangles    Samples         Mean         P95         Max   Max px");
    let mut cut = Cut::default();
    let root = &catalog.nodes[0];
    for (label, d) in [
        ("root", 4.),
        ("4R", 4.),
        ("2R", 2.),
        ("1R", 1.),
        ("leaves", 1.),
    ] {
        let eye = root.center + Z * (root.radius * d) + Y * (root.radius * 0.05);
        cut.update(
            catalog,
            View {
                eye,
                focal_px: 720.,
                threshold: 2.,
                pages: 512,
                triangles: 120_000,
                frustum: None,
            },
            |_| true,
        );
        let mut pages = Vec::new();
        if label == "leaves" {
            pages.extend(
                catalog
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.is_leaf())
                    .map(|(i, _)| i as u32),
            );
        } else if label == "root" {
            pages.push(0);
        } else {
            pages.extend(&cut.draw);
        }
        let mut faces = Vec::new();
        for id in pages {
            append(&catalog.mesh(id, bytes)?, &mut faces);
        }
        let actual = Index::new(faces);
        let mut errors = Errors::default();
        errors.record(&original, &actual, eye, full);
        errors.record(&actual, &original, eye, full);
        errors.print(label, actual.faces.len());
    }
    println!("Quality audit {:.2} s", start.elapsed().as_secs_f64());
    Ok(())
}
