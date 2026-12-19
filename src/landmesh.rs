//! Adaptive height-field triangulation. We split the longest edge of a
//! right triangle. Both halves of a diamond consult the same midpoint error,
//! so decimation cannot introduce T-junctions. Every patch retains its full
//! perimeter. The collision mesh always stays at the original resolution.
use crate::gpu::{self, Draw};
use crate::math::*;
use crate::mesh::*;
use crate::terrain::{Ground, PATCH, TILES, VOID};
use crate::visibility::View;

const FIRST: usize = 1100;
const SIDE: usize = PATCH + 1;
const COUNT: usize = SIDE * SIDE;
const LEVELS: usize = 4;
const LAST: usize = COUNT - 1;
const SPLITS: usize = 2 * PATCH.ilog2() as usize;

#[derive(Clone, Copy, Default)]
struct Span {
    offset: u32,
    count: u32,
}
#[derive(Clone, Copy, Default)]
struct Patch {
    center: V3,
    extent: V3,
    scale: f32,
    ranges: [Span; LEVELS],
}
struct Row {
    pieces: [Patch; TILES],
    active: bool,
}
impl Default for Row {
    fn default() -> Self {
        Self {
            pieces: [Patch::default(); TILES],
            active: false,
        }
    }
}
#[derive(Default)]
pub struct Landscape {
    rows: [Row; TILES],
}

/// Each stored edge has two endpoints and an opposite corner. Traverse
/// level by level from the leaves upwards so all four children of a
/// diamond have contributed before either parent makes its decision.
struct Topology {
    edges: Vec<[usize; 3]>,
}
impl Topology {
    fn new() -> Self {
        let mut edges = vec![[0, LAST, PATCH * SIDE], [LAST, 0, PATCH]];
        let mut start = 0;
        for _ in 1..SPLITS {
            let end = edges.len();
            for i in start..end {
                let [a, b, c] = edges[i];
                let mid = (a + b) / 2;
                edges.push([c, a, mid]);
                edges.push([b, c, mid]);
            }
            start = end;
        }
        Self { edges }
    }
    fn errors(&self, verts: &[Vertex]) -> [f32; COUNT] {
        let mut scores = [0.0f32; COUNT];
        for (i, &[a, b, c]) in self.edges.iter().enumerate().rev() {
            let mid = (a + b) / 2;
            let (x, y) = (mid % SIDE, mid / SIDE);
            if x == 0 || x == PATCH || y == 0 || y == PATCH {
                scores[mid] = f32::INFINITY;
                continue;
            }
            let d = verts[b].p - verts[a].p;
            let delta = verts[mid].p - verts[a].p;
            // Unequally spaced grid samples need a true distance to the
            // chord. A height-only midpoint comparison distorts ridgelines.
            let error = delta.cross(d).len2() / d.len2().max(1.0e-9);
            let mut score = error.max(scores[mid]);
            if i < self.edges.len() / 2 - 1 {
                score = score.max(scores[(a + c) / 2]).max(scores[(b + c) / 2]);
            }
            scores[mid] = score;
        }
        scores
    }
}
fn emit(indices: &mut Vec<u32>, base: u32, errors: &[f32; COUNT], limit: f32) {
    fn split(
        out: &mut Vec<u32>,
        base: u32,
        errors: &[f32; COUNT],
        limit: f32,
        [a, b, c]: [usize; 3],
        depth: usize,
    ) {
        let mid = (a + b) / 2;
        if depth != 0 && errors[mid] > limit {
            split(out, base, errors, limit, [c, a, mid], depth - 1);
            split(out, base, errors, limit, [b, c, mid], depth - 1);
        } else {
            out.extend_from_slice(&[base + a as u32, base + c as u32, base + b as u32]);
        }
    }
    split(
        indices,
        base,
        errors,
        limit,
        [0, LAST, PATCH * SIDE],
        SPLITS,
    );
    split(indices, base, errors, limit, [LAST, 0, PATCH], SPLITS);
}
impl Landscape {
    pub fn update(&mut self, ground: &mut Ground) {
        if !ground.dirty.iter().any(|&v| v) {
            return;
        }
        if ground.kind == VOID {
            for (i, row) in self.rows.iter_mut().enumerate() {
                if row.active {
                    gpu::release((FIRST + i) as u32);
                    row.active = false;
                }
            }
            ground.dirty.fill(false);
            return;
        }
        let flat = ground.is_flat();
        let topology = (!flat).then(Topology::new);
        let mut mesh = if flat {
            Mesh::empty(TILES * 4, TILES * 6)
        } else {
            Mesh::empty(TILES * COUNT, TILES * PATCH * PATCH * 6 * 3)
        };
        let mut errors = vec![[0.; COUNT]; if flat { 0 } else { TILES }];
        for (i, row) in self.rows.iter_mut().enumerate() {
            let dirty = &ground.dirty[i * TILES..(i + 1) * TILES];
            if !dirty.iter().any(|&v| v) {
                continue;
            }
            let id = (FIRST + i) as u32;
            mesh.verts.clear();
            mesh.indices.clear();
            for (j, piece) in row.pieces.iter_mut().enumerate() {
                let tile = i * TILES + j;
                if let Some(topology) = &topology {
                    let patch = ground.patch(tile);
                    (piece.center, piece.extent) = patch.bounds();
                    errors[j] = topology.errors(&patch.verts);
                    mesh.verts.extend_from_slice(&patch.verts);
                } else {
                    let corners = ground.stage_corners(tile);
                    piece.center = (corners[0].p + corners[2].p) * 0.5;
                    piece.extent = (corners[2].p - corners[0].p) * 0.5;
                    mesh.verts.extend_from_slice(&corners);
                }
                piece.scale = piece.center.horiz().len().clamp(16., 1600.);
            }
            // Store equal detail levels contiguously for multi-patch draws.
            for level in 0..LEVELS {
                for (j, piece) in row.pieces.iter_mut().enumerate() {
                    if flat && level > 0 {
                        piece.ranges[level] = piece.ranges[0];
                        continue;
                    }
                    let first = mesh.indices.len() as u32;
                    if flat {
                        let k = 4 * j as u32;
                        mesh.quad(k, k + 1, k + 2, k + 3);
                    } else {
                        let tolerance = [0., 0.00165, 0.0058, 0.021][level] * piece.scale;
                        let base = (j * COUNT) as u32;
                        if level == 0 {
                            // Exactly the same diagonal used by Ground::sample.
                            for z in 0..PATCH as u32 {
                                for x in 0..PATCH as u32 {
                                    let k = base + z * SIDE as u32 + x;
                                    let b = k + SIDE as u32;
                                    mesh.quad(k, b, b + 1, k + 1);
                                }
                            }
                        } else {
                            emit(&mut mesh.indices, base, &errors[j], tolerance * tolerance);
                        }
                    }
                    piece.ranges[level] = Span {
                        offset: first,
                        count: mesh.indices.len() as u32 - first,
                    };
                }
            }
            gpu::mesh(id, &mesh);
            row.active = true;
        }
        ground.dirty.fill(false);
    }
    pub fn collect(&self, f: &Frustum, view: View, eye: V3, q: u32, draws: &mut Vec<Draw>) -> u32 {
        let mut triangles = 0;
        for (i, row) in self.rows.iter().enumerate() {
            if !row.active {
                continue;
            }
            let id = (FIRST + i) as u32;
            for p in &row.pieces {
                if !f.box_visible(p.center, p.extent) {
                    continue;
                }
                let dist = ((p.center - eye).abs() - p.extent).max(ZERO).len();
                let ratio = dist / p.scale;
                let tier = match view {
                    View::Primary => {
                        let bias = [2.5, 1.45, 1., 0.6][q as usize];
                        if dist * bias < 16. || ratio * bias < 0.24 {
                            0
                        } else if ratio * bias < 1.46 {
                            1
                        } else if ratio * bias < 4.2 {
                            2
                        } else {
                            3
                        }
                    }
                    View::SunNear => {
                        if dist < 21. {
                            1
                        } else {
                            2
                        }
                    }
                    View::SunFar => 3,
                    View::MovingShadow => continue,
                    #[cfg(feature = "probes")]
                    View::Probe => 3,
                    View::Reflection => {
                        if dist < 20. || q == 3 {
                            1
                        } else if dist < 66. {
                            2
                        } else {
                            3
                        }
                    }
                };
                let Span { offset, count } = p.ranges[tier];
                triangles += count / 3;
                if let Some(last) = draws.last_mut() {
                    if last.geometry == id && last.offset + last.indices == offset {
                        last.indices += count;
                        continue;
                    }
                }
                draws.push(Draw {
                    geometry: id,
                    offset,
                    first: 0,
                    indices: count,
                    count: 1,
                });
            }
        }
        triangles
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn adaptive_mesh_keeps_seams_closed() {
        let mut patch = Ground::new(crate::terrain::STAGE, 12).patch(0);
        for (idx, v) in patch.verts.iter_mut().enumerate() {
            v.p = crate::math::v(
                (idx % SIDE) as f32,
                ((idx * 29 % 103) as f32).sin(),
                (idx / SIDE) as f32,
            );
        }
        let e = Topology::new().errors(&patch.verts);
        for limit in [0., 0.01, 0.25, 4.] {
            let mut indices = vec![];
            emit(&mut indices, 0, &e, limit);
            let mut edges = BTreeMap::new();
            let mut area = 0.;
            for tri in indices.as_chunks::<3>().0 {
                let a = patch.verts[tri[0] as usize].p;
                let b = patch.verts[tri[1] as usize].p;
                let c = patch.verts[tri[2] as usize].p;
                let signed = (b - a).cross(c - a).y;
                assert!(signed > 0.);
                area += 0.5 * signed;
                for i in 0..3 {
                    let (x, y) = (tri[i], tri[(i + 1) % 3]);
                    *edges.entry((x.min(y), x.max(y))).or_insert(0) += 1;
                }
            }
            assert_eq!(area, PATCH.pow(2) as f32);
            assert_eq!(edges.values().filter(|&&v| v == 1).count(), PATCH * 4);
            for (&(a, b), &count) in &edges {
                assert!(count == 1 || count == 2);
                if count == 1 {
                    assert!(b - a == 1 || b - a == SIDE as u32);
                }
            }
        }
    }
}
