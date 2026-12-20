//! Greedy endpoint contractions in disjoint one-rings. Only a closed,
//! consistently wound disk can lose its center. Open borders, UV seams,
//! material discontinuities and nonmanifold fans therefore stay pinned.
use super::NONE;
use crate::{
    math::{V3, ZERO},
    mesh::{Mesh, Vertex},
};
pub(super) const MAX_RING: usize = 48;

#[derive(Default)]
struct Ring {
    edges: Vec<[u32; 2]>,
}
impl Ring {
    /// Each incident triangle contributes the directed edge opposite the
    /// center. They must form exactly one cycle with distinct neighbors.
    fn order(&mut self, center: u32) -> bool {
        let edges = &mut self.edges;
        if !(3..=MAX_RING).contains(&edges.len()) {
            return false;
        }
        for i in 0..edges.len() {
            let next = if i == 0 { edges[0][0] } else { edges[i - 1][1] };
            if next == center || edges[..i].iter().any(|e| e[0] == next) {
                return false;
            }
            let Some(found) = edges[i..].iter().position(|e| e[0] == next) else {
                return false;
            };
            edges.swap(i, i + found);
        }
        edges.last().unwrap()[1] == edges[0][0]
    }
}

struct Candidate {
    from: u32,
    to: u32,
    score: f32,
}

pub(super) fn uv_area(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub(super) fn normal(a: V3, b: V3, c: V3) -> Option<V3> {
    let n = (b - a).cross(c - a);
    let scale = n.abs().max_component();
    if scale < 1.0e-28 || !scale.is_finite() {
        None
    } else {
        Some((n / scale).norm())
    }
}

pub(super) fn segment_sq(a: V3, b: V3, p: V3) -> f32 {
    let edge = b - a;
    let t = ((p - a).dot(edge) / edge.len2().max(1.0e-30)).clamp(0., 1.);
    (p - (a + edge * t)).len2()
}
pub(super) fn surface_sq(a: V3, b: V3, c: V3, p: V3) -> f32 {
    if let Some(n) = normal(a, b, c) {
        if n.dot((b - a).cross(p - a)) >= 0.
            && n.dot((c - b).cross(p - b)) >= 0.
            && n.dot((a - c).cross(p - c)) >= 0.
        {
            let d = n.dot(p - a);
            return d * d;
        }
    }
    segment_sq(a, b, p)
        .min(segment_sq(b, c, p))
        .min(segment_sq(c, a, p))
}

struct Neighborhood<'a> {
    verts: &'a [Vertex],
    rings: &'a [Ring],
    previous: &'a [f32],
}
impl Neighborhood<'_> {
    fn choose(&self, from: u32) -> Option<Candidate> {
        let edges = &self.rings[from as usize].edges;
        let old = &self.verts[from as usize];
        let mut normals = [ZERO; MAX_RING];
        for (i, &[a, b]) in edges.iter().enumerate() {
            let p = &self.verts[a as usize];
            if p.style != old.style {
                return None;
            }
            normals[i] = normal(old.p, p.p, self.verts[b as usize].p)?;
        }
        let planes = &normals[..edges.len()];
        let mut best = None;
        let mut best_cost = f32::INFINITY;
        for (k, &[to, _]) in edges.iter().enumerate() {
            let dst = &self.verts[to as usize];
            if old.n.dot(dst.n) < 0. {
                continue;
            }
            let d = dst.p - old.p;
            let len2 = d.len2();
            if len2 == 0. {
                continue;
            }
            let mut plane_sum = 0.;
            for n in planes {
                let distance = d.dot(*n);
                plane_sum += distance * distance;
            }
            // Plane quadrics rank shape changes. Small edge and shading
            // penalties regularize flat regions and preserve appearance.
            let shading = (old.n - dst.n).len2() * 0.02 + (old.tint - dst.tint).len2() * 0.05;
            let previous = self.previous[from as usize];
            let cost =
                plane_sum / edges.len() as f32 + len2 * (0.009 + shading) + previous * previous;
            if cost >= best_cost || !self.can_contract(from, k, planes) {
                continue;
            }
            best_cost = cost;
            best = Some(Candidate {
                from,
                to,
                score: cost,
            });
        }
        best
    }

    fn can_contract(&self, from: u32, k: usize, planes: &[V3]) -> bool {
        let src = &self.rings[from as usize].edges;
        let n = src.len();
        let [to, after] = src[k];
        let before = src[(k + n - 1) % n][0];
        let dst = &self.rings[to as usize].edges;
        if dst.len() > MAX_RING {
            return false;
        }
        // The endpoints may share only their two incident opposite
        // vertices. Detect the tetrahedron case where the opposite face
        // would duplicate the last remaining face of a three-triangle fan.
        for &[a, b] in dst {
            if n == 3 && ((a == before && b == after) || (a == after && b == before)) {
                return false;
            }
            for x in [a, b] {
                if x != from && x != before && x != after && src.iter().any(|e| e[0] == x) {
                    return false;
                }
            }
        }
        let u = &self.verts[from as usize];
        let w = &self.verts[to as usize];
        for (i, &[a, b]) in src.iter().enumerate() {
            if a == to || b == to {
                continue;
            }
            let va = &self.verts[a as usize];
            let vb = &self.verts[b as usize];
            let Some(changed) = normal(w.p, va.p, vb.p) else {
                return false;
            };
            if changed.dot(planes[i]) < 0.24 {
                return false;
            }
            let old_area = uv_area(u.uv, va.uv, vb.uv);
            if old_area != 0. {
                let new_area = uv_area(w.uv, va.uv, vb.uv);
                // Treat nearly collinear UVs as degenerate, even where float
                // cancellation leaves a tiny residual with a valid sign.
                if new_area.abs() <= old_area.abs() * 1.0e-4
                    || new_area.is_sign_negative() != old_area.is_sign_negative()
                {
                    return false;
                }
            }
        }
        true
    }
}

pub(super) fn reduce(mesh: &mut Mesh, mut target: usize) -> f32 {
    let num = mesh.verts.len();
    let mut rings = (0..num).map(|_| Ring::default()).collect::<Vec<_>>();
    let mut costs = vec![0f32; num];
    let mut dirty = vec![false; num];
    let mut collapse = vec![NONE; num];
    let mut candidates = Vec::with_capacity(num);
    let mut worst = 0f32;
    // Cap the number of disjoint contraction waves on difficult geometry.
    for wave in 0..24 {
        if mesh.indices.len() / 3 <= target {
            break;
        }
        for ring in &mut rings {
            ring.edges.clear();
        }
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            rings[a as usize].edges.push([b, c]);
            rings[b as usize].edges.push([c, a]);
            rings[c as usize].edges.push([a, b]);
        }
        candidates.clear();
        // Order every source fan before reading target fans, so the
        // iteration order of earlier candidates cannot affect validation.
        for ring_id in 0..num {
            dirty[ring_id] = !rings[ring_id].order(ring_id as u32);
        }
        if wave == 0 {
            // A disk with a B-edge boundary already needs B-2 triangles.
            // Keep an interior sample budget too, instead of flattening a
            // large terrain patch into a fan of extremely thin triangles.
            let fixed = dirty.iter().filter(|x| **x).count();
            target = target.max(fixed + target / 2);
            if mesh.indices.len() / 3 <= target {
                break;
            }
        }
        let neighborhood = Neighborhood {
            verts: &mesh.verts,
            rings: &rings,
            previous: &costs,
        };
        for (i, &skip) in dirty.iter().enumerate() {
            if !skip {
                if let Some(c) = neighborhood.choose(i as u32) {
                    candidates.push(c);
                }
            }
        }
        candidates.sort_unstable_by(|a, b| a.score.total_cmp(&b.score).then(a.from.cmp(&b.from)));
        dirty.fill(false);
        collapse.fill(NONE);
        let mut removed = 0;
        for c in &candidates {
            if dirty[c.from as usize] || dirty[c.to as usize] {
                continue;
            }
            collapse[c.from as usize] = c.to;
            // The plane metric is for ordering only. An edge contraction
            // can move far along a tangent while scarcely moving the
            // surface. Measure the discarded sample against the new fan.
            let p = mesh.verts[c.from as usize].p;
            let q = mesh.verts[c.to as usize].p;
            let length_sq = (p - q).len2();
            let mut distance = length_sq;
            for &[a, b] in &rings[c.from as usize].edges {
                if a != c.to && b != c.to {
                    distance = distance.min(surface_sq(
                        q,
                        mesh.verts[a as usize].p,
                        mesh.verts[b as usize].p,
                        p,
                    ));
                }
            }
            let error = costs[c.from as usize] + distance.max(length_sq * 0.0001).sqrt();
            costs[c.to as usize] = costs[c.to as usize].max(error);
            worst = worst.max(error);
            for u in [c.from, c.to] {
                dirty[u as usize] = true;
                for &[a, b] in &rings[u as usize].edges {
                    dirty[a as usize] = true;
                    dirty[b as usize] = true;
                }
            }
            removed += 2;
            if mesh.indices.len() / 3 <= target + removed {
                break;
            }
        }
        if removed == 0 {
            break;
        }
        let old = mesh.indices.len();
        let mut kept = 0;
        for i in (0..old).step_by(3) {
            let ids = [mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]];
            let next = ids.map(|j| match collapse[j as usize] {
                NONE => j,
                x => x,
            });
            if ids != next && (next[0] == next[1] || next[1] == next[2] || next[2] == next[0]) {
                continue;
            }
            mesh.indices[kept..kept + 3].copy_from_slice(&next);
            kept += 3;
        }
        debug_assert_eq!(old - kept, removed * 3);
        mesh.indices.truncate(kept);
    }
    worst
}
