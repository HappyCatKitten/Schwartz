//! Small, CPU-resident proxies for the imported surface textures.
//!
//! The rasterizer evaluates UV0 at the receiving voxel, not at a fixed
//! point on the triangle. A prefiltered footprint is particularly important
//! on a street or facade spanning many voxels with very few triangles.
use super::{grid::Finish, *};

// Filtering base color and metalness independently creates spurious diffuse
// light from bright metal rims next to black plastic. Store the product,
// premultiplied by coverage, and 16-bit precision so subpixel emitters
// survive reduction to the one-texel mip.
type Texel = [u16; 8];

fn decode([r, g, b, m, x, y, z, a]: &[u8; 8], metal: f32, masked: bool) -> Texel {
    let coverage = if masked {
        u16::from(*a) * 257
    } else {
        u16::MAX
    };
    let area = coverage as f32 / 255.;
    let diffuse = area * (1. - (*m as f32 / 255.) * metal);
    let scale = |c: &u8, factor| (*c as f32 * factor + 0.5) as u16;
    [
        scale(r, diffuse),
        scale(g, diffuse),
        scale(b, diffuse),
        (255. * diffuse + 0.5) as u16,
        scale(x, area),
        scale(y, area),
        scale(z, area),
        coverage,
    ]
}
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SIDE: usize = 64;

/// Material index and UV0 corners in the same winding as the proxy.
pub(super) struct Coordinates {
    pub slot: u16,
    pub uv: [[f32; 2]; 3],
}

#[derive(Default, PartialEq)]
pub(super) struct Maps {
    layers: Vec<Layer>,
}
#[derive(PartialEq)]
struct Layer {
    side: usize,
    scale: [f32; 2],
    gain: f32,
    threshold: f32,
    color: V3,
    texels: Vec<Texel>,
}

impl Maps {
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        if !(8..=MAX_BYTES).contains(&bytes.len()) {
            return Err("Invalid radiance table length");
        }
        let side = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        if !side.is_power_of_two() || side > MAX_SIDE || !(1..=1024).contains(&count) {
            return Err("Invalid radiance table dimensions");
        }
        let stride = 32 + 8 * side * side;
        if bytes.len() != 8 + count * stride {
            return Err("Radiance table length does not match dimensions");
        }
        let mut layers = Vec::with_capacity(count);
        for raw in bytes[8..].chunks_exact(stride) {
            let [u, v, gain, threshold, r, g, b, metal] = std::array::from_fn(|i| {
                f32::from_le_bytes(raw[i * 4..i * 4 + 4].try_into().unwrap())
            });
            if ![u, v].iter().all(|x| (-4096.0..=4096.0).contains(x))
                || ![gain, r, g, b].iter().all(|x| (0.0..=4096.0).contains(x))
                || !(0.0..=1.0).contains(&threshold)
                || !(0.0..=1.0).contains(&metal)
            {
                return Err("Invalid radiance material parameters");
            }
            let mut texels = Vec::with_capacity((4 * side * side - 1) / 3);
            texels.extend(
                raw[32..]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|p| decode(p, metal, threshold > 0.)),
            );
            let mut size = side;
            let mut base = 0;
            while size > 1 {
                for y in (0..size).step_by(2) {
                    for x in (0..size).step_by(2) {
                        let top = base + y * size + x;
                        let bottom = top + size;
                        let filtered = std::array::from_fn(|c| {
                            let sum = texels[top][c] as u32
                                + texels[top + 1][c] as u32
                                + texels[bottom][c] as u32
                                + texels[bottom + 1][c] as u32;
                            ((sum + 2) / 4) as u16
                        });
                        texels.push(filtered);
                    }
                }
                base += size * size;
                size /= 2;
            }
            layers.push(Layer {
                side,
                scale: [u, v],
                gain,
                threshold,
                color: V3 { x: r, y: g, z: b },
                texels,
            });
        }
        Ok(Self { layers })
    }
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
    pub fn binding<'a>(&'a self, coords: &'a Coordinates, tint: V3) -> Option<Binding<'a>> {
        Some(Binding {
            layer: self.layers.get(coords.slot as usize)?,
            coords,
            tint,
        })
    }
}

pub(super) struct Binding<'a> {
    layer: &'a Layer,
    coords: &'a Coordinates,
    tint: V3,
}
pub(super) struct Projected<'a> {
    layer: &'a Layer,
    rgb: V3,
    grad: [[f32; 3]; 2],
    side: usize,
    base: usize,
}

impl<'a> Binding<'a> {
    pub fn project(self, sx: f32, sy: f32, tx: f32, ty: f32) -> Projected<'a> {
        let [a, b, c] = self.coords.uv;
        let mut footprint = 0.0_f32;
        let grad = std::array::from_fn(|axis| {
            let scale = self.layer.scale[axis];
            let ds = (b[axis] - a[axis]) * scale;
            let dt = (c[axis] - a[axis]) * scale;
            let dx = ds * sx + dt * tx;
            let dy = ds * sy + dt * ty;
            // Do not filter an entire atlas when a subpixel triangle
            // maps to one small island, even if its UV slope is steep.
            let span = ds.abs().max(dt.abs()).max((ds - dt).abs());
            footprint = footprint.max(span.min(dx.abs().max(dy.abs())));
            [a[axis] * scale, ds, dt]
        });
        let mut side = self.layer.side;
        let mut base = 0;
        while side > 1 && footprint * side as f32 > 1.5 {
            base += side * side;
            side /= 2;
        }
        Projected {
            layer: self.layer,
            rgb: self.tint * self.layer.color,
            grad,
            side,
            base,
        }
    }
}

impl Projected<'_> {
    pub fn sample(&self, s: f32, t: f32) -> Option<Finish> {
        // The coverage test is conservative. Project samples outside the
        // triangle back into the UV island instead of extrapolating them.
        let s = s.max(0.);
        let t = t.max(0.);
        let norm = (s + t).max(1.).recip();
        let [(x0, x1, fx), (y0, y1, fy)] = self.grad.map(|[a, ds, dt]| {
            let uv = a + (ds * s + dt * t) * norm;
            let p = (uv - uv.floor()) * self.side as f32 - 0.5;
            let index = p.floor();
            let mask = self.side - 1;
            let k = index as i32 as usize & mask;
            (k, (k + 1) & mask, p - index)
        });
        let read = |col: usize, row: usize| self.layer.texels[self.base + row * self.side + col];
        let (a, b, c, d) = (read(x0, y0), read(x1, y0), read(x0, y1), read(x1, y1));
        let channel = |i: usize| {
            let top = mix(a[i] as f32, b[i] as f32, fx);
            let bottom = mix(c[i] as f32, d[i] as f32, fx);
            mix(top, bottom, fy)
        };
        let norm = if self.layer.threshold > 0. {
            let coverage = channel(7);
            if coverage < self.layer.threshold * 65535. {
                return None;
            }
            coverage.recip()
        } else {
            1. / 65535.
        };
        let diffuse = (V3 {
            x: channel(0),
            y: channel(1),
            z: channel(2),
        } * self.rgb)
            .max(ZERO)
            .min(ONE * channel(3))
            * norm;
        let emission = V3 {
            x: channel(4),
            y: channel(5),
            z: channel(6),
        } * (self.layer.gain * norm);
        Some(Finish { diffuse, emission })
    }
}
