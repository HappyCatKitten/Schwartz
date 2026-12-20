//! Travellers face down the platform. Tapered cross sections shape the
//! folds of their raincoats, sleeves and boots.
use super::*;

fn cloth(m: &mut Mesh, rows: &[[f32; 5]], f: Finish) {
    const SIDES: u32 = 16;
    for (i, &[x, y, z, rx, rz]) in rows.iter().enumerate() {
        for j in 0..SIDES {
            let u = j as f32 * TAU / SIDES as f32;
            let (s, c) = u.sin_cos();
            let fold = (6. * u + 4.4 * y).sin();
            let wave = 1. + 0.041 * fold;
            let nx = s + 0.17 * fold * c;
            let n = v(nx, 0.08, c - 0.17 * s * fold).norm();
            let id = m.vertex(
                v(x + rx * s * wave, y, z + rz * c * wave),
                n,
                [0., 0.],
                scale(f, 0.965 + 0.035 * fold),
            );
            if i > 0 {
                let b = if j != 0 { id - 1 } else { id + SIDES - 1 };
                m.quad(b - SIDES, id - SIDES, id, b);
            }
        }
    }
}

fn passenger(main: bool) -> Mesh {
    let mut m = Mesh::default();
    let jacket = if main {
        Finish(v(0.81, 0.296, 0.077), 5.)
    } else {
        Finish(v(0.178, 0.255, 0.3), 5.)
    };
    let cloth_dark = Finish(v(0.104, 0.126, 0.14), 5.);
    for s in [-1., 1.] {
        let foot = v(s * 0.121, 0.064, 0.076 * s);
        m.sphere(
            foot - v(0., 0.019, 0.051),
            v(0.067, 0.043, 0.144),
            7,
            12,
            INK,
        );
        m.sphere(
            foot - v(0., 0.008, 0.051),
            v(0.069, 0.038, 0.142),
            7,
            12,
            cloth_dark,
        );
        let x = foot.x;
        let z = foot.z;
        cloth(
            &mut m,
            &[
                [x, 0.067, z, 0.061, 0.079],
                [x, 0.149, z, 0.066, 0.079],
                [x, 0.176, z, 0.068, 0.061],
                [x, 0.183, z, 0.058, 0.06],
                [x, 0.23, z, 0.077, 0.082],
                [x, 0.279, z, 0.068, 0.074],
                [x * 0.88, 0.39, z * 0.72, 0.072, 0.089],
                [x * 0.86, 0.462, z * 0.44 - 0.02, 0.067, 0.079],
                [x * 0.84, 0.492, z * 0.38 - 0.025, 0.083, 0.086],
                [x * 0.78, 0.53, z * 0.42, 0.072, 0.08],
                [x * 0.73, 0.765, z * 0.25, 0.098, 0.11],
                [x * 0.72, 0.924, 0., 0.101, 0.14],
            ],
            cloth_dark,
        );
    }
    cloth(
        &mut m,
        &[
            [0., 0.618, 0.034, 0.262, 0.222],
            [0., 0.65, 0.029, 0.251, 0.205],
            [0., 0.86, 0.012, 0.208, 0.174],
            [0., 1.02, 0.0, 0.181, 0.14],
            [0.012, 1.08, -0.013, 0.191, 0.157],
            [0.01, 1.16, -0.021, 0.17, 0.14],
            [0.002, 1.274, -0.029, 0.208, 0.147],
            [0., 1.407, -0.026, 0.219, 0.146],
            [0., 1.47, -0.024, 0.216, 0.119],
            [0., 1.53, -0.01, 0.102, 0.099],
        ],
        jacket,
    );
    for s in [-1., 1.] {
        let z = if s > 0. { -0.1 } else { 0.079 };
        let lower = v(s * 0.271, 0.868, z);
        cloth(
            &mut m,
            &[
                [s * 0.265, 0.854, z, 0.055, 0.066],
                [s * 0.27, 0.943, z, 0.063, 0.071],
                [s * 0.247, 1., z * 0.75, 0.076, 0.083],
                [s * 0.251, 1.072, z * 0.5, 0.063, 0.071],
                [s * 0.245, 1.14, 0.017 + z * 0.5, 0.08, 0.096],
                [s * 0.245, 1.19, 0.023, 0.074, 0.09],
                [s * 0.223, 1.366, -0.018, 0.088, 0.106],
                [s * 0.211, 1.43, -0.028, 0.084, 0.093],
                [s * 0.183, 1.468, -0.025, 0.064, 0.06],
                [s * 0.158, 1.478, -0.026, 0.016, 0.028],
            ],
            jacket,
        );
        m.tube(
            lower - Y * 0.006,
            lower + Y * 0.037,
            0.061,
            0.064,
            10,
            true,
            DARK,
        );
        m.sphere(lower - 0.059 * Y, v(0.054, 0.09, 0.052), 6, 10, cloth_dark);
        m.tube(
            v(s * 0.235, 1.286, -0.01),
            v(s * 0.231, 1.314, -0.011),
            0.101,
            0.099,
            12,
            false,
            main_glint(main),
        );
    }
    cloth(
        &mut m,
        &[
            [0., 1.36, 0.031, 0.2, 0.165],
            [0., 1.435, 0.031, 0.215, 0.16],
            [0., 1.5, 0.036, 0.174, 0.149],
            [0., 1.57, 0.024, 0.153, 0.144],
            [0., 1.592, 0.019, 0.123, 0.114],
        ],
        scale(jacket, 0.77),
    );
    m.sphere(
        v(0., 1.675, -0.032),
        v(0.128, 0.158, 0.148),
        11,
        18,
        cloth_dark,
    );
    m.sphere(v(0., 1.695, -0.062), v(0.119, 0.125, 0.164), 9, 15, INK);
    m.sphere(
        v(0., 1.733, -0.015),
        v(0.132, 0.129, 0.143),
        8,
        16,
        scale(jacket, 0.9),
    );
    m.sphere(v(0., 1.733, -0.13), v(0.128, 0.02, 0.139), 6, 16, DARK);
    for s in [-1., 1.] {
        let p = v(s * 0.113, 1.667, -0.042);
        m.tube(p, p + s * 0.026 * X, 0.065, 0.057, 12, true, STEEL);
        m.tube(
            p + s * 0.025 * X,
            p + s * 0.038 * X,
            0.049,
            0.043,
            12,
            true,
            INK,
        );
    }
    // A compact life-support satchel and its shoulder loops.
    for s in [-1., 1.] {
        m.rod(
            v(0.084 * s, 1.1, 0.173),
            v(0.123 * s, 1.469, 0.133),
            0.023,
            8,
            DARK,
        );
        m.rod(
            v(0.121 * s, 1.47, 0.16),
            v(0.141 * s, 1.52, -0.082),
            0.024,
            8,
            DARK,
        );
    }
    m.sphere(v(0.0, 1.21, 0.154), v(0.152, 0.236, 0.13), 8, 16, DARK);
    m.cuboid(v(0., 1.23, 0.223), v(0.238, 0.308, 0.112), DARK);
    m.cuboid(v(0., 1.23, 0.282), v(0.197, 0.26, 0.039), STEEL);
    m.cuboid(v(0., 1.252, 0.304), v(0.148, 0.173, 0.013), INK);
    for j in 0..3 {
        m.cuboid(
            v(0.0, 1.292 - 0.033 * j as f32, 0.315),
            v(0.095, 0.012, 0.008),
            main_glint(main),
        );
    }
    if main {
        let p = v(-0.34, 0.274, 0.098);
        m.cuboid(p, v(0.229, 0.438, 0.306), INK);
        m.cuboid(p, v(0.233, 0.391, 0.309), STEEL);
        for j in 0..6 {
            m.cuboid(
                p + v(-0.102, 0.0, 0.121 - 0.049 * j as f32),
                v(0.036, 0.323, 0.036),
                DARK,
            );
        }
        for i in [-1., 1.] {
            m.rod(
                p + v(0.0, 0.21, i * 0.068),
                p + v(0.064, 0.52, i * 0.068),
                0.012,
                7,
                TRIM,
            );
            m.rod(
                p + v(-0.115, -0.208, i * 0.086),
                p + v(0.115, -0.208, i * 0.086),
                0.061,
                10,
                DARK,
            );
        }
    }
    m
}
fn main_glint(main: bool) -> Finish {
    scale(if main { CREAM } else { WHITE }, 0.38)
}
pub(super) fn build(l: &mut Level) -> Result<(), String> {
    let hero = l.register(passenger(true))?;
    let extra = l.register(passenger(false))?;
    for (asset, x, z, yaw, height) in [
        (hero, -2.63, -4.74, -32., 1.),
        (extra, -2.329, -11.03, -54., 0.98),
        (extra, -2.808, -9.41, -120., 0.932),
        (extra, -2.618, -16.13, -21., 1.02),
    ] {
        let mut a = Actor::new(asset, v(x, 0.268, z));
        a.body = GHOST;
        a.flags = schwartz::scene::CONTACT_SHADOW;
        a.range = 0.05;
        a.rot = Y * yaw;
        a.size = ONE * height;
        a.mat = Surface {
            color: ONE,
            rough: 0.64,
            metal: 0.17,
            glow: 1.55,
            texture: -1,
        };
        l.scene.spawn(a)?;
    }
    panel(
        l,
        v(-2.87, 2.38, -5.7),
        v(-16., 172., 0.),
        [0.36, 0.87],
        v(1., 0.616, 0.293),
        4.31,
        4.52,
    )?;
    panel(
        l,
        v(-1.84, 3.54, -3.22),
        v(-64., 17., 0.),
        [0.29, 1.2],
        v(0.61, 0.86, 1.),
        13.34,
        4.6,
    )?;
    point(l, v(-3.04, 1.86, -3.19), v(1., 0.68, 0.37), 2.85, 3.38)?;
    Ok(())
}
