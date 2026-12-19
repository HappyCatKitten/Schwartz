//! Conservative perspective projection. The depth coordinate is z/w - 1.
//! Keeping z - w as its own affine row avoids a loose independent z,w
//! interval, and avoids subtracting two almost-equal large depths per query.
use super::{Rect, M4, V3};

type Vec3 = [f64; 3];
type Row = [f64; 4];

// Cover a world transform, a clip-space dot product, and small differences
// in fused arithmetic between CPU and shader. The envelope scales with the
// absolute terms before cancellation, even near distant world coordinates.
const ROUNDING: f64 = 16. * f32::EPSILON as f64;
// One NDC depth unit in a 24-bit target is approximately 2^-23. Keep an
// additional gap on each surface for interpolation and buffer quantization.
const DEPTH_PAD: f64 = 16. / 8_388_608.;

#[derive(Clone, Copy, Default)]
pub(super) struct Point {
    pub x: f64,
    pub y: f64,
}

pub(super) struct Solid {
    pub points: [Point; 8],
    pub margin: [f64; 2],
    pub far: f32,
}

#[derive(Default)]
pub(super) struct Projection {
    x: Row,
    y: Row,
    delta: Row,
    w: Row,
    error: Row,
    half: [f64; 2],
    pixel: [f64; 2],
}

#[inline]
fn dot(a: Row, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3]
}
#[inline]
fn radius(a: Row, b: Vec3) -> f64 {
    a[0].abs() * b[0] + a[1].abs() * b[1] + a[2].abs() * b[2]
}

impl Projection {
    pub fn new(clip: M4, pixels: [u32; 2], cells: [u32; 2]) -> Option<Self> {
        if !clip.0.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [x, y, z, w] = std::array::from_fn(|i| clip.row(i).map(f64::from));
        let norm = w[0] * w[0] + w[1] * w[1] + w[2] * w[2];
        if norm < 1e-12 {
            return None;
        }
        let scale = (z[0] * w[0] + z[1] * w[1] + z[2] * w[2]) / norm;
        // Only ordinary GL perspective cameras with a positive near plane.
        if scale < 1. - 1e-6 || z[3] >= scale * w[3] {
            return None;
        }
        let delta = std::array::from_fn(|i| z[i] - w[i]);
        let error = std::array::from_fn(|i| {
            ROUNDING * x[i].abs().max(y[i].abs()).max(z[i].abs()).max(w[i].abs())
        });
        Some(Self {
            x,
            y,
            delta,
            w,
            error,
            half: cells.map(|v| v as f64 * 0.5),
            // Reserve a whole render pixel per side. Jitter is below 0.5 px.
            pixel: std::array::from_fn(|i| cells[i] as f64 / pixels[i] as f64),
        })
    }

    #[inline]
    fn uncertainty(&self, center: Vec3, extent: Vec3) -> f64 {
        let abs = std::array::from_fn(|i| center[i].abs() + extent[i]);
        dot(self.error, abs) + ROUNDING
    }

    pub fn solid(&self, model: M4) -> Option<Solid> {
        if model.row(3) != [0., 0., 0., 1.] || !model.0.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [u, v, w]: [Vec3; 3] = std::array::from_fn(|i| model.column(i).array().map(f64::from));
        let center = model.column(3).array().map(f64::from);
        let extent = std::array::from_fn(|i| (u[i].abs() + v[i].abs() + w[i].abs()) * 0.5);
        let error = self.uncertainty(center, extent);
        let det = u[0] * (v[1] * w[2] - v[2] * w[1])
            + u[1] * (v[2] * w[0] - v[0] * w[2])
            + u[2] * (v[0] * w[1] - v[1] * w[0]);
        // A nearly singular transform may collapse an entire face when
        // evaluated in the vertex shader. Require a positive winding and
        // separation greater than the rounding envelope along all normals.
        let area = |a: Vec3, b: Vec3| {
            (a[1] * b[2] - a[2] * b[1]).abs()
                + (a[2] * b[0] - a[0] * b[2]).abs()
                + (a[0] * b[1] - a[1] * b[0]).abs()
        };
        let largest_face = area(u, v).max(area(v, w)).max(area(w, u));
        let magnitude = (0..3)
            .map(|i| center[i].abs() + extent[i])
            .fold(1., f64::max);
        if det <= largest_face * magnitude * ROUNDING {
            return None;
        }
        let mut points = [Point::default(); 8];
        let mut margin = [0f64; 2];
        let mut far = -2f64;
        for (i, p) in points.iter_mut().enumerate() {
            let sign = |mask: usize| if i & mask == 0 { -0.5 } else { 0.5 };
            let world = std::array::from_fn(|k| {
                center[k] + sign(1) * u[k] + sign(2) * v[k] + sign(4) * w[k]
            });
            let depth = dot(self.w, world);
            let d = dot(self.delta, world);
            let near = depth - error;
            // Each clipping plane is affine, so testing every corner also
            // proves the volume is in front of near and inside the far plane.
            if near <= 0. || d - 2. * error <= -2. * near || d + 2. * error >= 0. {
                return None;
            }
            far = far.max((d + 2. * error) / (depth + error));
            let x = dot(self.x, world) / depth;
            let y = dot(self.y, world) / depth;
            if x.abs().max(y.abs()) > 8192. {
                return None;
            }
            p.x = (1. + x) * self.half[0];
            p.y = (1. + y) * self.half[1];
            // If |dx|,|dw| <= e, the projected motion is bounded by
            // e*(1+|x/w|)/(w-e) before adding the independent jitter.
            margin[0] = margin[0].max(self.half[0] * error * (1. + x.abs()) / near);
            margin[1] = margin[1].max(self.half[1] * error * (1. + y.abs()) / near);
        }
        let far = ((far + DEPTH_PAD) as f32).next_up();
        if far >= 0. {
            return None;
        }
        margin[0] += self.pixel[0];
        margin[1] += self.pixel[1];
        Some(Solid {
            points,
            margin,
            far,
        })
    }

    #[inline]
    pub fn query(&self, center: V3, extent: V3) -> Option<(Rect, f32)> {
        if !center.finite() || !extent.finite() || extent.min_component() < 0. {
            return None;
        }
        let c = center.array().map(f64::from);
        let e = extent.array().map(f64::from);
        let error = self.uncertainty(c, e);
        let depth = dot(self.w, c);
        let spread = radius(self.w, e) + error;
        let (near, far) = (depth - spread, depth + spread);
        let d = dot(self.delta, c);
        let dd = radius(self.delta, e) + 2. * error;
        if near <= 0. || d - dd <= -2. * near || d + dd >= 0. {
            return None;
        }
        let inv_near = 1. / near;
        let inv_far = 1. / far;
        let nearest = (((d - dd) * inv_near - DEPTH_PAD) as f32).next_down();
        let bounds = |i: usize, row: Row| {
            let value = dot(row, c);
            let r = radius(row, e) + error;
            let (lo, hi) = (value - r, value + r);
            let low = lo * if lo < 0. { inv_near } else { inv_far };
            let high = hi * if hi < 0. { inv_far } else { inv_near };
            let a = (1. + low) * self.half[i] - self.pixel[i];
            let b = (1. + high) * self.half[i] + self.pixel[i];
            // Objects clipping the viewport boundary remain visible.
            (a >= 0. && b < 2. * self.half[i]).then_some((a as usize, b as usize))
        };
        let (x0, x1) = bounds(0, self.x)?;
        let (y0, y1) = bounds(1, self.y)?;
        Some((Rect { x0, y0, x1, y1 }, nearest))
    }
}
