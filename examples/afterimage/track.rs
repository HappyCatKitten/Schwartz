//! Short repeated castings keep rails, wheel sets and secondary spring
//! packs independent of the train shell. All parts use the same metre scale.
use super::*;

pub(super) const LINE: f32 = 4.29;
const TRACK: f32 = 1.265;
const RAIL: f32 = 0.204;
const TREAD: f32 = 0.322;

fn sleeper() -> Mesh {
    let mut m = Mesh::default();
    let mut seed = 173941_u32;
    let mut hash = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 9) as f32 / 8388608.
    };
    for k in 0..=17 {
        for j in 0..=60 {
            let x = j as f32 * 0.082 - 2.04;
            let z = -(k as f32) * 0.099;
            let p = v(x, 0.029 + 0.027 * hash(), z);
            let f = Finish(v(0.29, 0.275, 0.27) * (0.36 + 0.83 * hash()), 5.);
            let n = v(hash() - 0.5, 0.32, hash() - 0.5).norm();
            let id = m.vertex(p, n, [0., 0.], f);
            if j > 0 && k > 0 {
                m.quad(id - 62, id - 61, id, id - 1);
            }
        }
    }
    for j in 0..3 {
        let z = -(j as f32 + 0.5) * 0.56;
        m.cuboid(v(0., 0.079, z), v(3.43, 0.101, 0.21), DARK);
        m.cuboid(v(0., 0.127, z), v(3.37, 0.016, 0.16), STEEL);
        for side in [-1., 1.] {
            let x = side * TRACK;
            m.cuboid(v(x, 0.144, z), v(0.389, 0.042, 0.25), INK);
            for s in [-1., 1.] {
                let p = v(x + s * 0.14, 0.166, z);
                m.cuboid(p, v(0.099, 0.025, 0.084), STEEL);
                m.rod(p + Y * 0.006, p + Y * 0.033, 0.022, 6, BRASS);
            }
        }
        let p = v(2.258, 0.11, z);
        m.cuboid(p, v(0.64, 0.22, 0.52), DARK);
        m.cuboid(p + Y * 0.122, v(0.61, 0.022, 0.49), STEEL);
        for k in 0..4 {
            m.cuboid(
                p + v(0.0, 0.139, 0.108 - 0.073 * k as f32),
                v(0.391, 0.011, 0.035),
                INK,
            );
        }
    }
    for s in [-1., 1.] {
        for (x, y, w, h, f) in [
            (TRACK, 0.147, 0.2, 0.04, STEEL),
            (TRACK, 0.174, 0.059, 0.079, DARK),
            (TRACK, 0.197, 0.093, 0.027, TRIM),
            (1.802, 0.153, 0.089, 0.147, DARK),
            (1.804, 0.221, 0.1, 0.041, STEEL),
            (0.43, 0.076, 0.143, 0.05, IRON),
        ] {
            m.cuboid(v(x * s, y, -0.84), v(w, h, 1.68), f);
        }
        m.cuboid(
            v(s * 1.801, 0.246, -0.84),
            v(0.04, 0.011, 1.42),
            scale(CREAM, 0.66),
        );
        for j in 0..4 {
            let a = v(s * (0.718 + j as f32 * 0.079), 0.145, 0.);
            m.tube(
                a,
                a - Z * 1.68,
                0.024,
                0.024,
                6,
                false,
                if j == 1 { BRASS } else { DARK },
            );
        }
    }
    m
}
const IRON: Finish = Finish(v(0.24, 0.27, 0.29), 2.);
fn bogie() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(v(0., 0.237, -0.625), v(2.782, 0.348, 1.747), DARK);
    m.cuboid(v(0., 0.44, -0.625), v(3.19, 0.137, 2.38), STEEL);
    for z in [0., -1.25] {
        let pos = Z * z;
        m.rod(pos - 1.43 * X, pos + 1.43 * X, 0.194, 14, STEEL);
        for side in [-1., 1.] {
            for (x, width, r, f) in [
                (1.16, 0.038, 0.349, STEEL),
                (1.22, 0.172, TREAD, IRON),
                (1.312, 0.022, 0.318, TRIM),
                (1.32, 0.031, 0.291, DARK),
                (1.346, 0.022, 0.223, STEEL),
                (1.37, 0.041, 0.203, INK),
                (1.4, 0.136, 0.126, STEEL),
                (1.514, 0.173, 0.086, TRIM),
            ] {
                let a = pos + side * x * X;
                m.tube(
                    a - X * (width * 0.5),
                    a + X * (width * 0.5),
                    r,
                    r,
                    22,
                    true,
                    f,
                );
            }
            for i in 0..6 {
                let (s, c) = (TAU * i as f32 / 6.).sin_cos();
                let p = pos + v(side * 1.407, s * 0.164, c * 0.164);
                m.rod(p, p + side * X * 0.046, 0.022, 6, TRIM);
            }
            for s in [-1., 1.] {
                let x = 1.574 * side;
                let start = v(x, -0.022, z + s * 0.248);
                m.cuboid(start + Y * 0.115, v(0.147, 0.308, 0.162), DARK);
                for i in 0..7 {
                    let p = start + Y * (0.033 * i as f32);
                    m.tube(
                        p,
                        p + 0.017 * Y,
                        0.105,
                        0.1,
                        10,
                        false,
                        if i == 0 { BRASS } else { STEEL },
                    );
                }
                m.cuboid(start - 0.047 * Y, v(0.254, 0.048, 0.22), IRON);
            }
            m.cuboid(v(side * 1.614, -0.052, z), v(0.204, 0.064, 0.781), IRON);
            m.cuboid(v(side * 1.637, 0.241, z), v(0.263, 0.119, 0.914), STEEL);
        }
    }
    for s in [-1., 1.] {
        m.cuboid(v(1.465 * s, 0.011, -0.625), v(0.143, 0.126, 1.847), DARK);
        m.cuboid(v(1.674 * s, 0.145, -0.625), v(0.122, 0.221, 0.451), IRON);
        m.cuboid(v(1.74 * s, 0.146, -0.625), v(0.012, 0.068, 0.254), BRASS);
        for j in 0..4 {
            let a = v((0.283 + 0.23 * j as f32) * s, 0.0, 0.024);
            m.rod(a, a + Z * 0.137, 0.116, 11, STEEL);
            m.rod(a, a + Z * 0.155, 0.089, 11, INK);
        }
    }
    m
}
fn pilot() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(v(0., 0.24, -0.62), v(2.93, 0.36, 1.34), IRON);
    for s in [-1., 1.] {
        let p = v(0.91 * s, 0.069, 0.154);
        m.block(p, v(1.038, 0.174, 0.12), Quat::axis(Y, 0.119 * s), STEEL);
        m.cuboid(p + v(0.08 * s, 0.134, -0.036), v(1.19, 0.104, 0.067), INK);
        for i in 0..5 {
            let x = 0.57 + 0.162 * i as f32;
            m.block(
                v(s * x, 0.08, 0.226 - (x - 0.91) * 0.12),
                v(0.058, 0.136, 0.015),
                Quat::axis(Z, 0.42 * s),
                BRASS,
            );
        }
        for y in [0.295, 0.349, 0.403] {
            let a = v(s * 0.34, y, 0.067);
            m.rod(a, v(s * 1.42, y, -0.046), 0.022, 7, TRIM);
        }
        let p = v(0.39 * s, 0.193, 0.162);
        m.tube(p, p + 0.122 * Z, 0.135, 0.135, 11, true, STEEL);
        m.rod(p, p + 0.132 * Z, 0.101, 11, INK);
        m.rod(p, p + 0.146 * Z, 0.066, 11, BRASS);
        m.cuboid(
            v(1.3 * s, 0.317, 0.011),
            v(0.204, 0.056, 0.055),
            scale(WHITE, 0.48),
        );
        for k in 0..2 {
            let mut last = v(s * (0.128 + k as f32 * 0.128), 0.338, 0.26);
            for j in 1..13 {
                let t = j as f32 / 12.;
                let next = last
                    + v(
                        s * 0.013,
                        -0.012 - 0.059 * (t * TAU * 0.61).cos(),
                        -0.05 * t,
                    );
                m.tube(
                    last,
                    next,
                    0.022,
                    0.022,
                    6,
                    false,
                    if k == 0 { DARK } else { BRASS },
                );
                last = next;
            }
        }
    }
    m
}
pub(super) fn build(l: &mut Level, nose: V3) -> Result<(), String> {
    let pos: Vec<_> = (0..18)
        .map(|i| v(LINE, 0., 4.7 - i as f32 * 1.68))
        .collect();
    lit(l, sleeper(), &pos)?;
    let axle = v(nose.x, RAIL + 0.0065 + TREAD, nose.z);
    lit(
        l,
        bogie(),
        &[
            axle - Z * 1.75,
            axle - Z * 7.7,
            axle - Z * 12.3,
            axle - Z * 15.3,
        ],
    )?;
    for a in l.scene.actors.iter_mut().rev().take(4) {
        a.flags = schwartz::scene::CONTACT_SHADOW;
    }
    lit(l, pilot(), &[axle - Z * 0.51])?;
    Ok(())
}
