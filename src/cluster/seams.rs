//! Endpoint contractions on a position graph with separate attribute
//! indices on each side of a seam. No replacement vertex is synthesized.
use super::{
    bounded,
    simplify::{normal, segment_sq, surface_sq, uv_area, MAX_RING},
    Mesh, NONE,
};
use crate::{
    math::{V3, ZERO},
    mesh::Vertex,
};

#[derive(Clone, Copy)]
struct Wedge {
    face: u32,
    center: u32,
    a: u32,
    b: u32,
}

#[derive(Default)]
struct Fan {
    faces: Vec<Wedge>,
    seams: [usize; 2],
}

impl Fan {
    // A geometrically closed one-ring is necessary but not sufficient.
    // Pin seam endpoints and junctions. A chart that ends with a single
    // wedge needs an additional check when choosing its replacement.
    fn order(&mut self, point: &[u32], center: u32) -> bool {
        let f = &mut self.faces;
        let n = f.len();
        if !(3..=MAX_RING).contains(&n) {
            return false;
        }
        for i in 0..n {
            let from = point[if i == 0 { f[0].a } else { f[i - 1].b } as usize];
            if from == center || f[..i].iter().any(|e| point[e.a as usize] == from) {
                return false;
            }
            let Some(j) = f[i..].iter().position(|e| point[e.a as usize] == from) else {
                return false;
            };
            f.swap(i, i + j);
        }
        if point[f[n - 1].b as usize] != point[f[0].a as usize] {
            return false;
        }
        self.seams = [n; 2];
        let mut count = 0;
        for i in 0..n {
            let prev = f[(i + n - 1) % n];
            let across = prev.center != f[i].center;
            if !across && prev.b != f[i].a {
                return false;
            }
            if across {
                if count == 2 {
                    return false;
                }
                self.seams[count] = i;
                count += 1;
            }
        }
        count == 0 || count == 2
    }
}

struct Candidate {
    from: u32,
    to: u32,
    maps: [[u32; 2]; 2],
    cost: f32,
    error: f32,
}

struct Neighborhood<'a> {
    verts: &'a [Vertex],
    fans: &'a [Fan],
    point: &'a [u32],
    previous: &'a [f32],
    original: &'a [bounded::Lineage],
}

impl Neighborhood<'_> {
    fn choose(&self, from: u32) -> Option<Candidate> {
        let fan = &self.fans[from as usize];
        let n = fan.faces.len();
        let paired = fan.seams[0] != n;
        let p = self.verts[from as usize].p;
        let strict = !self.original.is_empty();
        let mut ring = [ZERO; MAX_RING];
        let mut axis = ZERO;
        let mut inherited = 0.0f32;
        let mut planes = [ZERO; MAX_RING];
        for (i, e) in fan.faces.iter().enumerate() {
            let u = &self.verts[e.center as usize];
            let v = &self.verts[e.a as usize];
            let w = &self.verts[e.b as usize];
            if u.style != v.style || u.style != w.style {
                return None;
            }
            planes[i] = normal(p, v.p, w.p)?;
            if strict {
                ring[i] = v.p;
                axis += planes[i];
                // Each new face inherits the whole changed fan's maximum.
                inherited = inherited.max(self.original[e.face as usize].error);
            }
        }
        let planes = &planes[..n];
        let mut best = None;
        let mut threshold = f32::INFINITY;
        for (k, edge) in fan.faces.iter().enumerate() {
            if paired && !fan.seams.contains(&k) {
                continue;
            }
            let before = fan.faces[(k + n - 1) % n];
            let maps = [[edge.center, edge.a], [before.center, before.b]];
            let to = self.point[edge.a as usize];
            let q = self.verts[to as usize].p;
            let d = q - p;
            let length = d.len2();
            if length == 0. {
                continue;
            }
            let mut shading = 0f32;
            for &[a, b] in &maps {
                let u = self.verts[a as usize];
                let v = self.verts[b as usize];
                if u.style != v.style || u.n.dot(v.n) < 0. {
                    shading = f32::INFINITY;
                    break;
                }
                shading = shading
                    .max((u.n - v.n).len2() * 0.014 + (u.tint - v.tint).len2().min(2.) * 0.01);
            }
            let mut plane_sum = 0.;
            for &normal in planes {
                plane_sum += d.dot(normal).powi(2);
            }
            let previous = self.previous[from as usize];
            let mut cost = plane_sum / n as f32 + length * (0.006 + shading);
            let mut seam_error = 0.;
            if paired {
                let opposite = if k == fan.seams[0] {
                    fan.seams[1]
                } else {
                    fan.seams[0]
                };
                let r = self.verts[fan.faces[opposite].a as usize].p;
                if strict {
                    let a = &self.verts[edge.center as usize];
                    let b = &self.verts[before.center as usize];
                    // Rigid UV charts on one material can simplify in
                    // pairs. A material transition, sharp crease or
                    // mirrored tangent stays on its original segment.
                    if (a.style != b.style
                        || a.n.dot(b.n) < 0.80
                        || a.tint.z.is_sign_negative() != b.tint.z.is_sign_negative())
                        && !bounded::straight(p, q, r)
                    {
                        continue;
                    }
                    seam_error = bounded::segment_error(p, q, r);
                }
                // Never erase the last discontinuity along a chart edge.
                if edge.a == before.b
                    && fan.faces[opposite].a == fan.faces[(opposite + n - 1) % n].b
                {
                    continue;
                }
                cost += segment_sq(q, r, p) * 0.08;
            }
            if cost >= threshold {
                continue;
            }
            let mut contraction = Candidate {
                from,
                to,
                maps,
                cost,
                error: 0.,
            };
            if !self.valid(&contraction, planes, k) {
                continue;
            }
            contraction.error = if strict {
                let bound = bounded::fan_error(p, q, &ring[..n], axis).max(seam_error);
                bounded::up(f64::from(inherited) + f64::from(bound))
            } else {
                let mut distance = length;
                for e in &fan.faces {
                    if self.point[e.a as usize] != to && self.point[e.b as usize] != to {
                        distance = distance.min(surface_sq(
                            q,
                            self.verts[e.a as usize].p,
                            self.verts[e.b as usize].p,
                            p,
                        ));
                    }
                }
                previous + distance.max(length * 0.0001).sqrt()
            };
            // Rank local projected damage. Do not penalize unaffected faces
            // merely because a neighboring fan has a large inherited bound.
            let delta = if strict {
                contraction.error - inherited
            } else {
                contraction.error
            };
            contraction.cost += delta * delta;
            if contraction.cost >= threshold {
                continue;
            }
            threshold = contraction.cost;
            best = Some(contraction);
        }
        best
    }

    fn valid(&self, c: &Candidate, planes: &[V3], k: usize) -> bool {
        let src = &self.fans[c.from as usize].faces;
        let dst = &self.fans[c.to as usize].faces;
        if dst.len() > MAX_RING {
            return false;
        }
        let n = src.len();
        let before = self.point[src[(k + n - 1) % n].a as usize];
        let after = self.point[src[k].b as usize];
        // A one-triangle tip can disappear only when its opposite edge
        // already has a second triangle with the *same* chart attributes.
        // Otherwise removing it erases an island or changes an exterior.
        if c.maps[0][0] != c.maps[1][0] {
            let a = src[k];
            let b = src[(k + n - 1) % n];
            if a.center != src[(k + 1) % n].center
                && !dst.iter().any(|e| e.center == a.a && e.b == a.b)
            {
                return false;
            }
            if b.center != src[(k + n - 2) % n].center
                && !dst.iter().any(|e| e.center == b.b && e.a == b.a)
            {
                return false;
            }
        }
        // Link condition in position space, including across chart splits.
        for e in dst {
            let a = self.point[e.a as usize];
            let b = self.point[e.b as usize];
            if n == 3 && ((a == before && b == after) || (a == after && b == before)) {
                return false;
            }
            for point in [a, b] {
                if point != c.from
                    && point != before
                    && point != after
                    && src.iter().any(|v| self.point[v.a as usize] == point)
                {
                    return false;
                }
            }
        }
        for (i, e) in src.iter().enumerate() {
            if self.point[e.a as usize] == c.to || self.point[e.b as usize] == c.to {
                continue;
            }
            let variant = usize::from(e.center != c.maps[0][0]);
            let [old, new] = c.maps[variant];
            if old != e.center {
                return false;
            }
            let u = &self.verts[old as usize];
            let w = &self.verts[new as usize];
            let a = &self.verts[e.a as usize];
            let b = &self.verts[e.b as usize];
            let Some(changed) = normal(w.p, a.p, b.p) else {
                return false;
            };
            if changed.dot(planes[i]) < 0.24
                || (!self.original.is_empty()
                    && changed.dot(self.original[e.face as usize].normal) <= 0.)
            {
                return false;
            }
            let old_area = uv_area(u.uv, a.uv, b.uv);
            if old_area != 0. {
                let new_area = uv_area(w.uv, a.uv, b.uv);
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

pub(super) fn reduce(
    mesh: &mut Mesh,
    point: &[u32],
    locked: &[bool],
    previous: &mut [f32],
    mut target: usize,
    original: &mut Vec<bounded::Lineage>,
) -> f32 {
    let n = mesh.verts.len();
    let mut fans = (0..n).map(|_| Fan::default()).collect::<Vec<_>>();
    let mut blocked = vec![false; n];
    let mut remap = vec![NONE; n];
    let mut candidates = Vec::new();
    let mut worst = 0f32;
    for wave in 0..24 {
        let faces = mesh.indices.len() / 3;
        if faces <= target {
            break;
        }
        for fan in &mut fans {
            fan.faces.clear();
        }
        for (face, &[a, b, c]) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            for [center, a, b] in [[a, b, c], [b, c, a], [c, a, b]] {
                fans[point[center as usize] as usize].faces.push(Wedge {
                    face: face as u32,
                    center,
                    a,
                    b,
                });
            }
        }
        let mut fixed = 0;
        for (i, fan) in fans.iter_mut().enumerate() {
            blocked[i] = locked[i] || !fan.order(point, i as u32);
            fixed += usize::from(blocked[i] && !fan.faces.is_empty());
        }
        if wave == 0 {
            // Preserve a full interior sample budget alongside the fixed
            // chart/exterior vertices in the bounded quality profile.
            target = if original.is_empty() {
                target.max(fixed + 3 * target / 4)
            } else {
                fixed + target
            };
            if faces <= target {
                break;
            }
        }
        candidates.clear();
        let neighborhood = Neighborhood {
            verts: &mesh.verts,
            fans: &fans,
            point,
            previous,
            original,
        };
        for (i, &skip) in blocked.iter().enumerate() {
            if !skip {
                if let Some(c) = neighborhood.choose(i as u32) {
                    candidates.push(c);
                }
            }
        }
        candidates.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost).then(a.from.cmp(&b.from)));
        blocked.fill(false);
        remap.fill(NONE);
        let mut removed = 0;
        for c in &candidates {
            if blocked[c.from as usize] || blocked[c.to as usize] {
                continue;
            }
            for [old, new] in c.maps {
                remap[old as usize] = new;
            }
            if !original.is_empty() {
                for edge in &fans[c.from as usize].faces {
                    original[edge.face as usize].error = c.error;
                }
            }
            previous[c.to as usize] = previous[c.to as usize].max(c.error);
            worst = worst.max(c.error);
            for center in [c.from, c.to] {
                blocked[center as usize] = true;
                for e in &fans[center as usize].faces {
                    blocked[point[e.a as usize] as usize] = true;
                    blocked[point[e.b as usize] as usize] = true;
                }
            }
            removed += 2;
            if faces <= target + removed {
                break;
            }
        }
        if removed == 0 {
            break;
        }
        let mut kept = 0;
        for i in (0..mesh.indices.len()).step_by(3) {
            let face = [mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]];
            let next = face.map(|id| match remap[id as usize] {
                NONE => id,
                x => x,
            });
            if next != face && (next[0] == next[1] || next[1] == next[2] || next[0] == next[2]) {
                continue;
            }
            if !original.is_empty() {
                original[kept / 3] = original[i / 3];
            }
            mesh.indices[kept..kept + 3].copy_from_slice(&next);
            kept += 3;
        }
        debug_assert_eq!(kept, (faces - removed) * 3);
        mesh.indices.truncate(kept);
        original.truncate(kept / 3);
    }
    worst
}
