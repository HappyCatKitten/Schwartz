//! Conservative comparisons for independently authored, rigid UV fallbacks.
//! An index chooses a convenient target face. Tightness depends on that
//! choice. Correctness requires only a witness *on* the target triangle.
use super::{centroid, distance_sq, Face, Index, Mesh, V3};
#[path = "zoom.rs"]
pub(crate) mod zoom;
use std::collections::BTreeMap;

fn normal([a, b, c]: Face) -> V3 {
    (b - a).cross(c - a)
}

fn charts(mesh: &Mesh) -> Result<BTreeMap<u32, Index>, &'static str> {
    let mut groups = BTreeMap::<u32, Vec<Face>>::new();
    for &id in mesh.indices.as_chunks::<3>().0 {
        let v = id.map(|i| mesh.verts[i as usize]);
        let style = v[0].style;
        if v.iter().any(|a| a.style != style) {
            return Err("mixed material on a single triangle");
        }
        let tri = v.map(|a| a.p);
        if normal(tri).len2() <= 1.0e-30 {
            return Err("degenerate face in bounded proxy pair");
        }
        groups.entry(style.to_bits()).or_default().push(tri);
    }
    Ok(groups
        .into_iter()
        .map(|(key, faces)| (key, Index::new(faces)))
        .collect())
}

impl Index {
    // Limit the search to matching orientation and material. Spatially
    // adjacent but oppositely wound sheets are not valid substitutes.
    fn aligned(&self, id: usize, p: V3, n: V3, best: &mut (f32, usize)) {
        let group = self.groups[id];
        if group.child == 0 {
            for j in group.start..group.end {
                let t = self.faces[j];
                if n != V3::default() && normal(t).dot(n) <= 0. {
                    continue;
                }
                let dist = distance_sq(p, t);
                if dist < best.0 {
                    *best = (dist, j);
                }
            }
        } else {
            let a = group.child;
            let b = a + 1;
            let da = self.groups[a].lower_bound(p);
            let db = self.groups[b].lower_bound(p);
            let children = if da <= db {
                [(a, da), (b, db)]
            } else {
                [(b, db), (a, da)]
            };
            for (child, d) in children {
                if d < best.0 {
                    self.aligned(child, p, n, best);
                }
            }
        }
    }

    fn envelope(&self, face: Face, n: V3, target: f32, depth: u8, pad: f32) -> f32 {
        let mut closest = (f32::INFINITY, usize::MAX);
        self.aligned(0, centroid(face), n, &mut closest);
        if !closest.0.is_finite() {
            return f32::INFINITY;
        }
        let other = self.faces[closest.1];
        // Interpolate the three witnesses with the source barycentrics.
        // Convexity bounds the entire face by the worst corner offset.
        let upper = face
            .map(|v| (witness(v, other) - v).len2())
            .into_iter()
            .fold(0., f32::max)
            .sqrt()
            + pad;
        if upper <= target || depth == 0 {
            return upper;
        }
        let [a, b, c] = face;
        let lengths = [(a - b).len2(), (b - c).len2(), (c - a).len2()];
        let i = if lengths[0] >= lengths[1] && lengths[0] >= lengths[2] {
            0
        } else if lengths[1] >= lengths[2] {
            1
        } else {
            2
        };
        let [a, b, c] = [face[i], face[(i + 1) % 3], face[(i + 2) % 3]];
        let mid = (a + b) * 0.5;
        let u = self.envelope([a, mid, c], n, target, depth - 1, pad);
        if u >= upper {
            return upper;
        }
        let v = self.envelope([mid, b, c], n, target, depth - 1, pad);
        // The dyadic split point may round in storage. Enclose both
        // children plus a coordinate-scale allowance for the midpoint.
        upper.min(u.max(v) + pad)
    }
}

fn witness(p: V3, [a, b, c]: Face) -> V3 {
    let u = b - a;
    let v = c - a;
    let n = u.cross(v);
    let s = (p - a).cross(v).dot(n) / n.len2();
    let t = u.cross(p - a).dot(n) / n.len2();
    if s >= 0. && t >= 0. && s + t <= 1. {
        return a + u * s + v * t;
    }
    // Clamping produces an actual point even close to a thin edge.
    let edge = |x: V3, y: V3| {
        let d = y - x;
        x + d * ((p - x).dot(d) / d.len2().max(1.0e-30)).clamp(0., 1.)
    };
    [edge(a, b), edge(b, c), edge(c, a)]
        .into_iter()
        .min_by(|x, y| (*x - p).len2().total_cmp(&(*y - p).len2()))
        .unwrap()
}

pub(crate) fn proxy_bound(source: &Mesh, proxy: &Mesh, goal: f32) -> Result<f32, &'static str> {
    let a = charts(source)?;
    let b = charts(proxy)?;
    if a.is_empty() || !a.keys().eq(b.keys()) {
        return Err("proxy material regions differ");
    }
    let magnitude = source
        .verts
        .iter()
        .chain(&proxy.verts)
        .map(|v| v.p.abs().max_component())
        .fold(0., f32::max);
    let pad = 16. * f32::EPSILON * magnitude;
    let mut bound = 0.0f32;
    for (src, dst) in [(&a, &b), (&b, &a)] {
        for (style, index) in src {
            let target = &dst[style];
            for &t in &index.faces {
                bound = bound.max(target.envelope(t, normal(t), goal, 9, pad));
            }
        }
    }
    if !bound.is_finite() {
        return Err("no matching, consistently oriented fallback surface");
    }
    Ok(bound.next_up())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::{
        math::{v, Y},
        mesh::BASE,
    };

    fn patch() -> Mesh {
        let mut m = Mesh::default();
        for [x, z] in [[0., 0.], [0., 1.], [1., 1.], [1., 0.]] {
            m.vertex(v(x, 0., z), Y, [x, z], BASE);
        }
        m.quad(0, 1, 2, 3);
        m
    }

    #[test]
    fn exact_plate_and_displacement() {
        let a = patch();
        let mut b = patch();
        assert!(proxy_bound(&a, &b, 0.01).unwrap() < 1.0e-4);
        for v in &mut b.verts {
            v.p.y = 0.25;
        }
        let d = proxy_bound(&a, &b, 0.26).unwrap();
        assert!((0.25..0.251).contains(&d));
    }

    #[test]
    fn reject_reversed_missing_and_mixed_surfaces() {
        let a = patch();
        let mut b = patch();
        b.indices.reverse();
        assert!(proxy_bound(&a, &b, 0.01).is_err());
        let mut b = patch();
        b.verts[0].style = 17.;
        assert!(proxy_bound(&a, &b, 0.01).is_err());
        for v in &mut b.verts {
            v.style = 17.;
        }
        assert!(proxy_bound(&a, &b, 0.01).is_err());
    }
}
