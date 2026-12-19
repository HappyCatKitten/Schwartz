//! Right-handed world. +Y is up. Cameras look down their local -Z.
//! Matrices are column-major, including the matrices sent to the GPU.
pub use std::f32::consts::{PI, TAU};
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let v = saturate((x - a) / (b - a));
    v * v * (3.0 - 2.0 * v)
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
pub const fn v(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}
pub const ZERO: V3 = v(0., 0., 0.);
pub const ONE: V3 = v(1., 1., 1.);
pub const X: V3 = v(1., 0., 0.);
pub const Y: V3 = v(0., 1., 0.);
pub const Z: V3 = v(0., 0., 1.);
impl V3 {
    pub fn from(p: &[f32]) -> Self {
        v(p[0], p[1], p[2])
    }
    pub fn array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn with(self, w: f32) -> [f32; 4] {
        [self.x, self.y, self.z, w]
    }
    pub fn dot(self, b: Self) -> f32 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    pub fn cross(self, b: Self) -> Self {
        v(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    pub fn len2(self) -> f32 {
        self.dot(self)
    }
    pub fn len(self) -> f32 {
        self.len2().sqrt()
    }
    pub fn norm(self) -> Self {
        self / self.len().max(1.0e-12)
    }
    pub fn max_component(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }
    pub fn min_component(self) -> f32 {
        self.x.min(self.y).min(self.z)
    }
    pub fn min(self, b: Self) -> Self {
        v(self.x.min(b.x), self.y.min(b.y), self.z.min(b.z))
    }
    pub fn max(self, b: Self) -> Self {
        v(self.x.max(b.x), self.y.max(b.y), self.z.max(b.z))
    }
    pub fn abs(self) -> Self {
        v(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn lerp(self, b: Self, t: f32) -> Self {
        self + (b - self) * t
    }
    pub fn horiz(self) -> Self {
        v(self.x, 0.0, self.z)
    }
    pub fn recip(self) -> Self {
        v(self.x.recip(), self.y.recip(), self.z.recip())
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}
impl Add for V3 {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        v(self.x + r.x, self.y + r.y, self.z + r.z)
    }
}
impl Sub for V3 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        v(self.x - r.x, self.y - r.y, self.z - r.z)
    }
}
impl Neg for V3 {
    type Output = Self;
    fn neg(self) -> Self {
        v(-self.x, -self.y, -self.z)
    }
}
impl Mul<f32> for V3 {
    type Output = Self;
    fn mul(self, r: f32) -> Self {
        v(self.x * r, self.y * r, self.z * r)
    }
}
impl Mul<V3> for V3 {
    type Output = Self;
    fn mul(self, r: V3) -> Self {
        v(self.x * r.x, self.y * r.y, self.z * r.z)
    }
}
impl Mul<V3> for f32 {
    type Output = V3;
    fn mul(self, r: V3) -> V3 {
        r * self
    }
}
// Reuse a single reciprocal across the three vector components.
#[allow(clippy::suspicious_arithmetic_impl)]
impl Div<f32> for V3 {
    type Output = Self;
    fn div(self, r: f32) -> Self {
        self * r.recip()
    }
}
impl AddAssign for V3 {
    fn add_assign(&mut self, r: Self) {
        *self = *self + r;
    }
}
impl SubAssign for V3 {
    fn sub_assign(&mut self, r: Self) {
        *self = *self - r;
    }
}
impl MulAssign<f32> for V3 {
    fn mul_assign(&mut self, r: f32) {
        *self = *self * r;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub xyz: V3,
    pub w: f32,
}
impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}
impl Quat {
    pub const IDENTITY: Self = Self { xyz: ZERO, w: 1. };
    pub fn axis(axis: V3, angle: f32) -> Self {
        let (s, c) = (angle * 0.5).sin_cos();
        Self {
            xyz: axis * s,
            w: c,
        }
    }
    pub fn euler(deg: V3) -> Self {
        let a = deg * (PI / 180.);
        Self::axis(Y, a.y) * Self::axis(X, a.x) * Self::axis(Z, a.z)
    }
    pub fn conjugate(self) -> Self {
        Self {
            xyz: -self.xyz,
            w: self.w,
        }
    }
    pub fn rotate(self, x: V3) -> V3 {
        let t = self.xyz.cross(x) * 2.;
        x + t * self.w + self.xyz.cross(t)
    }
    pub fn axes(self) -> [V3; 3] {
        [self.rotate(X), self.rotate(Y), self.rotate(Z)]
    }
    pub fn integrate(&mut self, vel: V3, dt: f32) {
        let d = vel * (dt * 0.5);
        let xyz = self.xyz + d * self.w + d.cross(self.xyz);
        let w = self.w - d.dot(self.xyz);
        let inv = (xyz.len2() + w * w).sqrt().recip();
        self.xyz = xyz * inv;
        self.w = w * inv;
    }
}
impl Mul for Quat {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self {
            xyz: self.xyz * b.w + b.xyz * self.w + self.xyz.cross(b.xyz),
            w: self.w * b.w - self.xyz.dot(b.xyz),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [f32; 16]);
impl Default for M4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}
impl M4 {
    pub const IDENTITY: Self = Self([
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]);
    pub fn basis(x: V3, y: V3, z: V3, t: V3) -> Self {
        Self([
            x.x, x.y, x.z, 0., y.x, y.y, y.z, 0., z.x, z.y, z.z, 0., t.x, t.y, t.z, 1.,
        ])
    }
    pub fn trs(t: V3, q: Quat, s: V3) -> Self {
        let [x, y, z] = q.axes();
        Self::basis(x * s.x, y * s.y, z * s.z, t)
    }
    pub fn column(self, i: usize) -> V3 {
        V3::from(&self.0[i * 4..])
    }
    pub fn row(self, i: usize) -> [f32; 4] {
        [self.0[i], self.0[4 + i], self.0[8 + i], self.0[12 + i]]
    }
    pub fn transform(self, p: V3) -> V3 {
        self.vector(p) + self.column(3)
    }
    pub fn vector(self, p: V3) -> V3 {
        self.column(0) * p.x + self.column(1) * p.y + self.column(2) * p.z
    }
    pub fn project(self, p: V3) -> V3 {
        let w = self.0[3] * p.x + self.0[7] * p.y + self.0[11] * p.z + self.0[15];
        self.transform(p) / w
    }
    pub fn transpose(self) -> Self {
        Self(std::array::from_fn(|i| self.0[(i % 4) * 4 + i / 4]))
    }
    pub fn view(eye: V3, right: V3, up: V3, back: V3) -> Self {
        let mut m = Self::basis(right, up, back, ZERO).transpose();
        m.0[12] = -right.dot(eye);
        m.0[13] = -up.dot(eye);
        m.0[14] = -back.dot(eye);
        m
    }
    pub fn ortho(radius: f32, depth: f32) -> Self {
        Self([
            1. / radius,
            0.,
            0.,
            0.,
            0.,
            1. / radius,
            0.,
            0.,
            0.,
            0.,
            -1. / depth,
            0.,
            0.,
            0.,
            0.,
            1.,
        ])
    }
    /// Return the projection and its analytic inverse, including subpixel jitter.
    pub fn perspective(
        fov: f32,
        aspect: f32,
        near: f32,
        far: f32,
        jitter: [f32; 2],
    ) -> (Self, Self) {
        let sy = (fov * 0.5).tan().recip();
        let sx = sy / aspect;
        let a = (far + near) / (near - far);
        let b = 2. * near * far / (near - far);
        let [x, y] = jitter;
        let m = Self([sx, 0., 0., 0., 0., sy, 0., 0., x, y, a, -1., 0., 0., b, 0.]);
        let inv = Self([
            1. / sx,
            0.,
            0.,
            0.,
            0.,
            1. / sy,
            0.,
            0.,
            0.,
            0.,
            0.,
            1. / b,
            x / sx,
            y / sy,
            -1.,
            a / b,
        ]);
        (m, inv)
    }
}
impl Mul for M4 {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        let mut m = [0.; 16];
        for i in 0..4 {
            let b = &r.0[i * 4..];
            for j in 0..4 {
                m[i * 4 + j] = self.0[j] * b[0]
                    + self.0[4 + j] * b[1]
                    + self.0[8 + j] * b[2]
                    + self.0[12 + j] * b[3];
            }
        }
        Self(m)
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Plane {
    pub n: V3,
    pub d: f32,
}
pub struct Frustum(pub [Plane; 6]);
impl Frustum {
    pub fn new(clip: M4) -> Self {
        let w = clip.row(3);
        Self(std::array::from_fn(|i| {
            let row = clip.row(i / 2);
            let sign = if i % 2 == 0 { 1. } else { -1. };
            let n = V3::from(&w) + V3::from(&row) * sign;
            let k = n.len().max(1.0e-10).recip();
            Plane {
                n: n * k,
                d: (w[3] + sign * row[3]) * k,
            }
        }))
    }
    pub fn visible(&self, p: V3, r: f32) -> bool {
        self.0.iter().all(|q| q.n.dot(p) + q.d >= -r)
    }
    pub fn box_visible(&self, p: V3, extent: V3) -> bool {
        self.0
            .iter()
            .all(|q| q.n.dot(p) + q.d + q.n.abs().dot(extent) >= 0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_and_reconstructs() {
        let eye = v(4., 2., -3.);
        let [x, y, z] = Quat::euler(v(-17., -43., 0.)).axes();
        let (p, i) = M4::perspective(0.95, 1.6, 0.12, 4096., [0.0007, -0.00023]);
        let m = p * M4::view(eye, x, y, z);
        let inv = M4::basis(x, y, z, eye) * i;
        for pos in [eye - z * 20., eye - z * 4. + x - y, eye - z * 0.2] {
            assert!((inv.project(m.project(pos)) - pos).len() < 0.001);
        }
        let f = Frustum::new(m);
        assert!(f.visible(eye - z * 10., 0.2));
        assert!(!f.visible(eye + z * 2., 1.));
        assert!(!f.visible(eye - z + x * 30., 0.1));
    }
    #[test]
    fn rotation_preserves_distance() {
        let q = Quat::euler(v(22., -28., 111.));
        let p = v(-2., 6., 4.);
        assert!((q.conjugate().rotate(q.rotate(p)) - p).len() < 0.00001);
    }
}
