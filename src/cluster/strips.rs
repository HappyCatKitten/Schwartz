//! Page-local strips. Reordering affects only the packed copy. It never
//! changes which triangles the builder assigns to a branch. Rotations of
//! cyclic corner order preserve winding and all per-corner attributes.
use super::{codec::width, Error, Mesh, NONE};

/// Pair directed half-edges on a manifold edge, using stable triangle IDs
/// as tie-breakers. Degenerate and nonmanifold edges start fresh runs.
pub(super) fn reorder(mesh: &mut Mesh) {
    let source = mesh.indices.as_chunks::<3>().0;
    let mut edges = Vec::with_capacity(mesh.indices.len());
    for (i, t) in source.iter().enumerate() {
        for j in 0..3 {
            let a = t[j];
            let b = t[(j + 1) % 3];
            if a == b {
                continue;
            }
            let key = ((a.min(b) as u64) << 32) | a.max(b) as u64;
            edges.push((key, (3 * i + j) as u32));
        }
    }
    edges.sort_unstable();
    let mut links = vec![[NONE; 3]; source.len()];
    let mut degree = vec![0u8; source.len()];
    for group in edges.chunk_by(|x, y| x.0 == y.0) {
        if let [(_, a), (_, b)] = group {
            let (i, k) = (*a as usize / 3, *a as usize % 3);
            let (j, m) = (*b as usize / 3, *b as usize % 3);
            if i != j && source[i][k] == source[j][(m + 1) % 3] {
                links[i][k] = *b;
                links[j][m] = *a;
                degree[i] += 1;
                degree[j] += 1;
            }
        }
    }
    let mut used = vec![false; source.len()];
    let mut remap = vec![NONE; mesh.verts.len()];
    let mut sorted = Mesh::empty(mesh.verts.len(), mesh.indices.len());
    let mut pending = 0;
    let mut edge = NONE;
    for _ in 0..source.len() {
        if edge == NONE {
            while used[pending] {
                pending += 1;
            }
            edge = 3 * pending as u32;
        }
        let (i, k) = (edge as usize / 3, edge as usize % 3);
        used[i] = true;
        edge = NONE;
        let mut best = 4;
        for t in 0..3 {
            let j = (k + t) % 3;
            let source_id = source[i][j] as usize;
            if remap[source_id] == NONE {
                remap[source_id] = sorted.verts.len() as u32;
                sorted.verts.push(mesh.verts[source_id]);
            }
            sorted.indices.push(remap[source_id]);
            let adjacent = links[i][j];
            if adjacent != NONE {
                let other = adjacent as usize / 3;
                if !used[other] {
                    degree[other] -= 1;
                    if degree[other] < best {
                        best = degree[other];
                        edge = adjacent;
                    }
                }
            }
        }
    }
    *mesh = sorted;
}

#[derive(Default)]
struct Writer {
    data: Vec<u8>,
    word: u64,
    bits: u32,
}
impl Writer {
    #[inline]
    fn push(&mut self, x: u32, bits: u32) {
        self.word |= (x as u64) << self.bits;
        self.bits += bits;
        while self.bits >= 8 {
            self.data.push(self.word as u8);
            self.word >>= 8;
            self.bits -= 8;
        }
    }
}

pub(super) fn encode(idx: &[u32]) -> Vec<u8> {
    let mut w = Writer::default();
    let mut next = 0u32;
    let mut prev = [NONE; 3];
    for tri in idx.as_chunks::<3>().0 {
        let tag = (0..3)
            .find(|&j| tri[0] == prev[(j + 1) % 3] && tri[1] == prev[j])
            .unwrap_or(3);
        w.push(tag as u32, 2);
        // A continuation supplies just one new corner. The two others
        // already exist in reverse order on the previous triangle.
        for &id in &tri[if tag < 3 { 2 } else { 0 }..] {
            debug_assert!(id <= next);
            if id == next {
                w.push(0, 1);
                next += 1;
            } else {
                w.push(1, 1);
                let back = next - 1 - id;
                if next > 16 && back < 16 {
                    w.push(0, 1);
                    w.push(back, 4);
                } else {
                    if next > 16 {
                        w.push(1, 1);
                    }
                    w.push(id, width(next - 1));
                }
            }
        }
        prev = *tri;
    }
    if w.bits > 0 {
        w.data.push(w.word as u8);
    }
    w.data
}

struct Reader<'a> {
    input: &'a [u8],
    word: u64,
    bits: u32,
}
impl Reader<'_> {
    #[inline]
    fn read(&mut self, bits: u32) -> Result<u32, Error> {
        while self.bits < bits {
            let (&b, tail) = self
                .input
                .split_first()
                .ok_or(Error("truncated SCMESH strip"))?;
            self.word |= (b as u64) << self.bits;
            self.bits += 8;
            self.input = tail;
        }
        let value = self.word as u32 & ((1 << bits) - 1);
        self.word >>= bits;
        self.bits -= bits;
        Ok(value)
    }
}
pub(super) fn decode(input: &[u8], vertices: u32, triangles: u32) -> Result<Vec<u32>, Error> {
    let mut r = Reader {
        input,
        word: 0,
        bits: 0,
    };
    let mut prev = [NONE; 3];
    let mut next = 0u32;
    let mut idx = Vec::with_capacity(triangles as usize * 3);
    for i in 0..triangles {
        let tag = r.read(2)? as usize;
        let mut tri = [0; 3];
        let start = if tag < 3 {
            if i == 0 {
                return Err(Error("missing first SCMESH triangle"));
            }
            tri[0] = prev[(tag + 1) % 3];
            tri[1] = prev[tag];
            2
        } else {
            0
        };
        for id in &mut tri[start..] {
            if r.read(1)? == 0 {
                if next >= vertices {
                    return Err(Error("too many new SCMESH vertices"));
                }
                *id = next;
                next += 1;
            } else {
                if next == 0 {
                    return Err(Error("empty SCMESH vertex history"));
                }
                *id = if next > 16 && r.read(1)? == 0 {
                    next - 1 - r.read(4)?
                } else {
                    r.read(width(next - 1))?
                };
                if *id >= next {
                    return Err(Error("SCMESH reference beyond vertex history"));
                }
            }
        }
        prev = tri;
        idx.extend_from_slice(&tri);
    }
    if !r.input.is_empty() || r.word != 0 || next != vertices {
        return Err(Error("invalid SCMESH strip tail"));
    }
    Ok(idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cluster::codec::components,
        math::{ONE, ZERO},
        mesh::BASE,
    };
    fn oriented(m: &Mesh) -> Vec<[[u32; 12]; 3]> {
        let mut all = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|j| components(&m.verts[j as usize]));
                [a, b, c].min([b, c, a]).min([c, a, b])
            })
            .collect::<Vec<_>>();
        all.sort_unstable();
        all
    }
    #[test]
    fn strips_preserve_oriented_faces_and_disconnected_parts() {
        let mut mesh = Mesh::default();
        mesh.torus(ZERO, 2., 0.38, 53, 11, BASE);
        mesh.sphere(ONE, ONE, 11, 17, BASE);
        mesh.cuboid(ZERO, ONE, BASE);
        mesh.tri(0, 0, 1);
        let expected = oriented(&mesh);
        reorder(&mut mesh);
        let stream = encode(&mesh.indices);
        let vertices = mesh.verts.len() as u32;
        let triangles = mesh.indices.len() as u32 / 3;
        let restored = decode(&stream, vertices, triangles).unwrap();
        assert_eq!(mesh.indices, restored);
        assert_eq!(expected, oriented(&mesh));
        for n in (0..stream.len()).step_by(31) {
            assert!(decode(&stream[..n], vertices, triangles).is_err());
        }
        assert!(decode(&[0], 3, 1).is_err());
        assert!(decode(&[7], 3, 1).is_err());
        assert!(decode(&stream, vertices - 1, triangles).is_err());
    }
}
