//! An open inner shell based on a subdivided octahedron. Integer endpoint
//! pairs let adjacent faces share a rib. Panels are inset to expose the truss.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};
use std::collections::BTreeSet;

const RADIUS: f32 = 59.0;
const FRAME: Finish = Finish(v(0.65, 0.39, 0.15), 10.);
const FOIL: Finish = Finish(v(0.64, 0.485, 0.246), 10.);
const SLATE: Finish = Finish(v(0.18, 0.22, 0.33), 2.);
const COIL: Finish = Finish(v(1., 0.51, 0.19), 3.);
const ENAMEL: Finish = Finish(v(0.47, 0.514, 0.59), 1.);
type Key = [i32; 3];
type Edge = (Key, Key);

fn point([x, y, z]: Key) -> V3 {
    v(x as f32, y as f32, z as f32).norm() * RADIUS
}
fn facet(m: &mut Mesh, edges: &mut BTreeSet<Edge>, corners: [Key; 3]) {
    let [a, b, c] = corners.map(point);
    let at = (a + b + c) * (1. / 3.);
    let n = at.norm();
    // Poles and the shadowed far hemisphere carry more collector tiles.
    let shore = n.z - 0.31 * n.y;
    if shore > 0.88 || (shore > 0.21 && n.y > -0.36 && n.x < 0.52) {
        return;
    }
    let mark = n.y * 4. + n.x * 5. - n.z * 6.2;
    let cover = mark.sin() > 0.08;
    for i in 0..3 {
        let p = corners[i];
        let q = corners[(i + 1) % 3];
        let f = (p.min(q), p.max(q));
        if edges.insert(f) {
            let from = point(p);
            let to = point(q);
            m.tube(from, to, 0.113, 0.113, 5, false, FRAME);
            m.tube(from * 1.011, to * 1.011, 0.064, 0.064, 4, false, SLATE);
            for j in 0..5 {
                let begin = from.lerp(to, j as f32 / 5.);
                let end = from.lerp(to, (j + 1) as f32 / 5.);
                let (s, t) = if j % 2 == 0 {
                    (begin, end * 1.011)
                } else {
                    (end, begin * 1.011)
                };
                m.tube(s, t, 0.043, 0.043, 3, false, ENAMEL);
            }
            if (from.y - to.y).abs() > 0.6 {
                m.tube(
                    from.lerp(to, 0.1) * 1.012,
                    from.lerp(to, 0.58) * 1.012,
                    0.063,
                    0.063,
                    4,
                    false,
                    COIL,
                );
            }
        }
        if cover {
            let u = point(p);
            let v = point(q);
            let lower = u.lerp(at, 0.142);
            let upper = v.lerp(at, 0.142);
            let u2 = u.lerp(at, 0.74);
            let v2 = v.lerp(at, 0.74);
            m.panel([lower, upper, v2, u2], SLATE);
            m.panel([upper, lower, u2, v2], FOIL);
            m.tube(lower, u2, 0.055, 0.055, 4, false, FRAME);
        }
    }
}
pub(super) fn make() -> Mesh {
    const N: i32 = 6;
    let mut m = Mesh::default();
    let mut edges = BTreeSet::new();
    for sx in [-1, 1] {
        for sy in [-1, 1] {
            for sz in [-1, 1] {
                let at = |i: i32, j: i32| [i * sx, j * sy, (N - i - j) * sz];
                for i in 0..N {
                    for j in 0..N - i {
                        facet(&mut m, &mut edges, [at(i, j), at(i + 1, j), at(i, j + 1)]);
                        if i + j + 2 <= N {
                            facet(
                                &mut m,
                                &mut edges,
                                [at(i + 1, j + 1), at(i, j + 1), at(i + 1, j)],
                            );
                        }
                    }
                }
            }
        }
    }
    for k in edges
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .collect::<BTreeSet<Key>>()
    {
        let p = point(k);
        m.tube(p * 0.985, p * 1.018, 0.728, 0.99, 6, true, SLATE);
        m.tube(p * 1.018, p * 1.020, 0.58, 0.58, 6, true, COIL);
    }
    m
}
