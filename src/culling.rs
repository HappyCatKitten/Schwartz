//! A two-stage culler for immutable scenery. Runs of nearby objects share
//! a bounding box. Intersecting groups test four spheres per vector operation.
use crate::math::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds {
    pub center: V3,
    pub radius: f32,
}
const LANES: usize = 4;
const GROUP: usize = 32;
#[derive(Default)]
struct Packet {
    x: [f32; LANES],
    y: [f32; LANES],
    z: [f32; LANES],
    neg_r: [f32; LANES],
}

#[derive(Default)]
struct Group {
    center: V3,
    extent: V3,
    packets: [Packet; GROUP / LANES],
    len: usize,
}
#[derive(Default)]
pub struct Index {
    groups: Vec<Group>,
}

/// Interleave horizontal coordinates. This gives neighboring spheres coherent
/// memory access and avoids mixed grass/rock/tree groups at similar heights.
pub fn spatial_key(p: V3) -> u32 {
    fn spread(x: f32) -> u32 {
        let mut v = (x.mul_add(32., 32768.) as u32).min(65535);
        v = (v | v << 8) & 0x00ff00ff;
        v = (v | v << 4) & 0x0f0f0f0f;
        v = (v | v << 2) & 0x33333333;
        (v | v << 1) & 0x55555555
    }
    spread(p.x) | (spread(p.z) << 1)
}
impl Index {
    pub fn rebuild<T>(&mut self, items: &[T], bounds: impl Fn(&T) -> Bounds) {
        self.groups.clear();
        self.groups.reserve_exact(items.len().div_ceil(GROUP));
        for slice in items.chunks(GROUP) {
            let mut group = Group {
                len: slice.len(),
                ..Group::default()
            };
            let mut lo = ONE * f32::INFINITY;
            let mut hi = -lo;
            for (i, item) in slice.iter().enumerate() {
                let Bounds {
                    center: p,
                    radius: r,
                } = bounds(item);
                let b = &mut group.packets[i / LANES];
                let lane = i % LANES;
                b.x[lane] = p.x;
                b.y[lane] = p.y;
                b.z[lane] = p.z;
                b.neg_r[lane] = -r;
                lo = lo.min(p - ONE * r);
                hi = hi.max(p + ONE * r);
            }
            group.center = (lo + hi) * 0.5;
            group.extent = (hi - lo) * 0.5 + ONE * 0.001;
            self.groups.push(group);
        }
    }
    #[inline]
    pub fn visit(&self, f: &Frustum, mut emit: impl FnMut(usize)) {
        for (i, group) in self.groups.iter().enumerate() {
            if !f.box_visible(group.center, group.extent) {
                continue;
            }
            for (j, p) in group.packets.iter().enumerate() {
                let base = j * LANES;
                if base >= group.len {
                    break;
                }
                let mut bits = p.mask(f) & ((1 << ((group.len - base).min(LANES))) - 1);
                while bits != 0 {
                    let k = bits.trailing_zeros() as usize;
                    emit(i * GROUP + base + k);
                    bits &= bits - 1;
                }
            }
        }
    }
}
impl Packet {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    #[inline(always)]
    fn mask(&self, f: &Frustum) -> u32 {
        use core::arch::wasm32::*;
        // All four arrays have exactly four f32 elements. WebAssembly
        // permits the unaligned reads performed by v128_load.
        let load = |a: &[f32; 4]| unsafe { v128_load(a.as_ptr().cast()) };
        let (x, y, z, neg_r) = (
            load(&self.x),
            load(&self.y),
            load(&self.z),
            load(&self.neg_r),
        );
        let mut good = i32x4_splat(-1);
        for plane in &f.0 {
            let p = plane.n;
            let xy = f32x4_add(
                f32x4_mul(x, f32x4_splat(p.x)),
                f32x4_mul(y, f32x4_splat(p.y)),
            );
            let xyz = f32x4_add(xy, f32x4_mul(z, f32x4_splat(p.z)));
            good = v128_and(good, f32x4_ge(f32x4_add(xyz, f32x4_splat(plane.d)), neg_r));
        }
        i32x4_bitmask(good) as u32
    }
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn mask(&self, f: &Frustum) -> u32 {
        use core::arch::x86_64::*;
        // SSE is guaranteed on x86-64. Loadu reads the four elements of each
        // array without assuming 16-byte alignment.
        unsafe {
            let x = _mm_loadu_ps(self.x.as_ptr());
            let y = _mm_loadu_ps(self.y.as_ptr());
            let z = _mm_loadu_ps(self.z.as_ptr());
            let neg_r = _mm_loadu_ps(self.neg_r.as_ptr());
            let mut good = _mm_castsi128_ps(_mm_set1_epi32(-1));
            for plane in &f.0 {
                let p = plane.n;
                let xy = _mm_add_ps(
                    _mm_mul_ps(x, _mm_set1_ps(p.x)),
                    _mm_mul_ps(y, _mm_set1_ps(p.y)),
                );
                let xyz = _mm_add_ps(xy, _mm_mul_ps(z, _mm_set1_ps(p.z)));
                good = _mm_and_ps(
                    good,
                    _mm_cmpge_ps(_mm_add_ps(xyz, _mm_set1_ps(plane.d)), neg_r),
                );
            }
            _mm_movemask_ps(good) as u32
        }
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        all(target_arch = "wasm32", target_feature = "simd128")
    )))]
    #[inline(always)]
    fn mask(&self, f: &Frustum) -> u32 {
        let mut bits = 0;
        for i in 0..LANES {
            let center = v(self.x[i], self.y[i], self.z[i]);
            bits |= (f.visible(center, -self.neg_r[i]) as u32) << i;
        }
        bits
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::Rng;
    #[test]
    fn packed_and_scalar_selection_agree() {
        let mut rng = Rng(4763);
        let mut items = (0..2051)
            .map(|_| Bounds {
                center: rng.disc(350.) + Y * rng.range(-110., 110.),
                radius: rng.range(0., 19.),
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|s| spatial_key(s.center));
        let mut index = Index::default();
        for n in [0, 1, 3, 4, 29, 32, 33, 65, items.len()] {
            let subset = &items[..n];
            index.rebuild(subset, |s| *s);
            for _ in 0..31 {
                let eye = rng.disc(220.) + Y * rng.range(-55., 105.);
                let back = (eye - rng.disc(120.)).norm();
                let right = Y.cross(back).norm();
                let view = M4::view(eye, right, back.cross(right), back);
                let projection = M4::perspective(
                    rng.range(20., 90.).to_radians(),
                    1.7,
                    0.115,
                    4150.,
                    [0., 0.],
                )
                .0;
                let f = Frustum::new(projection * view);
                let mut actual = vec![];
                index.visit(&f, |idx| actual.push(idx));
                let expected = subset
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| f.visible(b.center, b.radius))
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected);
            }
        }
    }
}
