//! Pavement details, built in the same local metres as storefront::shop.
//! Close service work stays on the right jamb. The doorway at x = -2.9
//! and the walking line between the goods and kerb stay clear.
use schwartz::{
    math::{v, Quat, TAU, V3, X, Y, Z},
    mesh::{Finish, Mesh},
};

const TAR: Finish = Finish(v(0.048, 0.057, 0.083), 5.);
const STEEL: Finish = Finish(v(0.228, 0.272, 0.359), 2.);
const CHROME: Finish = Finish(v(0.59, 0.67, 0.696), 2.);
const PRIMER: Finish = Finish(v(0.343, 0.147, 0.062), 5.);
const TEAL: Finish = Finish(v(0.067, 0.448, 0.372), 1.);
const RED: Finish = Finish(v(0.876, 0.112, 0.053), 1.);
const OCHRE: Finish = Finish(v(0.978, 0.571, 0.101), 1.);
const BIRCH: Finish = Finish(v(0.607, 0.308, 0.149), 5.);
const PEARL: Finish = Finish(v(0.822, 0.817, 0.693), 5.);
const PEACH: Finish = Finish(v(0.97, 0.523, 0.153), 3.);
const AQUA: Finish = Finish(v(0.037, 0.768, 1.), 3.);
const ROSE: Finish = Finish(v(1., 0.046, 0.281), 3.);
const MINT: Finish = Finish(v(0.026, 0.94, 0.48), 3.);
const FLOOR: f32 = 0.139;

fn plate(m: &mut Mesh, p: V3, width: f32, height: f32, f: Finish) {
    let a = X * (width * 0.5);
    let b = Y * (height * 0.5);
    m.panel([p - a - b, p + a - b, p + a + b, p - a + b], f);
}
fn floor(m: &mut Mesh, p: V3, width: f32, depth: f32, f: Finish) {
    let a = X * (width * 0.5);
    let b = Z * (depth * 0.5);
    m.panel([p - a + b, p + a + b, p + a - b, p - a - b], f);
}
fn line(m: &mut Mesh, a: V3, b: V3, r: f32, f: Finish) {
    m.tube(a, b, r, r, 5, false, f);
}

fn bollard(m: &mut Mesh, x: f32, light: Finish, coat: Finish) {
    let at = |y| v(x, y, 2.184);
    // Each course shares an edge with the next, including the two
    // shoulders. A scuffed cast foot gives way to reflective enamel.
    let mut prev = (FLOOR, 0.154);
    for (y, r, f) in [
        (0.201, 0.154, STEEL),
        (0.237, 0.097, CHROME),
        (0.293, 0.091, PRIMER),
        (0.676, 0.084, coat),
        (0.708, 0.084, TAR),
        (0.749, 0.084, light),
        (0.792, 0.084, STEEL),
        (0.805, 0.084, light),
        (0.851, 0.083, STEEL),
        (0.885, 0.058, CHROME),
    ] {
        m.tube(at(prev.0), at(y), prev.1, r, 8, false, f);
        prev = (y, r);
    }
    m.rod(at(0.885), at(0.894), 0.058, 8, TAR);
    for sign in [-1., 1.] {
        m.rod(
            at(0.197) + X * (sign * 0.121),
            at(0.229) + X * (sign * 0.121),
            0.016,
            5,
            STEEL,
        );
    }
    for i in 0..4 {
        let y = 0.331 + i as f32 * 0.083;
        let size = 0.026 + (i % 3) as f32 * 0.018;
        plate(
            m,
            at(y) + Z * (0.092 - i as f32 * 0.001),
            size,
            0.006,
            PRIMER,
        );
        plate(
            m,
            at(y + 0.006) + Z * (0.092 - i as f32 * 0.001),
            size * 0.48,
            0.004,
            CHROME,
        );
    }
}

fn access(m: &mut Mesh, i: usize) {
    let s = if i.is_multiple_of(2) { 1. } else { -1. };
    let p = v(0.63 * s, FLOOR + 0.004, 2.189);
    floor(m, p, 0.813, 0.402, TAR);
    floor(m, p + Y * 0.005, 0.774, 0.368, STEEL);
    for j in -5..=5 {
        for sign in [-1., 1.] {
            floor(
                m,
                p + v(j as f32 * 0.065, 0.009, sign * 0.084),
                0.041,
                0.136,
                TAR,
            );
        }
    }
    if i.is_multiple_of(3) {
        let q = v(-1.178 * s, FLOOR + 0.002, 1.423);
        for (dy, r, f) in [(0., 0.324, TAR), (0.006, 0.292, STEEL)] {
            m.rod(q + Y * dy, q + Y * (dy + 0.006), r, 16, f);
        }
        for j in -4..=4 {
            let z = j as f32 * 0.052;
            let w = (0.263_f32.powi(2) - z * z).sqrt() * 2.;
            floor(m, q + v(0., 0.017, z), w, 0.017, TAR);
        }
    }
    // Long scored concrete joints, set just above the curved sidewalk.
    for j in -3..=3 {
        floor(
            m,
            v(j as f32 * 1.12, FLOOR + 0.002, 1.478),
            0.009,
            1.764,
            TAR,
        );
    }
}

fn services(m: &mut Mesh, i: usize, light: Finish) {
    let s = if i.is_multiple_of(2) { 1. } else { -1. };
    for k in 0..3 {
        let x = 3.707 + k as f32 * 0.089;
        line(
            m,
            v(x, FLOOR, 0.624),
            v(x, 3.051, 0.624),
            [0.027, 0.039, 0.022][k],
            [STEEL, CHROME, PRIMER][k],
        );
    }
    for y in [0.329, 0.883, 1.847, 2.884] {
        m.cuboid(v(3.796, y, 0.572), v(0.336, 0.055, 0.217), STEEL);
        plate(m, v(3.796, y, 0.685), 0.249, 0.011, CHROME);
    }
    // Cable bundle sagging between standoffs under the canopy.
    for j in 0..2 {
        let at = |t: f32| {
            v(
                (3.83 - 2.716 * t) * s,
                3.05 - (0.98 - 0.279 * j as f32) * t * (1. - t),
                0.683 + 0.064 * j as f32,
            )
        };
        for k in 0..7 {
            line(m, at(k as f32 / 7.), at((k + 1) as f32 / 7.), 0.015, TAR);
        }
        m.cuboid(at(0.497), v(0.03, 0.067, 0.054), CHROME);
    }
    let y = 1.334 + 0.054 * (i % 4) as f32;
    let q = v(3.743, y, 0.778);
    m.cuboid(q, v(0.416, 0.514, 0.277), STEEL);
    plate(m, q + Z * 0.145, 0.368, 0.468, TAR);
    m.rod(
        q + v(0., 0.053, 0.146),
        q + v(0., 0.053, 0.199),
        0.134,
        12,
        CHROME,
    );
    m.rod(
        q + v(0., 0.053, 0.2),
        q + v(0., 0.053, 0.206),
        0.107,
        12,
        PEARL,
    );
    let needle = q + v(0., 0.022, 0.212);
    line(m, needle, needle + v(s * 0.059, 0.069, 0.), 0.008, RED);
    for j in -2..=2 {
        plate(
            m,
            q + v(j as f32 * 0.051, -0.149, 0.151),
            0.032,
            0.045,
            if j < 1 { light } else { CHROME },
        );
    }

    // Ribbed disconnect box with a tiny status lamp and inspection sticker.
    let a = v(3.577, 2.322, 0.71);
    m.cuboid(
        a,
        v(0.751, 0.611, 0.348),
        if i % 3 == 2 { TEAL } else { STEEL },
    );
    m.cuboid(a + Y * 0.315, v(0.778, 0.031, 0.41), CHROME);
    plate(m, a + Z * 0.178, 0.678, 0.537, TAR);
    plate(m, a + v(0.21, 0., 0.185), 0.21, 0.496, CHROME);
    plate(m, a + v(0.21, 0.13, 0.189), 0.159, 0.119, OCHRE);
    plate(m, a + v(0.21, 0.13, 0.195), 0.124, 0.021, TAR);
    plate(m, a + v(0.21, -0.154, 0.196), 0.038, 0.038, light);
    for k in -4..=4 {
        let p = a + v(-0.122, 0.048 * k as f32, 0.198);
        let x = X * 0.185;
        let y = Y * 0.014 - Z * 0.023;
        m.panel([p - x - y, p + x - y, p + x + y, p - x + y], CHROME);
    }
}

// One wheel section sweeps around the axle. Each quad spans a strip of
// rubber sidewall, chrome rim or tread. A second spoke set catches glints.
fn wheel(m: &mut Mesh, c: V3) {
    let radial = |i: usize| {
        let (s, k) = (TAU * i as f32 / 24.).sin_cos();
        v(k, s, 0.)
    };
    for i in 0..24 {
        let (a, b) = (radial(i), radial(i + 1));
        for (r, z, r1, z1, f) in [
            (0.322, -0.023, 0.322, 0.023, TAR),
            (0.322, 0.023, 0.293, 0.019, TAR),
            (0.293, 0.019, 0.279, 0.015, CHROME),
            (0.279, 0.015, 0.279, -0.021, STEEL),
            (0.279, -0.021, 0.322, -0.023, TAR),
        ] {
            m.panel(
                [
                    c + a * r + Z * z,
                    c + b * r + Z * z,
                    c + b * r1 + Z * z1,
                    c + a * r1 + Z * z1,
                ],
                f,
            );
        }
        if i.is_multiple_of(2) {
            let d = Z.cross(a) * 0.004;
            m.panel([c - d, c + a * 0.29 - d, c + a * 0.29 + d, c + d], CHROME);
        }
    }
    m.rod(c - Z * 0.051, c + Z * 0.051, 0.037, 8, STEEL);
}

fn bicycle(m: &mut Mesh, light: Finish) {
    let first = m.verts.len();
    let rear = v(-0.516, 0.322, 0.);
    let fork = v(0.526, 0.322, 0.);
    wheel(m, rear);
    wheel(m, fork);
    let crank = v(-0.117, 0.264, 0.);
    let seat = v(-0.27, 0.771, 0.);
    let bars = v(0.342, 0.801, 0.);
    for (p, q) in [
        (rear, crank),
        (rear, seat),
        (crank, seat),
        (fork, bars),
        (seat, bars),
        (crank, bars),
    ] {
        line(m, p, q, 0.022, TEAL);
    }
    line(m, seat, seat + Y * 0.144, 0.018, CHROME);
    m.cuboid(seat + Y * 0.142, v(0.216, 0.051, 0.147), BIRCH);
    m.cuboid(seat + v(-0.113, 0.147, 0.), v(0.016, 0.033, 0.103), ROSE);
    line(m, bars, bars + Y * 0.162, 0.022, CHROME);
    m.rod(
        bars + v(0., 0.156, -0.26),
        bars + v(0., 0.156, 0.26),
        0.017,
        6,
        STEEL,
    );
    for s in [-1., 1.] {
        m.rod(
            bars + v(0., 0.156, s * 0.177),
            bars + v(0., 0.156, s * 0.296),
            0.028,
            6,
            TAR,
        );
        line(
            m,
            crank,
            crank + v(s * 0.127, s * 0.084, s * 0.053),
            0.012,
            CHROME,
        );
        m.cuboid(
            crank + v(s * 0.127, s * 0.084, s * 0.113),
            v(0.071, 0.031, 0.122),
            TAR,
        );
    }
    m.rod(crank + Z * 0.039, crank + Z * 0.062, 0.081, 9, STEEL);
    line(m, rear + Y * 0.056, crank + v(0., 0.066, 0.061), 0.008, TAR);
    line(
        m,
        rear - Y * 0.031,
        crank + v(0., -0.069, 0.061),
        0.008,
        TAR,
    );
    m.cuboid(bars + X * 0.048, v(0.099, 0.064, 0.079), light);
    // The stand on the wall side meets the footway after the frame leans.
    line(m, crank, v(-0.253, 0.049, -0.202), 0.012, CHROME);
    for c in [rear, fork] {
        plate(m, c + v(0., 0.181, 0.021), 0.021, 0.071, OCHRE);
    }
    let lean = Quat::axis(X, -0.229);
    for vertex in &mut m.verts[first..] {
        vertex.p = lean.rotate(vertex.p) + v(1.944, FLOOR + 0.006, 0.761);
        vertex.n = lean.rotate(vertex.n);
    }
}
fn chest(m: &mut Mesh, light: Finish) {
    let p = v(2.747, 0.621, 0.839);
    for s in [-1., 1.] {
        m.rod(
            p + v(s * 0.341, -0.384, -0.182),
            p + v(s * 0.341, -0.384, 0.196),
            0.097,
            8,
            TAR,
        );
    }
    m.cuboid(p, v(0.944, 0.626, 0.503), RED);
    m.cuboid(p + Y * 0.332, v(0.979, 0.051, 0.542), STEEL);
    for i in -2..=2 {
        let q = p + v(0., 0.109 * i as f32, 0.258);
        plate(m, q, 0.882, 0.016, TAR);
        m.cuboid(q - Y * 0.033, v(0.792, 0.022, 0.042), CHROME);
    }
    m.rod(p + Y * 0.35, p + Y * 0.552, 0.058, 8, TAR);
    m.tube(p + Y * 0.397, p + Y * 0.462, 0.059, 0.059, 8, false, light);
}

fn groceries(m: &mut Mesh, light: Finish, shop: usize) {
    let paint = match shop {
        0 => TEAL,
        3 => RED,
        _ => BIRCH,
    };
    for k in 0..2 {
        let x = 2.886 - 0.058 * k as f32;
        let p = v(x, 0.283 + k as f32 * 0.29, 0.832);
        m.cuboid(p, v(0.704, 0.284, 0.431), paint);
        for y in [-0.124, 0.122] {
            m.cuboid(
                p + Y * y,
                v(0.746, 0.035, 0.463),
                if shop == 4 { BIRCH } else { STEEL },
            );
        }
        plate(m, p + Z * 0.221, 0.216, 0.061, TAR);
        for j in -2..=2 {
            plate(
                m,
                p + v(j as f32 * 0.138, -0.088, 0.221),
                0.112,
                0.017,
                PEARL,
            );
        }
    }
    if shop == 4 {
        for j in 0..17 {
            let t = TAU * j as f32 / 17.;
            let a = v(t.cos(), 0., t.sin());
            let start = v(2.801, 0.708, 0.842) + a * 0.097;
            let tip = start + a * (0.133 + 0.089 * t.cos()) + Y * (0.319 + (3. * t).sin() * 0.182);
            let d = Y.cross(a) * 0.041;
            let mid = (start + tip) * 0.5 + Y * 0.086;
            let f = if j % 3 == 0 {
                TEAL
            } else {
                Finish(v(0.31, 0.59, 0.193), 5.)
            };
            m.panel([start, mid - d, tip, mid + d], f);
            m.panel([start, mid + d, tip, mid - d], f);
        }
    } else {
        for j in -2..=2 {
            let a = v(2.821 + j as f32 * 0.119, 0.716, 0.812);
            m.tube(a, a + Y * 0.153, 0.047, 0.047, 7, false, STEEL);
            m.rod(a + Y * 0.15, a + Y * 0.224, 0.022, 6, PRIMER);
            m.tube(
                a + Y * 0.05,
                a + Y * 0.115,
                0.049,
                0.049,
                7,
                false,
                if j % 2 == 0 { light } else { PEARL },
            );
        }
    }
}

fn locker(m: &mut Mesh, light: Finish, i: usize) {
    let p = v(2.714, FLOOR + 0.467, if i == 7 { 1.127 } else { 0.801 });
    let coat = if i == 7 { TEAL } else { STEEL };
    m.cuboid(p, v(0.652, 0.934, 0.416), coat);
    m.cuboid(p + Y * 0.456, v(0.691, 0.068, 0.449), TAR);
    m.cuboid(p + Y * 0.479, v(0.711, 0.033, 0.48), CHROME);
    plate(m, p + Z * 0.216, 0.579, 0.769, TAR);
    plate(m, p + v(0., -0.135, 0.221), 0.542, 0.451, coat);
    plate(m, p + v(0., 0.334, 0.225), 0.489, 0.046, light);
    if i == 7 {
        for s in [-1., 1.] {
            let q = p + v(s * 0.139, 0.224, 0.226);
            m.rod(q, q + Z * 0.03, 0.081, 10, CHROME);
            m.rod(q + Z * 0.031, q + Z * 0.034, 0.064, 10, TAR);
            plate(
                m,
                q - Y * 0.155,
                0.128,
                0.034,
                if s < 0. { RED } else { PEARL },
            );
        }
    } else {
        for j in -3..=3 {
            let h = [0.102, 0.069, 0.123, 0.091, 0.049, 0.074, 0.113][(j + 3) as usize];
            plate(
                m,
                p + v(j as f32 * 0.062, 0.137 + h * 0.5, 0.226),
                0.036,
                h,
                light,
            );
        }
        for j in 0..3 {
            let a = p + v(-0.15 + j as f32 * 0.091, -0.061, 0.23);
            m.rod(a, a + Z * 0.028, 0.029, 6, [RED, TEAL, OCHRE][j as usize]);
        }
    }
    for j in 0..4 {
        plate(
            m,
            p + v(0., -0.301 + j as f32 * 0.033, 0.227),
            0.421,
            0.017,
            TAR,
        );
    }
}

pub(super) fn detail(variant: usize) -> Mesh {
    let i = variant % 8;
    let light = [AQUA, ROSE, PEACH, PEACH, MINT, ROSE, AQUA, MINT][i];
    let mut m = Mesh::default();
    let coat = [STEEL, STEEL, OCHRE, RED, STEEL, STEEL, OCHRE, STEEL][i];
    for s in [-1., 1.] {
        bollard(&mut m, s * (1.67 + (i % 3) as f32 * 0.087), light, coat);
    }
    access(&mut m, i);
    services(&mut m, i, light);
    match i {
        0 | 3 | 4 => groceries(&mut m, light, i),
        1 | 6 => bicycle(&mut m, light),
        2 => chest(&mut m, light),
        _ => locker(&mut m, light, i),
    }
    m
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curb_keeps_the_entrance_and_road_clear() {
        let mut triangles = 0;
        for i in 0..8 {
            let m = detail(i);
            triangles += m.indices.len() / 3;
            for x in &m.verts {
                let p = x.p;
                assert!(p.finite() && x.n.finite());
                assert!(
                    p.x.abs() < 4. && p.z > 0. && p.z < 2.4 && p.y > FLOOR - 0.002 && p.y < 3.08
                );
                assert!(
                    p.x < -3.58 || p.x > -2.05 || p.y < 0.177 || p.y > 2.71,
                    "doorway {i}"
                );
            }
            for &[a, b, c] in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = [a, b, c].map(|j| m.verts[j as usize].p);
                assert!((b - a).cross(c - a).len() > 1e-8);
            }
        }
        assert!(triangles <= 8 * 1_600, "{triangles} street triangles");
    }
}
