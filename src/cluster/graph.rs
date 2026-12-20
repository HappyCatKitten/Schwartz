//! A weighted dual graph of the input triangles. Each half edge can have
//! one opposite. Ambiguous edges and disconnected fans are kept stationary.
//! Only the offline graph builder allocates these tables.
use super::{
    builder::{split_axis, Face},
    seams, Mesh, NONE,
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Edge {
    lo: u32,
    hi: u32,
    corner: u32,
}

pub(super) struct Graph {
    position: Vec<u32>,
    pinned: Vec<bool>,
    residual: Vec<f32>,
    // At most 2^24 faces. The low byte stores the edge's cut cost.
    links: Vec<[u32; 3]>,
    side: Vec<u8>,
    local: Vec<u32>,
}

fn next(i: u32) -> u32 {
    if i % 3 == 2 {
        i - 2
    } else {
        i + 1
    }
}

impl Graph {
    pub fn new(mesh: &Mesh, faces: &[Face], weld: bool) -> Self {
        // Coincident attribute variants share topology only, never samples.
        // Build these IDs from input positions even with the compact codec.
        let mut position = (0..mesh.verts.len() as u32).collect::<Vec<_>>();
        if weld {
            let mut ids = HashMap::with_capacity(position.len());
            for (id, x) in position.iter_mut().zip(&mesh.verts) {
                let key = x.p.array().map(|n| if n == 0. { 0 } else { n.to_bits() });
                *id = *ids.entry(key).or_insert(*id);
            }
        }
        let vertex = |i: u32| faces[(i / 3) as usize].corners[(i % 3) as usize];
        let point = |i| position[vertex(i) as usize];
        let corners = (faces.len() * 3) as u32;
        let mut edges = Vec::with_capacity(corners as usize);
        for corner in 0..corners {
            let a = point(corner);
            let b = point(next(corner));
            edges.push(Edge {
                lo: a.min(b),
                hi: a.max(b),
                corner,
            });
        }
        edges.sort_unstable_by_key(|e| (e.lo, e.hi));
        let mut pinned = vec![false; position.len()];
        let mut around = vec![NONE; corners as usize];
        let mut links = vec![[NONE; 3]; faces.len()];
        let normal = |corner: u32| {
            let [a, b, c] = faces[(corner / 3) as usize]
                .corners
                .map(|v| mesh.verts[v as usize].p);
            (b - a).cross(c - a).norm()
        };
        for group in edges.chunk_by(|a, b| a.lo == b.lo && a.hi == b.hi) {
            let e = group[0];
            if group.len() != 2
                || e.lo == e.hi
                || point(e.corner) == point(group[1].corner)
                || e.corner / 3 == group[1].corner / 3
            {
                pinned[e.lo as usize] = true;
                pinned[e.hi as usize] = true;
                continue;
            }
            let a = e.corner;
            let b = group[1].corner;
            let seam = vertex(a) != vertex(next(b)) || vertex(b) != vertex(next(a));
            let smooth = normal(a).dot(normal(b)).clamp(0., 1.);
            // Cutting a geometric crease or a pre-existing chart boundary
            // costs less than opening a new edge across a smooth chart.
            let weight = if seam { 2 } else { 6 + (smooth * 10.) as u32 };
            for (i, j) in [(a, b), (b, a)] {
                links[(i / 3) as usize][(i % 3) as usize] = ((j / 3) << 8) | weight;
                around[i as usize] = next(j);
            }
        }
        drop(edges);
        // Several otherwise closed sheets may meet at just one point. No
        // subtree may independently move that point out of another sheet.
        let mut seen = vec![false; position.len()];
        for corner in 0..corners {
            let p = point(corner) as usize;
            if pinned[p] || around[corner as usize] == NONE {
                continue;
            }
            if seen[p] {
                pinned[p] = true;
                continue;
            }
            seen[p] = true;
            let mut i = corner;
            while i != NONE {
                i = std::mem::replace(&mut around[i as usize], NONE);
            }
        }
        Self {
            local: vec![NONE; position.len()],
            residual: vec![0.; position.len()],
            position,
            pinned,
            links,
            side: vec![2; faces.len()],
        }
    }

    // The change in retained graph weight if a face changes sides.
    fn gain(&self, face: u32) -> i32 {
        let own = self.side[face as usize];
        let mut result = 0;
        for link in self.links[face as usize] {
            if link == NONE {
                continue;
            }
            let other = self.side[(link >> 8) as usize];
            if other == 2 {
                continue;
            }
            let weight = (link & 255) as i32;
            result += if own == other { -weight } else { weight };
        }
        result
    }

    pub fn split<'a>(
        &mut self,
        faces: &'a mut [Face],
        limit: usize,
    ) -> (&'a mut [Face], &'a mut [Face]) {
        let axis = split_axis(faces);
        let cmp = |a: &Face, b: &Face| {
            a.centroid.array()[axis]
                .total_cmp(&b.centroid.array()[axis])
                .then(a.ordinal.cmp(&b.ordinal))
        };
        let n = faces.len();
        let mid = n / 2;
        // A balanced spatial seed preserves locality and the original upper
        // bound on the number of pages, even on disconnected islands.
        let cap = n.div_ceil(limit).next_power_of_two() / 2 * limit;
        let slack = (n / 12).min(cap - n.div_ceil(2));
        let lo = mid - slack;
        let hi = mid + slack;
        faces.select_nth_unstable_by(lo, cmp);
        faces[lo..].select_nth_unstable_by(hi - lo, cmp);
        faces[lo..hi].sort_unstable_by(cmp);
        for (i, f) in faces.iter().enumerate() {
            self.side[f.ordinal as usize] = u8::from(i >= lo);
        }
        // Sweep across the central strip. Only edges incident to the moved
        // face can change the cut cost.
        let mut middle = lo;
        let mut best = (0, slack);
        let mut score = 0;
        for (i, f) in faces[lo..hi].iter().enumerate() {
            score -= self.gain(f.ordinal);
            self.side[f.ordinal as usize] = 0;
            let count = lo + i + 1;
            let candidate = (score, count.abs_diff(mid));
            if candidate < best {
                best = candidate;
                middle = count;
            }
        }
        for f in &faces[middle..hi] {
            self.side[f.ordinal as usize] = 1;
        }
        // Smooth a jagged split with strictly improving local moves. For a
        // perfectly full tree only balanced exchanges are allowed.
        let mut moves = Vec::new();
        for _ in 0..5 {
            moves.clear();
            for f in faces.iter() {
                let gain = self.gain(f.ordinal);
                if gain > 0 {
                    moves.push((-gain, f.ordinal));
                }
            }
            if moves.is_empty() {
                break;
            }
            moves.sort_unstable();
            let mut changed = false;
            let mut pending = [NONE; 2];
            for &(_, id) in &moves {
                if self.gain(id) <= 0 {
                    continue;
                }
                let s = self.side[id as usize] as usize;
                if (s == 0 && middle == lo) || (s == 1 && middle == hi) {
                    let opposite = pending[1 - s];
                    if opposite == NONE
                        || self.gain(opposite) <= 0
                        || self.links[id as usize]
                            .iter()
                            .any(|&link| link != NONE && link >> 8 == opposite)
                    {
                        pending[s] = id;
                        continue;
                    }
                    self.side[opposite as usize] ^= 1;
                    pending[1 - s] = NONE;
                } else if s == 0 {
                    middle -= 1;
                } else {
                    middle += 1;
                }
                self.side[id as usize] ^= 1;
                changed = true;
            }
            if !changed {
                break;
            }
        }
        let mut count = 0;
        for i in 0..n {
            if std::mem::replace(&mut self.side[faces[i].ordinal as usize], 2) == 0 {
                faces.swap(count, i);
                count += 1;
            }
        }
        debug_assert_eq!(count, middle);
        faces.split_at_mut(count)
    }

    pub fn reduce(
        &mut self,
        mesh: &mut Mesh,
        source: &[u32],
        target: usize,
        original: &mut Vec<super::bounded::Lineage>,
    ) -> f32 {
        let mut positions = Vec::with_capacity(source.len());
        let mut locked = Vec::with_capacity(source.len());
        let mut previous = Vec::with_capacity(source.len());
        for (i, &id) in source.iter().enumerate() {
            let p = self.position[id as usize] as usize;
            if self.local[p] == NONE {
                self.local[p] = i as u32;
            }
            positions.push(self.local[p]);
            locked.push(self.pinned[p]);
            previous.push(self.residual[p]);
        }
        let worst = seams::reduce(mesh, &positions, &locked, &mut previous, target, original);
        // A shared endpoint can inherit samples from both sides of a
        // frontier before either side is allowed to contract it.
        for &id in source {
            let p = self.position[id as usize] as usize;
            let i = std::mem::replace(&mut self.local[p], NONE);
            if i != NONE {
                self.residual[p] = previous[i as usize];
            }
        }
        worst
    }
}
