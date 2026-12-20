//! An open inner shell based on a subdivided octahedron. Integer endpoint
//! pairs let adjacent faces share a rib. The trusses leave the corona visible.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};
use std::collections::BTreeSet;

const RADIUS: f32 = 59.0;
const FRAME: Finish = Finish(v(0.27, 0.25, 0.227), 10.);
const SLATE: Finish = Finish(v(0.145, 0.158, 0.163), 2.);
const COIL: Finish = Finish(v(0.814, 0.498, 0.26), 3.);
const ENAMEL: Finish = Finish(v(0.256, 0.282, 0.324), 1.);
type Key = [i32; 3];
type Edge = (Key, Key);

fn point([x, y, z]: Key) -> V3 {
    v(x as f32, y as f32, z as f32).norm() * RADIUS
}
fn facet(m: &mut Mesh, edges: &mut BTreeSet<Edge>, corners: [Key; 3]) {
    let [a, b, c] = corners.map(point);
    let at = (a + b + c) * (1. / 3.);
    let n = at.norm();
    // A gap in the shell keeps the near side of the star clear.
    let shore = n.z - 0.31 * n.y;
    if shore > 0.88 || (shore > 0.21 && n.y > -0.36 && n.x < 0.52) {
        return;
    }
    for i in 0..3 {
        let p = corners[i];
        let q = corners[(i + 1) % 3];
        let f = (p.min(q), p.max(q));
        if edges.insert(f) {
            let from = point(p);
            let to = point(q);
            m.tube(from, to, 0.057, 0.057, 5, false, FRAME);
            m.tube(from * 1.011, to * 1.011, 0.046, 0.046, 4, false, SLATE);
            for j in 0..5 {
                let begin = from.lerp(to, j as f32 / 5.);
                let end = from.lerp(to, (j + 1) as f32 / 5.);
                let (s, t) = if j % 2 == 0 {
                    (begin, end * 1.011)
                } else {
                    (end, begin * 1.011)
                };
                m.tube(s, t, 0.027, 0.027, 3, false, ENAMEL);
            }
            if (from.y - to.y).abs() > 0.6 {
                m.tube(
                    from.lerp(to, 0.1) * 1.012,
                    from.lerp(to, 0.175) * 1.012,
                    0.035,
                    0.035,
                    4,
                    false,
                    COIL,
                );
            }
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
        m.tube(p * 0.985, p * 1.018, 0.538, 0.398, 6, true, SLATE);
        m.tube(p * 1.018, p * 1.020, 0.172, 0.172, 6, true, COIL);
    }
    m
}
