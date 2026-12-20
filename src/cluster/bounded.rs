//! Conservative offline geometry envelopes. This module has no page-format
//! or device dependencies. Use doubles for signed tests and round outward.
use super::{compact::Grid, Mesh};
use crate::math::V3;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(super) struct Lineage {
    pub normal: V3,
    pub error: f32,
}
type D = [f64; 3];
fn delta(p: V3, q: V3) -> D {
    let a = p.array();
    let b = q.array();
    std::array::from_fn(|i| f64::from(a[i]) - f64::from(b[i]))
}
fn dot(a: D, b: D) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: D, b: D) -> D {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(super) fn up(value: f64) -> f32 {
    if value == 0. {
        0.
    } else {
        (value as f32).next_up()
    }
}

// Test all three origins. This avoids treating a narrow sliver as collinear
// when two deltas measured from a distant endpoint round to the same value.
pub(super) fn collapsed(a: V3, b: V3, c: V3) -> bool {
    cross(delta(b, a), delta(c, a)) == [0.; 3]
        && cross(delta(c, b), delta(a, b)) == [0.; 3]
        && cross(delta(a, c), delta(b, c)) == [0.; 3]
}

// A paired material boundary may lose a vertex only on its original
// straight segment. A corner or a chart endpoint stays in the coarse mesh.
pub(super) fn straight(p: V3, a: V3, b: V3) -> bool {
    let ap = delta(p, a);
    let bp = delta(p, b);
    cross(ap, bp) == [0.; 3] && dot(ap, bp) < 0.
}

// The old two-segment contour and its replacement share both ends.
// Linear interpolation with the closest point on the chord bounds both.
pub(super) fn segment_error(p: V3, a: V3, b: V3) -> f32 {
    let v = delta(p, a);
    let ab = delta(b, a);
    let t = (dot(v, ab) / dot(ab, ab).max(f64::MIN_POSITIVE)).clamp(0., 1.);
    let r = std::array::from_fn(|i| v[i] - t * ab[i]);
    up(dot(r, r).sqrt())
}

/// Bound a complete changed fan, not just its retired center. Given a common
/// projection with positive oriented area for every old and new triangle,
/// each triangulation covers the same projected region: their directed
/// exterior is identical and interior edges cancel. All heights lie inside
/// the slab through their vertices. Otherwise matching barycentrics bound
/// displacement by the length of the contracted edge, in both directions.
pub(super) fn fan_error(p: V3, q: V3, ring: &[V3], axis: V3) -> f32 {
    let d = delta(q, p);
    let length = dot(d, d).sqrt();
    let n = axis.array().map(f64::from);
    let scale = dot(n, n).sqrt();
    if scale <= 1.0e-12 {
        return up(length);
    }
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    let mut span = length;
    let positive = |a: D, b: D| {
        let area = dot(n, cross(a, b));
        area > 1.0e-12 * scale * (dot(a, a) * dot(b, b)).sqrt()
    };
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let u = delta(a, p);
        let v = delta(b, p);
        if !positive(u, v) || (a != q && b != q && !positive(delta(a, q), delta(b, q))) {
            return up(length);
        }
        let h = dot(n, u) / scale;
        lo = lo.min(h);
        hi = hi.max(h);
        span = span.max(dot(u, u).sqrt());
    }
    let slab = up(length.min(hi - lo + 32. * f64::EPSILON * span));
    // A one-turn fan has a tighter bound. On every intersection of
    // old/new triangles the height difference is affine, so extrema are
    // at a rim vertex, the retired center, or a crossing of two spokes.
    // Ill-conditioned intersections use the slab instead.
    let area = |a, b| dot(n, cross(a, b));
    let height = |a| dot(n, a) / scale;
    let inside = |t: f64| (-1.0e-8..=1.00000001).contains(&t);
    let pivot = height(d);
    let mut turns = 0;
    let mut center = false;
    let mut peak = 0.0f64;
    let eps = 1.0e-7 * span * span * scale;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let u = delta(a, p);
        let v = delta(b, p);
        turns += usize::from(area(d, u) > 0. && area(d, v) <= 0.);
        if a != q && b != q {
            let den = area(delta(a, q), delta(b, q));
            if den < eps {
                return slab;
            }
            let w = [area(u, v) / den, area(v, d) / den, area(d, u) / den];
            if w.into_iter().all(inside) {
                center = true;
                peak = peak.max((w[0] * pivot + w[1] * height(u) + w[2] * height(v)).abs());
            }
        }
        if a == q {
            continue;
        }
        for &r in ring {
            if r == q || r == a {
                continue;
            }
            let edge = delta(r, q);
            let den = area(u, edge);
            if den.abs() < eps {
                // Separated parallel lines cannot meet.
                if area(d, u).abs() <= eps * 2. {
                    return slab;
                }
                continue;
            }
            let t = area(d, edge) / den;
            let s = area(d, u) / den;
            if inside(t) && inside(s) {
                peak = peak.max((t * height(u) - pivot - s * height(edge)).abs());
            }
        }
    }
    if center && turns == 1 {
        slab.min(up(peak + 1.0e-7 * span))
    } else {
        slab
    }
}

fn key(p: V3) -> [u32; 3] {
    p.array().map(|x| if x == 0. { 0 } else { x.to_bits() })
}

/// Only sealed interior samples may move. Protect all unmatched half-edges,
/// including both sides of UV, tangent, hard-normal and material seams.
/// Distinct original positions cannot quantize to the same point.
pub(super) fn compact_page(mesh: &Mesh, original: &[Lineage]) -> Option<(Mesh, Grid, f32)> {
    let mut edges = HashMap::<(u32, u32), (u32, i32)>::new();
    for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let item = edges.entry((u.min(v), u.max(v))).or_default();
            item.0 += 1;
            item.1 += if u < v { 1 } else { -1 };
        }
    }
    let mut fixed = HashSet::new();
    for ((a, b), count) in edges {
        if count != (2, 0) {
            for id in [a, b] {
                fixed.insert(key(mesh.verts[id as usize].p));
            }
        }
    }
    // Normal quantization at a chart boundary would leave a lighting seam
    // when the adjacent page still carries its lossless leaf attributes.
    if mesh
        .verts
        .iter()
        .any(|v| fixed.contains(&key(v.p)) && !super::compact::exact_normal(v.n))
    {
        return None;
    }
    let mut seen = HashMap::with_capacity(mesh.verts.len());
    let mut error = 0.;
    let (page, grid) = Grid::snap_where(mesh, |test| {
        seen.clear();
        let mut worst = 0.0f64;
        for (v, w) in mesh.verts.iter().zip(&test.verts) {
            let from = key(v.p);
            if v.p.array().map(f32::to_bits) != w.p.array().map(f32::to_bits)
                && fixed.contains(&from)
            {
                return false;
            }
            if seen.insert(key(w.p), from).is_some_and(|p| p != from) {
                return false;
            }
            let diff = delta(v.p, w.p);
            worst = worst.max(dot(diff, diff));
        }
        for (&face, &reference) in test.indices.as_chunks::<3>().0.iter().zip(original) {
            let [a, b, c] = face.map(|id| test.verts[id as usize].p);
            if (b - a).cross(c - a).dot(reference.normal) <= 0. {
                return false;
            }
        }
        error = up(worst.sqrt());
        true
    })
    .ok()?;
    Some((page, grid, error))
}
