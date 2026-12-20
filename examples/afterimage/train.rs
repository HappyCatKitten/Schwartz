//! An electric train with a continuous lofted nose. The
//! front-side seam is tangent to the apron and the straight carriage.
use super::*;

const OYSTER: Finish = Finish(v(0.88, 0.866, 0.796), 8.);
const ENAMEL: Finish = Finish(v(0.82, 0.246, 0.049), 8.);
const CANOPY: Finish = Finish(v(0.103, 0.178, 0.207), 9.);
const HULL: &[[f32; 3]] = &[
    [0.31, 1.77, -0.79],
    [0.34, 1.83, -0.69],
    [0.45, 1.89, -0.59],
    [0.56, 1.96, -0.41],
    [0.62, 2.0, -0.32],
    [0.68, 2.04, -0.23],
    [0.86, 2.086, -0.12],
    [1.14, 2.107, -0.048],
    [1.33, 2.11, -0.019],
    [1.49, 2.107, -0.012],
    [1.62, 2.104, -0.018],
    [1.79, 2.095, -0.054],
    [1.91, 2.08, -0.126],
    [2.012, 2.064, -0.237],
    [2.16, 2.03, -0.43],
    [2.67, 1.977, -1.06],
    [3.1, 1.898, -1.42],
    [3.25, 1.837, -1.544],
    [3.39, 1.728, -1.665],
    [3.53, 1.596, -1.775],
    [3.65, 1.34, -1.874],
    [3.73, 0.91, -1.97],
    [3.75, 0.41, -2.05],
    [3.755, 0.004, -2.08],
];
fn profile(y: f32) -> (f32, f32) {
    let pair = HULL
        .windows(2)
        .find(|xs| y <= xs[1][0])
        .unwrap_or(&HULL[HULL.len() - 2..]);
    let [a, b] = [pair[0], pair[1]];
    let t = (y - a[0]) / (b[0] - a[0]);
    (mix(a[1], b[1], t), mix(a[2], b[2], t))
}
fn front(y: f32, u: f32, offset: f32) -> V3 {
    let (w, z) = profile(y);
    let (s, c) = u.sin_cos();
    v((w + offset) * s, y, -3.1 + (3.1 + z + offset) * c)
}
fn normal(y: f32, u: f32) -> V3 {
    let du = front(y, u + 0.0008, 0.) - front(y, u - 0.0008, 0.);
    let dy = front(y + 0.001, u, 0.) - front(y - 0.001, u, 0.);
    du.cross(dy).norm()
}
#[allow(clippy::too_many_arguments)]
fn patch(m: &mut Mesh, y0: f32, y1: f32, u0: f32, u1: f32, offset: f32, steps: usize, f: Finish) {
    let n = 1 + steps as u32;
    for y in [y0, y1] {
        for j in 0..=steps {
            let u = mix(u0, u1, j as f32 / steps as f32);
            let k = m.vertex(front(y, u, offset), normal(y, u), [u, y], f);
            if j > 0 && y == y1 {
                m.quad(k - n - 1, k - n, k, k - 1);
            }
        }
    }
}

fn shell() -> Mesh {
    let mut m = Mesh::default();
    for pair in HULL.windows(2) {
        let y = pair[0][0];
        let top = pair[1][0];
        let f = if y < 0.56 {
            DARK
        } else if y < 0.68 {
            ENAMEL
        } else if y < 1.33 {
            OYSTER
        } else if y < 1.79 {
            CANOPY
        } else if y < 2.012 {
            OYSTER
        } else if y < 3.25 {
            CANOPY
        } else if y < 3.39 {
            ENAMEL
        } else {
            OYSTER
        };
        patch(&mut m, y, top, -PI * 0.5, PI * 0.5, 0., 64, f);
        let width = pair[0][1];
        let other = pair[1][1];
        for s in [-1., 1.] {
            let a = v(width * s, y, -3.1);
            let b = v(other * s, top, -3.1);
            let axis = Z * (-14.4 * s);
            let off = if s > 0. { Z * (-14.4) } else { ZERO };
            m.panel([a + off, b + off, b + off - axis, a + off - axis], f);
        }
    }
    for (a, b, f) in [
        (1.275, 1.306, ENAMEL),
        (1.307, 1.327, DARK),
        (1.797, 1.827, DARK),
        (2.017, 2.064, INK),
        (3.183, 3.239, INK),
    ] {
        patch(&mut m, a, b, -PI * 0.5, PI * 0.5, 0.007, 58, f);
    }
    for i in [0., -0.81, 0.81, -1.44, 1.44] {
        for pair in HULL[13..18].windows(2) {
            patch(
                &mut m,
                pair[0][0],
                pair[1][0],
                i - 0.015,
                i + 0.015,
                0.014,
                2,
                DARK,
            );
        }
    }
    m
}
fn service() -> Mesh {
    let mut m = Mesh::default();
    for y in [0.484, 0.557, 0.72, 1.262, 1.826, 3.386] {
        patch(&mut m, y, y + 0.018, -PI * 0.5, PI * 0.5, 0.012, 70, STEEL);
    }
    for side in [-1., 1.] {
        let mut section = |lo: f32, hi: f32, a: f32, b: f32, offset: f32, f: Finish| {
            let (a, b) = if side > 0. { (a, b) } else { (-b, -a) };
            patch(&mut m, lo, hi, a, b, offset, 16, f);
        };
        section(1.435, 1.683, 0.315, 0.964, 0.022, INK);
        section(1.442, 1.484, 0.315, 0.969, 0.028, CREAM);
        for i in 0..7 {
            let u = 0.351 + i as f32 * 0.092;
            section(
                1.514,
                1.635,
                u,
                u + 0.082,
                0.034,
                if i < 2 { CREAM } else { WHITE },
            );
            section(1.642, 1.658, u, u + 0.082, 0.036, STEEL);
        }
        section(1.496, 1.546, 1.022, 1.46, 0.027, RED);
        section(0.824, 1.053, 0.56, 0.779, 0.028, DARK);
        for i in 0..5 {
            let y = 0.846 + i as f32 * 0.038;
            section(y, y + 0.014, 0.566, 0.774, 0.042, STEEL);
        }
        section(0.39, 0.426, 0.46, 1.55, 0.14, WHITE);
        section(0.722, 0.74, 0.397, 1.43, 0.03, scale(GOLD, 0.73));
        for x in [0.9, 1.3, 1.67] {
            let p = v(x * side, 3.17, -2.18);
            m.cuboid(p, v(0.074, 0.05, 0.66), WHITE);
        }
        let arm = front(2.07, side * 0.16, 0.07);
        let blade = front(2.37, side * 0.65, 0.06);
        m.rod(arm, blade, 0.018, 6, STEEL);
        m.rod(blade - 0.18 * X, blade + 0.18 * X, 0.015, 6, INK);
        for y in [0.56, 0.66, 1.29, 1.798, 3.39] {
            let x = (profile(y).0 + 0.01) * side;
            m.cuboid(
                v(x, y, -10.31),
                v(0.025, 0.025, 14.4),
                if y == 0.66 { GOLD } else { STEEL },
            );
        }
        for i in 0..6 {
            let z = -3.22 - 2.37 * i as f32;
            m.cuboid(v(side * 2.08, 1.947, z), v(0.06, 2.55, 0.09), STEEL);
            m.cuboid(v(side * 2.06, 2.47, z - 1.11), v(0.051, 1.29, 2.07), DARK);
            m.cuboid(
                v(side * 2.095, 2.946, z - 1.11),
                v(0.021, 0.077, 1.93),
                scale(CREAM, 0.61),
            );
            m.cuboid(
                v(side * 2.095, 2.28, z - 1.11),
                v(0.021, 0.51, 1.93),
                scale(WHITE, 0.128),
            );
            m.cuboid(v(side * 2.115, 2.44, z - 1.11), v(0.024, 1.25, 0.04), STEEL);
            for j in 0..5 {
                m.cuboid(
                    v(side * 2.114, 0.95, z - 0.22 - j as f32 * 0.079),
                    v(0.023, 0.203, 0.037),
                    INK,
                );
            }
        }
    }
    // Cast bezels, docking coupling and route insignia.
    let p = v(0., 1.565, 0.018);
    wheel(&mut m, p, 0.143, 0.029, 0.026, BRASS);
    wheel(&mut m, p + Z * 0.018, 0.12, 0.021, 0.022, GOLD);
    stroke(
        &mut m,
        p - v(0.106, 0.022, -0.04),
        p + v(0.106, 0.022, 0.04),
        0.024,
        0.02,
        CREAM,
    );
    m.cuboid(v(0., 0.606, -0.238), v(0.84, 0.376, 0.64), INK);
    m.cuboid(v(0., 0.596, 0.076), v(0.768, 0.24, 0.055), STEEL);
    m.cuboid(v(0., 0.586, 0.124), v(0.448, 0.164, 0.081), DARK);
    for x in [-0.323, 0.323] {
        m.rod(v(x, 0.606, 0.095), v(x, 0.606, 0.147), 0.063, 8, BRASS);
    }
    let start = m.verts.len();
    label(
        &mut m,
        v(0., 1.058, 0.),
        "AURORA",
        0.127,
        scale(CREAM, 0.148),
    );
    for vert in &mut m.verts[start..] {
        let u = (vert.p.x / profile(vert.p.y).0).asin();
        vert.p = front(vert.p.y, u, vert.p.z + 0.009);
        vert.n = Quat::axis(Y, u).rotate(vert.n);
    }
    for s in [-1., 1.] {
        for i in 0..4 {
            let a = front(0.946 + 0.078 * i as f32, s * 0.422, 0.014);
            m.rod(a - Z * 0.019, a + Z * 0.017, 0.012, 7, STEEL);
        }
        let u = s * 0.853;
        patch(&mut m, 0.858, 1.27, u - 0.007, u + 0.007, 0.016, 1, DARK);
        patch(&mut m, 1.283, 1.323, u - 0.05, u + 0.05, 0.021, 3, TRIM);
        let p = front(1.954, s * 0.548, 0.01);
        m.rod(p, p + v(0.06 * s, 0.044, 0.038), 0.021, 6, DARK);
    }
    m
}

pub(super) fn build(l: &mut Level) -> Result<(), String> {
    let nose = v(track::LINE, 0.576, -5.22);
    track::build(l, nose)?;
    batch(l, shell(), &[nose], 0.215, 0.39, 0.)?;
    lit(l, service(), &[nose])?;
    for side in [-1., 1.] {
        point(
            l,
            nose + v(1.585 * side, 0.37, -0.77),
            v(0.297, 0.65, 1.),
            1.8,
            2.73,
        )?;
    }
    panel(
        l,
        nose + v(-1.49, 3.59, 3.82),
        v(-31., -17., 0.),
        [2.37, 0.51],
        v(0.79, 0.94, 1.),
        65.,
        9.,
    )?;
    panel(
        l,
        nose + v(-3.23, 1.76, -0.88),
        v(-8., -89., 0.),
        [3.57, 0.31],
        v(1., 0.573, 0.263),
        6.2,
        4.4,
    )?;
    panel(
        l,
        nose + v(1.72, 0.72, 1.56),
        v(-12., 28., 0.),
        [1.4, 0.16],
        v(0.557, 0.76, 1.),
        4.48,
        4.7,
    )?;
    point(l, nose + v(-1.43, 0.32, 0.43), v(1., 0.58, 0.23), 1.2, 3.81)?;
    point(
        l,
        nose + v(-0.61, 0.145, 1.18),
        v(0.699, 0.867, 1.),
        5.1,
        4.77,
    )?;
    Ok(())
}
