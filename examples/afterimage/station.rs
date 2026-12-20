//! Repeated bays keep the terminal cheap to store. The clock, platform
//! furniture, conduits, sleepers and signs are separate from the roof castings.
use super::*;

fn structural_bay() -> Mesh {
    let mut m = Mesh::default();
    let c = Y * 3.46;
    // A ribbed barrel vault with an enamel strip along each soffit.
    for (z, w, d, rx, f) in [
        (0., 0.21, 0.26, 7.53, DARK),
        (0.134, 0.048, 0.032, 7.52, STEEL),
        (0.134, 0.035, 0.038, 7.36, BRASS),
        (-0.145, 0.039, 0.045, 7.39, STEEL),
        (0.0, 0.093, 0.37, 7.31, TILE),
        (0.0, 0.031, 0.19, 7.20, scale(WHITE, 0.61)),
        (-0.355, 0.045, 0.086, 7.56, TRIM),
        (-0.421, 0.09, 0.04, 7.55, DARK),
        (-1.71, 0.078, 0.12, 7.6, STEEL),
    ] {
        arch(&mut m, c + Z * z, rx, rx - 3.20, w, d, 0., PI, 44, f);
    }
    for k in 0..36 {
        let at = |i: f32| {
            let (s, c) = (PI * i / 36.).sin_cos();
            v(c * 7.67, 3.46 + s * 4.47, 0.)
        };
        let a = at(k as f32 + 0.036);
        let b = at(k as f32 + 0.964);
        let cap = if (15..=20).contains(&k) {
            scale(WHITE, 0.17)
        } else {
            scale(TILE, 0.47 + 0.10 * (k % 3) as f32)
        };
        m.panel([a, b, b - 3.3 * Z, a - 3.3 * Z], cap);
        let f = if k == 15 || k == 21 { BRASS } else { STEEL };
        m.cuboid(at(k as f32) - Z * 1.65, v(0.045, 0.082, 3.30), f);
    }
    for side in [-1., 1.] {
        let x = side * 7.34;
        for (off, y, w, h, d, f) in [
            (0., 1.97, 0.46, 3.94, 0.39, TILE),
            (-0.22, 2.1, 0.16, 3.6, 0.33, STEEL),
            (-0.30, 1.96, 0.07, 2.94, 0.25, DARK),
            (-0.35, 2.0, 0.046, 2.54, 0.122, WHITE),
            (-0.22, 0.55, 0.31, 0.71, 0.64, DARK),
            (-0.22, 1., 0.32, 0.08, 0.56, TRIM),
            (-0.3, 3.68, 0.37, 0.11, 0.41, BRASS),
        ] {
            m.cuboid(v(x + side * off, y, 0.), v(w, h, d), f);
        }
        m.cuboid(v(side * 7.64, 1.75, -1.65), v(0.12, 3.5, 3.3), DARK);
        for i in 0..17 {
            m.cuboid(
                v(side * 7.54, 2.08, -0.13 - 0.19 * i as f32),
                v(0.12, 2.63, 0.036),
                if i % 4 == 0 { TRIM } else { STEEL },
            );
        }
        for (r, ry, f) in [
            (2.64, 7.28, STEEL),
            (2.7, 7.23, WHITE),
            (2.86, 7.13, DARK),
            (3.24, 6.99, BRASS),
            (5.55, 5.9, STEEL),
            (5.73, 5.75, STEEL),
            (6.16, 5.3, scale(GOLD, 0.73)),
        ] {
            let p = v(r * side, ry, 0.);
            m.tube(p, p - 3.3 * Z, 0.045, 0.045, 7, false, f);
        }
        for y in [0.31, 0.42, 3.19, 3.38] {
            m.tube(v(x, y, 0.), v(x, y, -3.3), 0.055, 0.055, 7, false, BRASS);
        }
    }
    m
}
fn arcade() -> Mesh {
    let mut m = Mesh::default();
    let p = v(-4.27, 0., 0.);
    for (x, y, z, w, h, d, f) in [
        (0., 1.98, 0., 0.69, 3.72, 0.52, TILE),
        (0., 0.47, 0., 0.95, 0.49, 0.79, DARK),
        (0., 0.74, 0., 0.88, 0.085, 0.68, BRASS),
        (0., 3.59, 0., 0.97, 0.13, 0.81, STEEL),
        (0., 3.81, 0., 1.17, 0.23, 1.01, INK),
        (0.33, 2.21, 0., 0.16, 2.81, 0.36, DARK),
        (0.419, 2.27, 0., 0.028, 2.53, 0.145, scale(CREAM, 0.63)),
        (0.3, 3.17, 0.29, 0.12, 0.87, 0.10, BRASS),
        (0., 2.15, 0.28, 0.4, 2.37, 0.1, DARK),
        (-1.61, 4., -1.65, 4.83, 0.24, 3.3, STEEL),
        (-1.61, 4.08, -1.65, 4.96, 0.24, 3.3, INK),
        (0.856, 3.97, -1.65, 0.115, 0.38, 3.3, BRASS),
        (0.92, 3.87, -1.65, 0.023, 0.04, 3.30, GOLD),
        (0.65, 3.82, -1.65, 0.165, 0.04, 3.11, WHITE),
        (-1.22, 3.845, -1.65, 0.23, 0.041, 2.51, scale(CREAM, 0.7)),
    ] {
        m.cuboid(p + v(x, y, z), v(w, h, d), f);
    }
    for i in 0..7 {
        let q = p + v(-0.18 + i as f32 * 0.063, 2.28, 0.353);
        m.cuboid(q, v(0.018, 2.15, 0.04), if i == 3 { GOLD } else { STEEL });
    }
    for y in [1.01, 3.31] {
        m.cuboid(p + v(0.01, y, 0.37), v(0.52, 0.037, 0.082), BRASS);
    }
    for k in 0..17 {
        m.cuboid(
            p + v(-1.07, 3.84, -0.19 * k as f32),
            v(3.21, 0.068, 0.025),
            DARK,
        );
    }
    for y in [0.95, 1.33] {
        m.rod(v(-3.13, y, 0.), v(-3.13, y, -3.3), 0.019, 8, TRIM);
    }
    m.rod(v(-3.13, 0.33, 0.), v(-3.13, 1.36, 0.), 0.029, 9, STEEL);
    m.cuboid(v(-3.13, 1.31, 0.), v(0.081, 0.022, 0.081), GOLD);
    m
}
fn hangers() -> Mesh {
    let mut m = Mesh::default();
    // Suspended lights hang from the centre of the first four ribs.
    for x in [-2.76, -1.64, 0.06, 1.65, 2.81] {
        m.rod(v(x, 5.12, 0.), v(x, 7.33, 0.), 0.014, 6, STEEL);
        m.cuboid(v(x, 5.01, 0.), v(0.093, 0.155, 0.13), BRASS);
    }
    for (y, z, w, h, d, f) in [
        (5.105, 0., 5.73, 0.062, 0.12, DARK),
        (5.04, 0., 4.7, 0.06, 0.055, STEEL),
        (4.98, 0., 4.6, 0.057, 0.086, WHITE),
        (4.85, 0., 4.21, 0.016, 0.027, scale(WHITE, 0.65)),
    ] {
        m.cuboid(v(0., y, z), v(w, h, d), f);
    }
    for x in [-2.42, 2.42] {
        m.cuboid(v(x, 4.97, 0.), v(0.12, 0.06, 0.073), GOLD);
    }
    m
}

fn clock() -> Mesh {
    let mut m = Mesh::default();
    let c = v(-0.19, 3.31, -21.42);
    // A recessed transit clock, framed by a broad backlit sunburst.
    m.cuboid(c - Z * 4., v(16., 13., 0.37), DARK);
    for i in 0..93 {
        let p = c + v((i as f32 - 46.) * 0.163, -0.11, -3.69);
        let f = if i % 6 == 0 { scale(WHITE, 0.27) } else { TILE };
        m.cuboid(p, v(0.041, 10.4, 0.33), f);
    }
    for j in -5..=5 {
        for y in [1.83, 1.94, 2.07, 2.61, 4.87, 5.21] {
            m.cuboid(
                v(j as f32 * 1.38, y, -23.8),
                v(1.34, 0.026, 0.061),
                scale(WHITE, 0.84),
            );
        }
    }
    m.tube(c - Z * 1.6, c - Z * 1.52, 2.49, 2.49, 128, true, DARK);
    // The escapement and hands stand clear of the main dial.
    for (r, w, z, d, f) in [
        (1.74, 0.12, -1.44, 0.08, INK),
        (1.72, 0.023, -1.34, 0.05, BRASS),
        (1.66, 0.016, -1.31, 0.03, STEEL),
        (0.96, 0.08, -1.32, 0.07, INK),
        (0.89, 0.016, -1.22, 0.04, BRASS),
        (0.47, 0.24, -0.83, 0.19, DARK),
    ] {
        wheel(&mut m, c + Z * z, r, w, d, f);
    }
    for i in 0..60 {
        let q = Quat::axis(Z, TAU * i as f32 / 60.);
        m.block(
            c + q.rotate(Y * 1.29) - Z * 1.419,
            v(0.019, 0.634, 0.016),
            q,
            if i % 5 == 0 { BRASS } else { STEEL },
        );
    }
    for side in [-1., 1.] {
        for x in [1.32, 1.43, 1.62] {
            m.rod(
                c + v(x * side, 2.06, -0.4),
                c + v(x * side, 4.31, -0.4),
                0.034,
                9,
                STEEL,
            );
        }
        for k in 0..13 {
            let y = 0.317 * k as f32 - 1.91;
            let obstruction = (2.91_f32.powi(2) - y * y).sqrt();
            let w = 6.7 - obstruction;
            let pos = c + v(side * (obstruction + w * 0.5), y, -0.43);
            m.cuboid(pos, v(w, 0.074, 0.09), DARK);
            m.cuboid(
                pos + Z * 0.065,
                v(w, 0.026, 0.026),
                if k % 3 == 0 { GOLD } else { scale(WHITE, 0.57) },
            );
        }
    }
    for (r, w, z, d, f) in [
        (2.92, 0.17, -0.09, 0.27, STEEL),
        (2.91, 0.039, 0.067, 0.04, TRIM),
        (2.85, 0.039, 0.08, 0.025, scale(GOLD, 0.74)),
        (2.78, 0.07, 0.09, 0.11, DARK),
        (2.66, 0.14, -0.27, 0.54, BRASS),
        (2.63, 0.054, 0.04, 0.05, GOLD),
        (2.51, 0.026, -0.07, 0.15, CREAM),
        (2.39, 0.018, -0.22, 0.082, BRASS),
        (2.24, 0.018, -0.27, 0.081, scale(GOLD, 0.38)),
        (1.91, 0.023, -0.27, 0.081, scale(GOLD, 0.52)),
        (0.33, 0.17, 0.12, 0.17, STEEL),
        (0.24, 0.044, 0.23, 0.051, CREAM),
    ] {
        wheel(&mut m, c + Z * z, r, w, d, f);
    }
    for i in 0..120 {
        let a = TAU * i as f32 / 120.;
        let q = Quat::axis(Z, a);
        let d = q.rotate(Y);
        let major = i % 10 == 0;
        let h = if major {
            0.344
        } else if i % 2 == 0 {
            0.126
        } else {
            0.054
        };
        m.block(
            c + d * (2.32 - h * 0.5) - Z * 0.115,
            v(if major { 0.079 } else { 0.027 }, h, 0.093),
            q,
            if major { CREAM } else { scale(GOLD, 0.65) },
        );
        m.block(
            c + 2.99 * d - Z * 0.331,
            v(0.049, 0.24, 0.28),
            q,
            if i % 2 == 0 { GOLD } else { TRIM },
        );
    }
    for (a, l, w, z, f) in [
        (1.025, 1.34, 0.088, 0.035, CREAM),
        (-0.93, 1.84, 0.045, 0.075, CREAM),
        (-2.61, 2.14, 0.017, 0.101, RED),
    ] {
        let q = Quat::axis(Z, a);
        m.block(
            c + q.rotate(Y) * (l * 0.405) + Z * z,
            v(w, l * 1.19, 0.079),
            q,
            f,
        );
    }
    label(
        &mut m,
        c + v(0., 0.91, -0.14),
        "ORBIT",
        0.307,
        scale(CREAM, 0.69),
    );
    label(
        &mut m,
        c + v(0., -0.97, -0.14),
        "07",
        0.43,
        scale(GOLD, 0.72),
    );
    m
}

fn platform() -> Mesh {
    let mut m = Mesh::default();
    for (x, w) in [(-4.94_f32, 5.87), (2.064, 0.578)] {
        let sign = x.signum();
        m.cuboid(v(x, 0.065, -10.), v(w, 0.25, 30.), DARK);
        for j in 0..23 {
            let z = 4. - 1.285 * j as f32;
            m.cuboid(v(x, 0.227, z), v(w - 0.01, 0.078, 1.267), TILE);
            let inside = sign * (x.abs() - w * 0.5 - 0.006);
            m.cuboid(v(inside, 0.162, z), v(0.027, 0.139, 1.26), STEEL);
            m.cuboid(
                v(inside, 0.125, z),
                v(0.038, 0.024, 0.91),
                scale(if sign > 0. { WHITE } else { GOLD }, 0.81),
            );
            m.cuboid(
                v(inside + 0.15 * sign, 0.263, z),
                v(0.114, 0.012, 1.28),
                BRASS,
            );
            for k in 0..8 {
                m.cuboid(
                    v(inside + 0.15 * sign, 0.271, z - 0.55 + 0.152 * k as f32),
                    v(0.082, 0.009, 0.047),
                    TRIM,
                );
            }
        }
        for z in [1., -5., -12., -19.] {
            m.cuboid(v(x, 0.142, z), v(w + 0.048, 0.16, 0.054), DARK);
        }
    }
    // Tactile margin and drainage lines at the water's edge.
    for i in 0..27 {
        let z = 3.0 - i as f32 * 0.89;
        for x in [-1.912, 1.719] {
            m.cuboid(v(x, 0.02, z), v(0.027, 0.043, 0.86), BRASS);
            m.cuboid(v(x, 0.041, z), v(0.03, 0.012, 0.16), CREAM);
        }
    }
    m
}

fn floor() -> Mesh {
    let mut m = Mesh::default();
    for i in -5..=4 {
        for j in 0..18 {
            let x = i as f32 * 1.6;
            let z = 4. - j as f32 * 1.6;
            let color = v(0.4, 0.457, 0.478) * (0.97 + 0.025 * ((i * 267 + j * 317) as f32).sin());
            let mut k = 0;
            for dy in 0..=4 {
                for dx in 0..=4 {
                    let p = v(
                        x + 0.0015 + dx as f32 * 0.3992,
                        0.,
                        z - 0.0015 - dy as f32 * 0.3992,
                    );
                    let sheen = 1.
                        + 0.021 * (p.x * 3.1 + p.z * 6.35).sin()
                        + 0.012 * (p.z * 8.15 - p.x * 11.).cos();
                    let a = m.vertex(
                        p,
                        Y,
                        [dx as f32 * 0.25, dy as f32 * 0.25],
                        Finish(color * sheen, 0.),
                    );
                    if dx > 0 && dy > 0 {
                        m.quad(a - 6, a - 5, a, a - 1);
                    }
                    k += 1;
                }
            }
            debug_assert_eq!(k, 25);
        }
    }
    m
}
fn signs() -> Mesh {
    let mut m = Mesh::default();
    let p = v(-3.15, 3.15, -4.55);
    for x in [-1.06, 1.06] {
        m.rod(p + v(x, 0.53, 0.), p + v(x, 3.45, 0.), 0.031, 8, STEEL);
    }
    m.cuboid(p, v(2.92, 1.14, 0.17), DARK);
    m.cuboid(p + Z * 0.094, v(2.84, 1.047, 0.048), INK);
    for y in [-0.541, 0.541] {
        m.cuboid(p + v(0., y, 0.112), v(2.84, 0.025, 0.034), BRASS);
    }
    label(&mut m, p + v(-0.861, 0., 0.138), "07", 0.61, CREAM);
    label(
        &mut m,
        p + v(0.495, 0.13, 0.138),
        "LUNA",
        0.273,
        scale(WHITE, 0.72),
    );
    label(
        &mut m,
        p + v(0.495, -0.239, 0.138),
        "EXPRESS",
        0.147,
        scale(GOLD, 0.69),
    );
    m.cuboid(p + v(-0.25, 0., 0.16), v(0.012, 0.77, 0.019), TRIM);
    for i in 0..8 {
        m.cuboid(
            p + v(-1.246 + i as f32 * 0.101, -0.473, 0.169),
            v(0.084, 0.013, 0.017),
            GOLD,
        );
    }
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let a = p + v(1.38 * s, 0.475 * t, 0.121);
            m.rod(a, a + Z * 0.024, 0.018, 7, TRIM);
        }
        m.cuboid(p + v(s * 1.418, 0., 0.135), v(0.021, 1.047, 0.023), STEEL);
    }
    for j in 0..13 {
        m.cuboid(
            p + v(0.49, -0.451 + j as f32 * 0.069, 0.122),
            v(1.727, 0.009, 0.005),
            scale(TRIM, 0.5),
        );
    }
    m
}

fn pavement(l: &mut Level) -> Result<(), String> {
    let mut m = Mesh::default();
    for i in 0..6 {
        for j in 0..36 {
            let p = v(-2.506 - i as f32 * 0.606, 0.264, 3.98 - j as f32 * 0.792);
            let f = 0.959 + 0.048 * ((i * 38 + j * 102) as f32).cos();
            m.cuboid(
                p,
                v(0.6, 0.008, 0.785),
                Finish(v(0.43, 0.445, 0.448) * f, 0.),
            );
        }
    }
    let mut a = Actor::new(l.register(m)?, ZERO);
    a.body = GHOST;
    a.mat = Surface {
        color: ONE,
        rough: 0.31,
        metal: 0.24,
        glow: 0.,
        texture: -3,
    };
    l.scene.spawn(a)?;
    let mut rail = Mesh::default();
    let p = v(-3.13, 0.27, 0.);
    for (r, h, f) in [
        (0.081, 0.022, DARK),
        (0.061, 0.042, TRIM),
        (0.04, 0.14, STEEL),
    ] {
        rail.rod(p, p + Y * h, r, 10, f);
    }
    for j in 0..4 {
        let q = v(-2.22, 0.275, -0.357 - j as f32 * 0.825);
        for k in 0..5 {
            let a = q - 0.045 * k as f32 * Z;
            rail.block(a, v(0.083, 0.006, 0.021), Quat::axis(Y, 0.4), BRASS);
        }
        rail.cuboid(
            q - v(0.031, 0.003, 0.494),
            v(0.025, 0.019, 0.071),
            scale(CREAM, 0.44),
        );
    }
    let pos: Vec<_> = (0..8).map(|i| Z * (1.75 - 3.3 * i as f32)).collect();
    lit(l, rail, &pos)
}

pub(super) fn build(l: &mut Level) -> Result<(), String> {
    let bays: Vec<_> = (0..8).map(|i| Z * (1.75 - 3.3 * i as f32)).collect();
    lit(l, structural_bay(), &bays)?;
    lit(l, arcade(), &bays)?;
    lit(
        l,
        hangers(),
        &bays[..5].iter().map(|p| *p + Y * 0.42).collect::<Vec<_>>(),
    )?;
    lit(l, clock(), &[ZERO])?;
    lit(l, platform(), &[ZERO])?;
    lit(l, signs(), &[ZERO])?;
    pavement(l)?;
    batch(l, floor(), &[ZERO], 0.056, 0.94, 0.)?;
    let mut bed = Mesh::default();
    bed.cuboid(v(0., -0.088, -10.), v(17., 0.148, 31.), INK);
    lit(l, bed, &[ZERO])?;
    for i in 0..6 {
        let z = -1. - i as f32 * 4.;
        panel(
            l,
            v(-3.58, 3.49, z),
            v(-90., 0., 0.),
            [0.28, 1.74],
            v(1., 0.636, 0.277),
            15.6,
            6.1,
        )?;
        point(
            l,
            v(if i % 2 == 0 { 3.71 } else { -3.71 }, 5.65, z),
            v(0.54, 0.787, 1.),
            18.,
            7.7,
        )?;
        panel(
            l,
            v(5.67, 4.92, z),
            v(-90., 0., 0.),
            [0.45, 2.95],
            v(0.64, 0.84, 1.),
            24.,
            8.5,
        )?;
    }
    point(l, v(-0.26, 4.8, -19.83), v(1., 0.392, 0.103), 7., 4.7)?;
    point(l, v(0.1, 2.4, -23.1), v(0.23, 0.71, 1.), 32., 6.4)?;
    point(l, v(-1.72, 3.41, -21.84), v(1., 0.584, 0.318), 2.7, 3.76)?;
    point(l, v(1.42, 3.12, -21.89), v(0.49, 0.719, 1.), 2.9, 3.8)?;
    Ok(())
}
