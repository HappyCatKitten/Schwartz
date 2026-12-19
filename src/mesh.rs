//! Indexed geometry and the vertex contract used by both GL backends.
use crate::math::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub p: V3,
    pub n: V3,
    pub uv: [f32; 2],
    pub tint: V3,
    pub style: f32,
}

#[derive(Default)]
pub struct Mesh {
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Clone, Copy)]
pub struct Finish(pub V3, pub f32);
pub const BASE: Finish = Finish(ONE, 0.);
/// Gloss paint and dark, reflective glazing use object-space coordinates.
/// These reduce to a plain tinted material in builds without coatings.
pub const PAINT_STYLE: f32 = 8.;
pub const GLAZING_STYLE: f32 = 9.;
pub const STEEL: Finish = Finish(v(0.65, 0.68, 0.71), 2.);
pub const IRON: Finish = Finish(v(0.28, 0.305, 0.325), 2.);
pub const RUBBER: Finish = Finish(v(0.105, 0.115, 0.125), 5.);
pub const ORANGE: Finish = Finish(v(0.96, 0.37, 0.082), 1.);
pub const IVORY: Finish = Finish(v(0.875, 0.85, 0.73), 1.);
pub const LIGHT: Finish = Finish(v(1., 0.62, 0.25), 3.);
pub const ICE: Finish = Finish(v(0.29, 0.91, 1.), 3.);

impl Mesh {
    pub fn empty(vertex_count: usize, index_count: usize) -> Self {
        Self {
            verts: Vec::with_capacity(vertex_count),
            indices: Vec::with_capacity(index_count),
        }
    }
    pub fn vertex(&mut self, p: V3, n: V3, uv: [f32; 2], f: Finish) -> u32 {
        let i = self.verts.len() as u32;
        self.verts.push(Vertex {
            p,
            n,
            uv,
            tint: f.0,
            style: f.1,
        });
        i
    }
    pub fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    pub fn panel(&mut self, pts: [V3; 4], f: Finish) {
        let n = (pts[1] - pts[0]).cross(pts[3] - pts[0]).norm();
        let k = self.verts.len() as u32;
        for (p, uv) in pts
            .into_iter()
            .zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
        {
            self.vertex(p, n, uv, f);
        }
        self.quad(k, k + 1, k + 2, k + 3);
    }
    pub fn normals(&mut self) {
        for a in &mut self.verts {
            a.n = ZERO;
        }
        for f in self.indices.as_chunks::<3>().0 {
            let a = self.verts[f[0] as usize].p;
            let b = self.verts[f[1] as usize].p;
            let c = self.verts[f[2] as usize].p;
            let n = (b - a).cross(c - a);
            for &i in f {
                self.verts[i as usize].n += n;
            }
        }
        for a in &mut self.verts {
            a.n = a.n.norm();
        }
    }
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = ONE * f32::INFINITY;
        let mut hi = -lo;
        for vertex in &self.verts {
            lo = lo.min(vertex.p);
            hi = hi.max(vertex.p);
        }
        if self.verts.is_empty() {
            return (ZERO, ZERO);
        }
        ((hi + lo) * 0.5, (hi - lo) * 0.5)
    }
    pub fn cuboid(&mut self, p: V3, size: V3, f: Finish) {
        self.block(p, size, Quat::IDENTITY, f);
    }
    pub fn block(&mut self, p: V3, size: V3, q: Quat, f: Finish) {
        let [x, y, z] = q.axes();
        let axis = [x * (0.5 * size.x), y * (0.5 * size.y), z * (0.5 * size.z)];
        for i in 0..3 {
            for sign in [-1., 1.] {
                let center = p + axis[i] * sign;
                let a = axis[(i + 1) % 3] * sign;
                let b = axis[(i + 2) % 3];
                self.panel(
                    [
                        center - a - b,
                        center + a - b,
                        center + a + b,
                        center - a + b,
                    ],
                    f,
                );
            }
        }
    }
    /// A tapered cylinder with optional end caps. The axis is the line segment a..b.
    #[allow(clippy::too_many_arguments)]
    pub fn tube(&mut self, a: V3, b: V3, ra: f32, rb: f32, steps: usize, caps: bool, f: Finish) {
        let axis = (b - a).norm();
        let u = axis.cross(if axis.y.abs() < 0.94 { Y } else { X }).norm();
        let w = axis.cross(u);
        let start = self.verts.len() as u32;
        let slope = (ra - rb) / (b - a).len().max(0.00001);
        for i in 0..=steps {
            let s = i as f32 / steps as f32;
            let (sin, cos) = (s * TAU).sin_cos();
            let d = u * cos + w * sin;
            let n = (d + axis * slope).norm();
            let k = self.vertex(a + d * ra, n, [s, 0.], f);
            self.vertex(b + d * rb, n, [s, 1.], f);
            if i > 0 {
                self.quad(k - 2, k, k + 1, k - 1);
            }
        }
        if caps {
            for side in [0u32, 1u32] {
                let n = if side == 0 { -axis } else { axis };
                let center = if side == 0 { a } else { b };
                let base = self.vertex(center, n, [0.5, 0.5], f);
                for i in 0..=steps as u32 {
                    let p = self.verts[(start + i * 2 + side) as usize].p;
                    let k = self.vertex(
                        p,
                        n,
                        [0.5 + (p - center).dot(u), 0.5 + (p - center).dot(w)],
                        f,
                    );
                    if i > 0 {
                        if side == 0 {
                            self.tri(base, k, k - 1);
                        } else {
                            self.tri(base, k - 1, k);
                        }
                    }
                }
            }
        }
    }
    pub fn rod(&mut self, a: V3, b: V3, r: f32, sides: usize, f: Finish) {
        self.tube(a, b, r, r, sides, true, f);
    }
    pub fn sphere(&mut self, center: V3, radius: V3, rings: usize, steps: usize, f: Finish) {
        let width = (steps + 1) as u32;
        for y in 0..=rings {
            let t = y as f32 / rings as f32;
            let (sy, cy) = ((t - 0.5) * PI).sin_cos();
            for x in 0..=steps {
                let s = x as f32 / steps as f32;
                let (sx, cx) = (s * TAU).sin_cos();
                let d = v(sx * cy, sy, cx * cy);
                let k = self.vertex(
                    center + d * radius,
                    (d * radius.recip()).norm(),
                    [s, 1. - t],
                    f,
                );
                if x > 0 && y > 0 {
                    self.quad(k - width - 1, k - width, k, k - 1);
                }
            }
        }
    }
    pub fn torus(
        &mut self,
        center: V3,
        radius: f32,
        thickness: f32,
        steps: usize,
        sides: usize,
        f: Finish,
    ) {
        let width = (sides + 1) as u32;
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            let (s, c) = (u * TAU).sin_cos();
            let d = v(c, s, 0.);
            for j in 0..=sides {
                let t = j as f32 / sides as f32;
                let (sin, cos) = (t * TAU).sin_cos();
                let n = d * cos + Z * sin;
                let k = self.vertex(center + d * radius + n * thickness, n, [u, t], f);
                if i > 0 && j > 0 {
                    self.quad(k - width - 1, k - 1, k, k - width);
                }
            }
        }
    }
    /// Revolve a chamfered rectangular section around Z, including both cut ends.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        r: f32,
        width: f32,
        z: f32,
        depth: f32,
        begin: f32,
        end: f32,
        steps: usize,
        f: Finish,
    ) {
        let x = width * 0.5;
        let y = depth * 0.5;
        let h = x.min(y) * 0.21;
        let profile = [
            (x, -y + h),
            (x, y - h),
            (x - h, y),
            (-x + h, y),
            (-x, y - h),
            (-x, -y + h),
            (-x + h, -y),
            (x - h, -y),
        ];
        let point = |i: usize, angle: f32| {
            let (s, c) = angle.sin_cos();
            let (dr, dz) = profile[i % 8];
            v(c * (r + dr), s * (r + dr), z + dz)
        };
        for j in 0..steps {
            let a = mix(begin, end, j as f32 / steps as f32);
            let b = mix(begin, end, (j + 1) as f32 / steps as f32);
            for i in 0..8 {
                self.panel(
                    [point(i, a), point(i, b), point(i + 1, b), point(i + 1, a)],
                    f,
                );
            }
        }
        for (a, reverse) in [(begin, false), (end, true)] {
            let start = self.verts.len() as u32;
            let n = v(a.sin(), -a.cos(), 0.) * if reverse { -1. } else { 1. };
            for i in 0..8 {
                self.vertex(point(if reverse { 7 - i } else { i }, a), n, [0., 0.], f);
            }
            for i in 1..7 {
                self.tri(start, start + i, start + i + 1);
            }
        }
    }
}
/// Decode the compact, quantized static meshes shipped with the example project.
#[cfg(feature = "scans")]
pub fn formations() -> Vec<Mesh> {
    formation_range(0..usize::MAX)
}

/// Each rock has three contiguous LODs. Skip packed records without
/// allocating vertices, indices or normals for the other types.
#[cfg(feature = "scans")]
pub(crate) fn formation_range(range: std::ops::Range<usize>) -> Vec<Mesh> {
    let mut bytes = &include_bytes!("../assets/formations.bin")[..];
    let mut meshes = Vec::new();
    let mut record = 0;
    while bytes.len() >= 8 {
        let nv = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let ni = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        bytes = &bytes[8..];
        if record >= range.end {
            break;
        }
        record += 1;
        if record <= range.start {
            bytes = &bytes[nv * 6 + ni * 2..];
            continue;
        }
        let mut mesh = Mesh::empty(nv, ni);
        for xyz in bytes[..nv * 6].as_chunks::<6>().0 {
            let coord = |i: usize| i16::from_le_bytes([xyz[i], xyz[i + 1]]) as f32 / 60000.;
            mesh.vertex(v(coord(0), coord(2), coord(4)), ZERO, [0., 0.], BASE);
        }
        bytes = &bytes[nv * 6..];
        for i in bytes[..ni * 2].as_chunks::<2>().0 {
            mesh.indices.push(u16::from_le_bytes([i[0], i[1]]) as u32);
        }
        bytes = &bytes[ni * 2..];
        mesh.normals();
        meshes.push(mesh);
    }
    meshes
}
#[cfg(all(test, feature = "scans"))]
mod scan_tests {
    use super::*;
    #[test]
    fn lazy_scan_matches_eager_geometry() {
        let all = formations();
        assert_eq!(all.len(), 9);
        for start in [0, 3, 6] {
            let subset = formation_range(start..start + 3);
            assert_eq!(subset.len(), 3);
            for (record, expected) in subset.iter().zip(&all[start..]) {
                assert_eq!(record.indices, expected.indices);
                assert_eq!(record.verts.len(), expected.verts.len());
                for (vertex, reference) in record.verts.iter().zip(&expected.verts) {
                    assert_eq!(vertex.p.array(), reference.p.array());
                    assert_eq!(vertex.n.array(), reference.n.array());
                }
            }
        }
    }
}
