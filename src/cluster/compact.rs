//! Optional compact geometry. A single power-of-two lattice covers each
//! axis of the entire asset. Pages pack offsets from exact integer anchors,
//! preventing any precision differences at mixed levels of detail.
use super::{
    codec::{pack, put, read, unpack, width},
    Error, Mesh,
};
use crate::math::{v, V3, ZERO};

/// A NaN cannot be the first reference float of a valid lossless page.
pub(super) const MARKER: u32 = 0x7fc1_c001;
const MAX_TICK: i32 = 1 << 24;
const OCT: u32 = 1023;
const SILENT: u32 = 2 * OCT + 1;
#[derive(Clone, Copy)]
pub(super) struct Grid([f32; 3]);

fn normal(p: [V3; 3]) -> V3 {
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    let scale = n.abs().max_component();
    if scale < 1.0e-28 {
        ZERO
    } else {
        (n / scale).norm()
    }
}
fn exponent(x: f32) -> i32 {
    (x.to_bits() >> 23) as i32
}
impl Grid {
    pub(super) fn snap(input: &Mesh) -> Result<(Mesh, Self), Error> {
        Self::snap_where(input, |_| true)
    }

    pub(super) fn snap_where(
        input: &Mesh,
        mut accept: impl FnMut(&Mesh) -> bool,
    ) -> Result<(Mesh, Self), Error> {
        let mut mesh = Mesh {
            verts: input.verts.clone(),
            indices: input.indices.clone(),
        };
        let (center, extent) = input.bounds();
        let size = (extent * 2.).array();
        let magnitude = (center.abs() + extent).array();
        for accuracy in [19, 21, 23] {
            let grid = Self(std::array::from_fn(|i| {
                let unit = (exponent(size[i]) - accuracy)
                    .max(exponent(magnitude[i]) - 23)
                    .max(1);
                f32::from_bits((unit as u32) << 23)
            }));
            for (dst, src) in mesh.verts.iter_mut().zip(&input.verts) {
                let coords = src.p.array();
                let snapped: [f32; 3] =
                    std::array::from_fn(|j| (coords[j] / grid.0[j]).round() * grid.0[j]);
                dst.p = V3::from(&snapped);
            }
            if mesh.verts.iter().any(|x| x.p.abs().max_component() > 1.0e7) {
                continue;
            }
            // Refine the entire lattice if it would flatten, invert or
            // rotate a source face by more than approximately 2.6 degrees.
            if mesh.indices.as_chunks::<3>().0.iter().all(|face| {
                let old = normal(face.map(|i| input.verts[i as usize].p));
                let new = normal(face.map(|i| mesh.verts[i as usize].p));
                if old.len2() == 0. {
                    new.len2() == 0.
                } else {
                    old.dot(new) >= 0.999
                }
            }) && accept(&mesh)
            {
                return Ok((mesh, grid));
            }
        }
        Err(Error(
            "compact lattice would damage a very thin face, use lossless storage",
        ))
    }

    pub(super) fn write(self, page: &mut Vec<u8>, mesh: &Mesh) {
        put(page, 0, MARKER);
        for j in 0..3 {
            let unit = self.0[j];
            let ticks = mesh.verts.iter().map(|x| (x.p.array()[j] / unit) as i32);
            let mut min = i32::MAX;
            let mut max = i32::MIN;
            for x in ticks.clone() {
                min = min.min(x);
                max = max.max(x);
            }
            let bits = width((max - min) as u32);
            put(page, 4 + 4 * j, unit.to_bits());
            put(page, 16 + 4 * j, min as u32);
            page[28 + j] = bits as u8;
            pack(page, bits, ticks.map(|x| (x - min) as u32));
        }
        pack(page, 22, mesh.verts.iter().map(|x| oct(x.n)));
    }
}

fn fold(x: f32, y: f32) -> f32 {
    if x < 0. {
        y.abs() - 1.
    } else {
        1. - y.abs()
    }
}
fn oct(n: V3) -> u32 {
    let mag = n.abs();
    let sum = mag.x + mag.y + mag.z;
    if sum < 1.0e-30 {
        return SILENT | (SILENT << 11);
    }
    let mut x = n.x / sum;
    let mut y = n.y / sum;
    if n.z < 0. {
        (x, y) = (fold(x, y), fold(y, x));
    }
    let encode = |k: f32| ((k * OCT as f32).round() as i32 + OCT as i32) as u32;
    encode(x) | (encode(y) << 11)
}
fn unoct(w: u32) -> V3 {
    let a = w & 2047;
    let b = w >> 11;
    if a == SILENT || b == SILENT {
        return if a == b { ZERO } else { v(f32::NAN, 0., 0.) };
    }
    let mut x = (a as f32 - OCT as f32) / OCT as f32;
    let mut y = (b as f32 - OCT as f32) / OCT as f32;
    let z = 1. - x.abs() - y.abs();
    if z < 0. {
        (x, y) = (fold(x, y), fold(y, x));
    }
    v(x, y, z).norm()
}
pub(super) fn exact_normal(n: V3) -> bool {
    unoct(oct(n)).array().map(f32::to_bits) == n.array().map(f32::to_bits)
}

pub(super) fn decode(
    header: &[u8],
    stream: &mut &[u8],
    out: &mut [[u32; 12]],
) -> Result<(), Error> {
    if header[31] > 1 || header[32..48].iter().any(|&b| b != 0) {
        return Err(Error("unsupported compact page flags"));
    }
    for j in 0..3 {
        let unit = f32::from_bits(read(header, 4 + 4 * j));
        let base = read(header, 16 + 4 * j) as i32;
        let bits = header[28 + j] as u32;
        if bits > 26
            || !(f32::MIN_POSITIVE..=1.0e7).contains(&unit)
            || unit.to_bits() & 0x007fffff != 0
            || !(-MAX_TICK..=MAX_TICK).contains(&base)
        {
            return Err(Error("invalid compact position metadata"));
        }
        let mut maximum = 0;
        unpack(stream, bits, out.len(), |i, t| {
            maximum = maximum.max(t);
            out[i][j] = (((base + t as i32) as f32) * unit).to_bits();
        })?;
        if base + maximum as i32 > MAX_TICK || width(maximum) != bits {
            return Err(Error("invalid compact position range"));
        }
    }
    unpack(stream, 22, out.len(), |i, x| {
        let n = unoct(x);
        out[i][3] = n.x.to_bits();
        out[i][4] = n.y.to_bits();
        out[i][5] = n.z.to_bits();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn angular_precision() {
        let mut worst = 0f32;
        for i in 0..=100_000 {
            let z = i as f32 * 2.0e-5 - 1.;
            let s = (1. - z * z).max(0.).sqrt();
            let (y, x) = (i as f32 * 2.3999631).sin_cos();
            let n = v(s * x, s * y, z);
            worst = worst.max((unoct(oct(n)) - n).len());
        }
        assert!(worst < 0.0022, "{worst}");
        assert_eq!(unoct(oct(ZERO)).array(), ZERO.array());
    }
}
