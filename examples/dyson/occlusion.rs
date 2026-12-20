//! Offline, local ambient obscurance for the close-up machinery.
//! Treat nearby patches of the mesh as small disks. Accumulating their
//! area and first moments on a grid lets a bevel or a turned part contribute
//! in proportion to its surface area. The baked tint costs no GPU pass.
use schwartz::{
    math::*,
    mesh::{Mesh, Vertex},
};

#[derive(Default, Clone, Copy)]
struct Patch {
    point: V3,
    normal: V3,
    area: f32,
    warmth: f32,
}

struct Field {
    origin: V3,
    step: f32,
    row: usize,
    plane: usize,
    cells: Vec<Patch>,
}

const REACH: usize = 3;
// One extra guard cell protects vertices on a bounding plane against
// rounding down when a world coordinate is converted to a cell index.
const PAD: usize = REACH + 1;

impl Field {
    fn new(m: &Mesh, step: f32) -> Self {
        let (center, extent) = m.bounds();
        let size = (extent * 2. / step)
            .array()
            .map(|w| w.ceil() as usize + 2 * PAD + 1);
        Self {
            origin: center - extent - ONE * (step * PAD as f32),
            step,
            row: size[0],
            plane: size[0] * size[1],
            cells: vec![Patch::default(); size.into_iter().product()],
        }
    }

    fn index(&self, p: V3) -> usize {
        let q = (p - self.origin) / self.step;
        q.x as usize + q.y as usize * self.row + q.z as usize * self.plane
    }

    fn deposit(&mut self, a: V3, b: V3, c: V3, warmth: f32) {
        // Bisect long edges so that a broad panel covers adjacent cells,
        // even when represented by just two triangles.
        let lengths = [(a - b).len2(), (b - c).len2(), (c - a).len2()];
        let longest = lengths[0].max(lengths[1]).max(lengths[2]);
        if longest > self.step * self.step {
            let (p, q, r) = if longest == lengths[0] {
                (a, b, c)
            } else if longest == lengths[1] {
                (b, c, a)
            } else {
                (c, a, b)
            };
            let mid = (p + q) * 0.5;
            self.deposit(p, mid, r, warmth);
            self.deposit(mid, q, r, warmth);
            return;
        }
        let p = (a + b + c) / 3.;
        let normal = (b - a).cross(c - a) * 0.5;
        let area = normal.len();
        let index = self.index(p);
        let patch = &mut self.cells[index];
        patch.area += area;
        patch.point += p * area;
        patch.normal += normal;
        patch.warmth += warmth * area;
    }

    fn prepare(&mut self) {
        for p in &mut self.cells {
            if p.area <= 0. {
                continue;
            }
            p.point = p.point / p.area;
            p.normal = p.normal / p.area;
            p.warmth /= p.area;
            // Many overlapping pipes should not eclipse more sky than a
            // solid wall. Cap each disk to the footprint of its cell.
            p.area = p.area.min(self.step * self.step * 1.4) / PI;
        }
    }

    fn tint(&self, vtx: &Vertex) -> V3 {
        let first = self.index(vtx.p) - REACH * (1 + self.row + self.plane);
        let radius = REACH as f32 * self.step;
        let mut blocked = 0.;
        let mut reflected = 0.;
        for z in 0..=2 * REACH {
            for y in 0..=2 * REACH {
                let start = first + z * self.plane + y * self.row;
                for patch in &self.cells[start..=start + 2 * REACH] {
                    if patch.area == 0. {
                        continue;
                    }
                    let to = patch.point - vtx.p;
                    let d2 = to.len2();
                    // Ignore the near-coplanar part of the footprint. A
                    // squared radial window fades out at the search boundary.
                    let projected = vtx.n.dot(to) - self.step * 0.11;
                    if projected < 0. || d2 >= radius * radius {
                        continue;
                    }
                    let inv = d2.sqrt().recip();
                    let face = 0.18 + 0.82 * patch.normal.dot(to).abs() * inv;
                    let fade = 1. - d2 / (radius * radius);
                    let weight =
                        projected * inv * face * patch.area / (patch.area + d2) * fade * fade;
                    blocked += weight;
                    reflected += weight * patch.warmth;
                }
            }
        }
        // Keep the tint palette small so the standalone level compresses
        // well. Use only a hint of warm or cool bounce from neighbouring
        // materials, scaled by the obscured fraction of the hemisphere.
        let shade = (0.63 * blocked / (0.54 + blocked) * 48.).round() / 48.;
        let heat = (reflected / (0.3 + blocked) * 8.).round() / 8.;
        vtx.tint * (ONE * (1. - shade) + v(0.39, 0.02, -0.5) * (heat * shade))
    }
}

fn passive(style: f32) -> bool {
    matches!(style, 1. | 2. | 5. | 10. | 11. | 13.)
}

// Each moving subassembly gets its own field, so the bake follows its
// local frame and casts no permanent shadow onto a different bearing.
pub(super) fn bake(m: &mut Mesh, step: f32) {
    let mut field = Field::new(m, step);
    for tri in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| m.verts[i as usize]);
        if passive(a.style) {
            let tint = (a.tint + b.tint + c.tint) / 3.;
            field.deposit(a.p, b.p, c.p, tint.x - tint.z);
        }
    }
    field.prepare();
    for vertex in &mut m.verts {
        if passive(vertex.style) {
            vertex.tint = field.tint(vertex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::mesh::Finish;

    fn plate(m: &mut Mesh, x: f32, z: f32, f: Finish) {
        let c = v(x, 0., z);
        let edge = |x, y| c + v(x, y, 0.);
        m.panel(
            [
                edge(-0.15, -0.15),
                edge(0.15, -0.15),
                edge(0.15, 0.15),
                edge(-0.15, 0.15),
            ],
            f,
        );
    }

    #[test]
    fn only_the_shielded_corners_pick_up_the_warm_overhang() {
        let mut mesh = Mesh::default();
        plate(&mut mesh, 0., 0., Finish(ONE, 1.));
        plate(&mut mesh, 0.15, 0.055, Finish(v(0.9, 0.43, 0.13), 10.));
        let geometry = mesh.verts.clone();
        bake(&mut mesh, 0.04);
        for (original, current) in geometry.iter().zip(&mesh.verts) {
            assert_eq!(current.p, original.p);
            assert_eq!(current.n, original.n);
            if original.p.x > 0. && original.p.z == 0. {
                let t = current.tint;
                assert!(t.x < 0.95 && t.x > t.y && t.y > t.z);
            } else {
                assert_eq!(current.tint, original.tint);
            }
        }
    }

    #[test]
    fn emitters_and_optics_keep_their_calibrated_tints() {
        let mut mesh = Mesh::default();
        for style in [3., 4., 14., 15., 16.] {
            plate(&mut mesh, 0., 0., Finish(v(1., 0.9, 0.25), style));
        }
        plate(&mut mesh, 0., 0.04, Finish(ONE, 1.));
        let original = mesh.verts.clone();
        bake(&mut mesh, 0.05);
        assert_eq!(mesh.verts, original);
    }
}
