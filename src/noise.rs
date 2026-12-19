//! Deterministic noise shared by terrain, vegetation and mesh construction.
use crate::math::*;

#[inline]
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

pub struct Rng(pub u32);
impl Rng {
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        (hash(self.0) >> 8) as f32 * (1. / 16777216.)
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        mix(lo, hi, self.unit())
    }
    pub fn disc(&mut self, r: f32) -> V3 {
        let (s, c) = (self.unit() * TAU).sin_cos();
        v(c, 0., s) * (r * self.unit().sqrt())
    }
}
#[inline]
fn grad(i: u32, x: f32, y: f32) -> f32 {
    let a = if i & 1 != 0 { -x } else { x };
    let b = if i & 2 != 0 { -y } else { y };
    if i & 4 != 0 {
        a + 0.41421357 * b
    } else {
        0.41421357 * a + b
    }
}
#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (6. * t - 15.) + 10.)
}
pub fn noise(x: f32, y: f32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let a = x - ix;
    let b = y - iy;
    let xx = (ix as i32 as u32).wrapping_mul(0x8da6b343);
    let yy = (iy as i32 as u32).wrapping_mul(0xd8163841);
    let dx = xx.wrapping_add(0x8da6b343);
    let dy = yy.wrapping_add(0xd8163841);
    let u = fade(a);
    let v = fade(b);
    let p = mix(grad(hash(xx ^ yy), a, b), grad(hash(dx ^ yy), a - 1., b), u);
    let q = mix(
        grad(hash(xx ^ dy), a, b - 1.),
        grad(hash(dx ^ dy), a - 1., b - 1.),
        u,
    );
    mix(p, q, v) * 1.6
}
pub fn fbm(mut x: f32, mut z: f32, octaves: usize) -> f32 {
    let mut value = 0.;
    let mut amp = 0.63;
    for _ in 0..octaves {
        value += amp * noise(x, z);
        (x, z) = (1.68 * x - 1.21 * z + 5.23, 1.21 * x + 1.68 * z + 11.87);
        amp *= 0.5;
    }
    value
}
