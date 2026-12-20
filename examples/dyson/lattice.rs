//! An open inner shell based on a subdivided octahedron. Integer endpoint
//! pairs let adjacent faces share a rib. The trusses leave the corona visible.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};
use std::collections::BTreeSet;

const RADIUS: f32 = 59.0;
const FRAME: Finish = Finish(v(0.292, 0.241, 0.191), 13.);
const SLATE: Finish = Finish(v(0.156, 0.173, 0.194), 13.);
const COIL: Finish = Finish(v(0.478, 0.292, 0.145), 3.);
const ENAMEL: Finish = Finish(v(0.173, 0.208, 0.24), 1.);
type Key = [i32; 3];
type Edge = (Key, Key);

fn point([x, y, z]: Key) -> V3 {
    v(x as f32, y as f32, z as f32).norm() * RADIUS
}
// A round wire can reflect the entire stellar disk into one pixel. Use a
// folded box section with flat, radial flanges and a matte thermal coating.
// Its open ends are embedded in the junction collars at both ends.
fn girder(m: &mut Mesh, a: V3, b: V3, half_width: V3, half_depth: V3, finish: Finish) {
    for s in [-1., 1.] {
        let w = half_width * s;
        let h = half_depth * s;
        m.panel([a + w + h, a - w + h, b - w + h, b + w + h], finish);
        m.panel([a + w - h, a + w + h, b + w + h, b + w - h], SLATE);
    }
}

fn rib(m: &mut Mesh, a: V3, b: V3) {
    let up = (a + b).norm();
    let side = up.cross((b - a).norm());
    let top = up * 0.638;
    girder(m, a, b, side * 0.127, up * 0.106, FRAME);
    girder(m, a + top, b + top, side * 0.087, up * 0.07, SLATE);
    // Flat diagonal webs bridge the two rails. The two faces share a
    // normal axis across the whole bay, even on the close pass.
    for j in 0..5 {
        let p = a.lerp(b, j as f32 / 5.);
        let q = a.lerp(b, (j + 1) as f32 / 5.);
        let (lo, hi) = if j % 2 == 0 {
            (p, q + top)
        } else {
            (q, p + top)
        };
        let mut web = [
            lo - side * 0.059,
            lo + side * 0.059,
            hi + side * 0.059,
            hi - side * 0.059,
        ];
        m.panel(web, ENAMEL);
        web.reverse();
        m.panel(web, ENAMEL);
    }
    if (a.y - b.y).abs() > 0.6 {
        let lamp = |t| a.lerp(b, t) + top + up * 0.078;
        let w = side * 0.078;
        m.panel(
            [
                lamp(0.084) - w,
                lamp(0.21) - w,
                lamp(0.21) + w,
                lamp(0.084) + w,
            ],
            COIL,
        );
    }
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
            rib(m, point(p), point(q));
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
        m.tube(p * 1.018, p * 1.020, 0.254, 0.254, 6, true, COIL);
    }
    m
}
