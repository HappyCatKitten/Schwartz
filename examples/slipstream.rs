//! Offline geometry and level generator for the temporal study. The circuit
//! repeats a curved span. All positions are in metres, including the tyre radius.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh, BASE},
    noise::{fbm, Rng},
    scene::{field::*, finish::*, Actor, Camera, Surface, GHOST, HOVER},
    terrain::VOID,
};

const INK: Finish = Finish(v(0.041, 0.051, 0.069), 5.);
const RUBBER: Finish = Finish(v(0.075, 0.081, 0.093), 5.);
const SILVER: Finish = Finish(v(0.723, 0.747, 0.726), 2.);
const ALLOY: Finish = Finish(v(0.367, 0.415, 0.44), 2.);
const STEEL: Finish = Finish(v(0.13, 0.17, 0.189), 2.);
const BRASS: Finish = Finish(v(0.912, 0.54, 0.135), 2.);
const SNOW: Finish = Finish(v(0.996, 0.981, 0.917), 5.);
const LIME: Finish = Finish(v(0.904, 0.974, 0.226), 5.);
const PAINT: Finish = Finish(v(0.96, 0.294, 0.035), 0.);
const R: f32 = 65.;
const SECTORS: usize = 48;
const FRONT: f32 = -1.342;
const BACK: f32 = 1.362;
const TYRE: f32 = 0.344;

fn mat(c: V3, r: f32, m: f32) -> Surface {
    Surface {
        color: c,
        rough: r,
        metal: m,
        ..Default::default()
    }
}
fn arc_point(r: f32, a: f32, h: f32) -> V3 {
    v(r * a.cos() - R, h, -r * a.sin())
}
fn section(a: &[[f32; 4]], z: f32) -> [f32; 3] {
    let i = (a.partition_point(|p| p[0] < z).saturating_sub(1)).min(a.len() - 2);
    let s = a[i];
    let e = a[i + 1];
    let dt = e[0] - s[0];
    let u = ((z - s[0]) / dt).clamp(0., 1.);
    let prev = a[i.saturating_sub(1)];
    let next = a[(i + 2).min(a.len() - 1)];
    [1, 2, 3].map(|j| {
        let d0 = (e[j] - prev[j]) / (e[0] - prev[0]);
        let d1 = (next[j] - s[j]) / (next[0] - s[0]);
        s[j] + (e[j] - s[j]) * u * u * (3. - 2. * u) + dt * u * (1. - u) * (d0 * (1. - u) - d1 * u)
    })
}
const CAR: [[f32; 4]; 13] = [
    // z, half width, hood, raised shoulder
    [-2.37, 0.72, 0.270, 0.257],
    [-2.29, 0.886, 0.345, 0.361],
    [-2.11, 0.956, 0.395, 0.489],
    [-1.88, 0.998, 0.43, 0.628],
    [-1.4, 1.016, 0.505, 0.813],
    [-1.19, 1.014, 0.55, 0.79],
    [-0.74, 0.972, 0.59, 0.683],
    [-0.06, 0.959, 0.61, 0.65],
    [0.83, 1.023, 0.64, 0.723],
    [1.322, 1.069, 0.659, 0.815],
    [1.71, 1.054, 0.703, 0.770],
    [2.056, 1.011, 0.738, 0.696],
    [2.192, 0.96, 0.706, 0.682],
];
fn shell(z: f32, t: f32) -> V3 {
    let [w, hood, ridge] = section(&CAR, z);
    let a = t.abs();
    let y =
        hood + (ridge - hood) * smooth(0.23, 0.83, a) - 0.02 * a * a - 0.045 * smooth(0.89, 1., a);
    v(w * t, y, z)
}
fn opening(z: f32) -> f32 {
    let d = (z - FRONT).abs().min((z - BACK).abs());
    if d > 0.38 {
        0.142
    } else {
        TYRE + (0.38 * 0.38 - d * d).max(0.).sqrt()
    }
}
fn chassis() -> Mesh {
    let mut m = Mesh::default();
    let n = 144;
    for j in 0..=n {
        let z = -2.37 + 4.562 * j as f32 / n as f32;
        // Front and rear wheel openings are cut directly into the body profile.
        for i in -28_i32..=28 {
            let u = i as f32 / 24.;
            let mut p = shell(z, u.clamp(-1., 1.));
            if i.abs() > 24 {
                let t = (i.abs() - 24) as f32 / 4.;
                p.x += u.signum() * (0.012 * (t * PI).sin() - 0.034 * t * t);
                p.y += (opening(z) - p.y) * t;
            }
            let idx = m.vertex(p, Y, [u, z], PAINT);
            if j > 0 && i > (-28) {
                m.quad(idx - 58, idx - 1, idx, idx - 57);
            }
        }
    }
    m.normals();
    for &z in &[-2.37_f32, 2.192] {
        let d = z.signum();
        for i in -24..24 {
            let a = shell(z, i as f32 / 24.);
            let b = shell(z, (i + 1) as f32 / 24.);
            let q = [
                a,
                b,
                v(b.x * 0.982, 0.159, z - 0.037 * d),
                v(a.x * 0.982, 0.159, z - 0.037 * d),
            ];
            m.panel(if d < 0. { q } else { [q[1], q[0], q[3], q[2]] }, PAINT);
        }
    }
    // A broad ivory centre stripe and two thin pinstripes stay conformed
    // to the sculpted hood down to the front air intake.
    for j in 0..76 {
        for (u, w) in [
            (-0.104, 0.094),
            (0.010, 0.094),
            (-0.141, 0.014),
            (0.127, 0.014),
        ] {
            let z = j as f32 / 76.;
            let at = |u: f32, f: f32| shell(-2.37 + 4.562 * f, u) + Y * 0.003;
            m.panel(
                [
                    at(u, z),
                    at(u, z + 1. / 76.),
                    at(u + w, z + 1. / 76.),
                    at(u + w, z),
                ],
                SNOW,
            );
        }
    }
    for side in [-1., 1.] {
        for hub in [FRONT, BACK] {
            let at = |i: f32| {
                let a = PI * i / 48.;
                let z = hub + 0.38 * a.cos();
                v(
                    side * (section(&CAR, z)[0] - 0.022),
                    TYRE + 0.38 * a.sin(),
                    z,
                )
            };
            for i in 0..48 {
                let p = at(i as f32);
                let q = at((i + 1) as f32);
                let inside = X * (-side * 0.409);
                m.rod(p, q, 0.012, 6, RUBBER);
                let arch = [p, q, q + inside, p + inside];
                m.panel(
                    if side < 0. {
                        arch
                    } else {
                        [q, p, p + inside, q + inside]
                    },
                    RUBBER,
                );
            }
        }
        let d = X * side;
        m.cuboid(v(side * 0.928, 0.15, 0.02), v(0.164, 0.064, 1.963), INK);
        m.block(
            v(side * 0.972, 0.375, 0.605),
            v(0.05, 0.33, 0.49),
            Quat::euler(Y * (-side * 14.)),
            INK,
        );
        for j in 0..3 {
            m.block(
                v(side * 1.001, 0.265 + 0.106 * j as f32, 0.622),
                v(0.053, 0.029, 0.41),
                Quat::euler(Y * (-side * 14.)),
                STEEL,
            );
        }
        for j in 0..5 {
            let z = -1.74 + 0.078 * j as f32;
            let a = shell(z, side * 0.815) + Y * 0.009;
            m.block(a, v(0.17, 0.024, 0.034), Quat::euler(X * (-16.)), INK);
        }
        let a = shell(-0.669, side * 0.776);
        m.rod(a, a + Y * 0.164 + d * 0.15, 0.022, 8, INK);
        m.sphere(
            a + Y * 0.18 + d * 0.186,
            v(0.138, 0.054, 0.095),
            9,
            22,
            PAINT,
        );
        m.sphere(
            a + Y * 0.182 + d * 0.186 + Z * 0.052,
            v(0.113, 0.046, 0.047),
            9,
            22,
            ALLOY,
        );
        // Headlight buckets, brake cooling channels, running lights.
        m.block(
            v(side * 0.706, 0.43, -2.16),
            v(0.374, 0.052, 0.263),
            Quat::euler(X * (-27.)),
            INK,
        );
        m.block(
            v(side * 0.73, 0.249, -2.311),
            v(0.321, 0.078, 0.068),
            Quat::euler(Y * (-side * 28.)),
            RUBBER,
        );
        m.cuboid(v(side * 0.66, 0.541, 2.192), v(0.51, 0.141, 0.048), INK);
        m.rod(
            v(side * 0.77, 0.247, 2.11),
            v(side * 0.77, 0.247, 2.258),
            0.067,
            20,
            ALLOY,
        );
        m.rod(
            v(side * 0.77, 0.247, 2.25),
            v(side * 0.77, 0.247, 2.262),
            0.052,
            20,
            INK,
        );
        m.block(
            v(side * 0.635, 0.84, 1.942),
            v(0.039, 0.387, 0.13),
            Quat::euler(X * 20.),
            INK,
        );
        m.block(
            v(side * 1.008, 1.038, 1.978),
            v(0.03, 0.205, 0.358),
            Quat::euler(X * (-7.)),
            PAINT,
        );
        m.cuboid(v(side * 0.958, 0.104, 0.), v(0.126, 0.036, 1.947), PAINT);
    }
    m.cuboid(v(0., 0.136, 0.), v(1.48, 0.151, 4.52), INK);
    m.cuboid(v(0., 0.239, -2.358), v(0.913, 0.109, 0.054), INK);
    for i in -7..=7 {
        m.cuboid(
            v(i as f32 * 0.058, 0.24, -2.393),
            v(0.008, 0.085, 0.012),
            STEEL,
        );
    }
    m.cuboid(v(0., 0.129, -2.216), v(1.901, 0.044, 0.409), INK);
    m.cuboid(v(0., 0.163, 2.133), v(1.903, 0.06, 0.285), RUBBER);
    m.cuboid(v(0., 0.401, 2.186), v(1.85, 0.107, 0.065), INK);
    for i in -6..=6 {
        m.block(
            v(i as f32 * 0.101, 0.15, 2.155),
            v(0.024, 0.159, 0.301),
            Quat::euler(X * (-11.)),
            STEEL,
        );
    }
    m.block(
        v(0., 1.041, 1.978),
        v(2.014, 0.055, 0.346),
        Quat::euler(X * (-7.)),
        INK,
    );
    m.cuboid(v(0., 1.068, 2.148), v(1.963, 0.024, 0.028), SNOW);
    m
}
fn canopy() -> Mesh {
    const GLASS: [[f32; 4]; 9] = [
        [-1.108, 0.235, 0.52, 0.03],
        [-0.93, 0.503, 0.59, 0.085],
        [-0.29, 0.64, 0.63, 0.386],
        [0.156, 0.679, 0.636, 0.46],
        [0.519, 0.669, 0.649, 0.438],
        [0.723, 0.61, 0.666, 0.391],
        [1.01, 0.522, 0.654, 0.25],
        [1.42, 0.38, 0.661, 0.109],
        [1.52, 0.32, 0.653, 0.041],
    ];
    let mut m = Mesh::default();
    let at = |t: f32, z| {
        let [w, b, h] = section(&GLASS, z);
        let (s, c) = (t * PI * 0.5).sin_cos();
        v(s * w, b + h * c.max(0.).powf(0.69), z)
    };
    for j in 0..=56 {
        let z = -1.108 + 2.628 * j as f32 / 56.;
        for i in -19..=19 {
            let u = i as f32 / 19.;
            let idx = m.vertex(at(u, z), Y, [u, z], BASE);
            if j > 0 && i > (-19) {
                m.quad(idx - 40, idx - 1, idx, idx - 39);
            }
        }
    }
    m.normals();
    for s in [-1., 1.] {
        for j in 0..48 {
            let z = -1.108 + 2.628 * j as f32 / 48.;
            m.rod(at(s, z), at(s, z + 2.628 / 48.), 0.021, 6, INK);
            if j < 40 {
                let u = |z: f32| at(s * (0.756 - 0.33 * smooth(-0.83, 0.09, z)), z);
                m.rod(u(z), u(z + 2.628 / 48.), 0.025, 8, INK);
            }
        }
        m.rod(at(s, 0.648), at(s * 0.394, 0.325), 0.032, 8, INK);
    }
    for i in -17..17 {
        let p = |i: f32| {
            let u = i / 18.;
            at(u, 0.067 - 0.91 * u.abs().powi(3))
        };
        m.rod(p(i as f32), p((i + 1) as f32), 0.018, 6, INK);
    }
    m
}
fn lights() -> Mesh {
    let tail = Finish(v(1., 0.035, 0.006), 3.);
    let mut m = Mesh::default();
    for s in [-1., 1.] {
        let led = Finish(v(0.721, 0.891, 1.), 3.);

        for i in 0..3 {
            let p = v(s * (0.605 + i as f32 * 0.111), 0.447, -2.186);
            m.block(p, v(0.088, 0.037, 0.118), Quat::euler(X * (-27.)), led);
        }
        m.block(
            v(s * 0.717, 0.398, -2.278),
            v(0.334, 0.019, 0.041),
            Quat::euler(X * (-27.)),
            led,
        );
        m.cuboid(v(s * 0.658, 0.579, 2.22), v(0.48, 0.021, 0.03), tail);
        for k in 0..12 {
            m.cuboid(
                v(s * (0.433 + 0.041 * k as f32), 0.524, 2.22),
                v(0.019, 0.04, 0.025),
                tail,
            );
        }
    }
    m.cuboid(v(0., 0.581, 2.201), v(0.736, 0.008, 0.02), tail);
    m
}
fn wheel() -> Mesh {
    let mut m = Mesh::default();
    m.rod(-X * 0.139, X * 0.139, TYRE, 54, RUBBER);
    for s in [-1., 1.] {
        let d = X * s;
        for (r, depth, f) in [
            (0.335, 0.153, INK),
            (0.314, 0.155, RUBBER),
            (0.26, 0.157, INK),
            (0.243, 0.159, ALLOY),
            (0.233, 0.16, STEEL),
            (0.214, 0.161, INK),
            (0.184, 0.162, ALLOY),
        ] {
            m.rod(d * 0.137, d * depth, r, 44, f);
        }
        for i in 0..12 {
            let r = TAU * i as f32 / 12.;
            let b = v(0., r.cos(), r.sin());
            let side = X.cross(b);
            let spoke = d * 0.17 + b * 0.055;
            for k in [-1., 1.] {
                m.rod(
                    spoke,
                    d * 0.17 + b * 0.231 + side * (k * 0.024),
                    0.009,
                    5,
                    BRASS,
                );
            }
            for j in 0..2 {
                let p = b * (0.135 + 0.031 * j as f32);
                m.rod(d * 0.162 + p, d * 0.164 + p, 0.008, 6, INK);
            }
        }
        m.rod(d * 0.164, d * 0.181, 0.072, 24, BRASS);
        m.rod(d * 0.181, d * 0.19, 0.043, 8, STEEL);
        m.rod(d * 0.19, d * 0.194, 0.026, 12, ALLOY);
        for j in 0..2 {
            for k in 0..5 {
                let angle = PI * (j as f32 + 0.056 * k as f32);
                let at = |r: f32| d * 0.156 + v(0., r.cos(), r.sin()) * 0.29;
                m.rod(at(angle), at(angle + 0.078), 0.008, 5, LIME);
            }
        }
        for j in 0..2 {
            let q = d * (0.062 + 0.039 * j as f32);
            m.rod(q, q + d * 0.005, TYRE + 0.0007, 54, INK);
        }
    }
    m
}
fn road() -> Mesh {
    let mut m = Mesh::default();
    let len = TAU / SECTORS as f32;
    let at = |x, h, u| arc_point(R + x, u * len, h);
    for j in 0..9 {
        let a = j as f32 / 9.;
        let b = (j + 1) as f32 / 9.;
        let mut band =
            |x, z, y, f| m.panel([at(x, y, a), at(z, y, a), at(z, y, b), at(x, y, b)], f);
        band(-5., 5., 0., Finish(v(0.245, 0.267, 0.304), 0.));
        for s in [-1., 1.] {
            band(s * 4.12 - 0.071, s * 4.12 + 0.071, 0.005, SNOW);
            let c = if j % 3 == 2 {
                Finish(v(0.15, 0.43, 0.49), 5.)
            } else {
                SNOW
            };
            band(s * 4.48 - 0.256, s * 4.48 + 0.256, 0.006, c);
        }
        if j < 4 {
            for x in [-1.87, 1.87] {
                band(x - 0.052, x + 0.052, 0.004, SNOW);
            }
        }
        for s in [-1., 1.] {
            let x = s * 4.882;
            let col = Finish(v(0.631, 0.654, 0.666), 0.);
            m.panel(
                [at(x, 0., a), at(x, 0., b), at(x, 0.304, b), at(x, 0.304, a)],
                col,
            );
            m.panel(
                [
                    at(x, -0.595, b),
                    at(x, -0.595, a),
                    at(x, 0.304, a),
                    at(x, 0.304, b),
                ],
                col,
            );
            m.panel(
                [
                    at(x - s * 0.1, 0.304, a),
                    at(x + s * 0.11, 0.304, a),
                    at(x + s * 0.11, 0.304, b),
                    at(x - s * 0.1, 0.304, b),
                ],
                col,
            );
            for (height, r, material) in [
                (0.391, 0.03, STEEL),
                (0.592, 0.017, SILVER),
                (0.764, 0.037, ALLOY),
                (0.98, 0.017, SILVER),
            ] {
                m.rod(at(x, height, a), at(x, height, b), r, 5, material);
            }
            if j % 2 == 0 {
                m.rod(at(x, 0.304, a), at(x, 1.023, a), 0.038, 6, STEEL);
            }
        }
    }
    for side in [-1., 1.] {
        let x = side * 4.79;
        m.rod(at(x, 0.1, 0.), at(x, 1.03, 0.), 0.071, 9, ALLOY);
        m.rod(at(x, 0.856, 0.), at(x, 1.044, 0.), 0.076, 9, LIME);
        let p = at(side * 2.15, 0., 0.);
        m.tube(p - Y * 10., p - Y * 0.06, 0.77, 0.47, 12, true, ALLOY);
    }
    m
}
fn mast() -> Mesh {
    let mut m = Mesh::default();
    let beam = Finish(v(0.78, 0.227, 0.072), 5.);
    for s in [-1., 1.] {
        let a = v(5.25 * s, -1., 0.);
        let b = v(3.19 * s, 7.86, 0.);
        m.tube(a, b, 0.29, 0.206, 8, true, beam);
        m.tube(b, v(0., 10.4, 0.), 0.206, 0.164, 8, true, beam);
        m.rod(
            v(5.25 * s, -1., 0.),
            v(5.25 * s, -11., 0.),
            0.385,
            10,
            ALLOY,
        );
        for sign in [-1., 1.] {
            for i in 1..=5 {
                let u = sign * i as f32 * 0.041;
                let end = arc_point(R + 5.23 * s, u, 0.);
                m.rod(b - Y * (i as f32 * 0.283), end, 0.026, 6, STEEL);
            }
        }
    }
    m.cuboid(v(0., 7.08, 0.), v(6.7, 0.315, 0.381), beam);
    m.cuboid(v(0., 6.903, 0.), v(5.8, 0.059, 0.19), ALLOY);
    m
}
fn ridges() -> Mesh {
    let mut m = Mesh::default();

    let stride = 385;
    for ring in 0..=50 {
        let r = ring as f32 * 3.25 + 105.;
        let mut rng = Rng(4938 + ring * 997);
        let seam = rng.0;
        for i in 0..stride {
            if i == stride - 1 {
                rng.0 = seam;
            }
            let a = TAU * (i % (stride - 1)) as f32 / (stride - 1) as f32;
            let p = arc_point(r, a, 0.);
            let low = fbm(p.x * 0.016, p.z * 0.016, 6);
            let h = (PI * ring as f32 / 50.).sin() * (30. + 49. * low + 14. * (a * 11.).cos())
                + 6. * (a * 5.).sin()
                + rng.range(-2., 2.)
                - 12.;
            let snow = smooth(24., 38., h - 6. * low);
            let c = v(0.246, 0.282, 0.347).lerp(v(0.79, 0.885, 0.931), snow);
            let n = m.vertex(p + Y * h, Y, [0., 0.], Finish(c, 0.));
            if ring > 0 && i > 0 {
                m.quad(n - stride - 1, n - 1, n, n - stride);
            }
        }
    }
    m.normals();
    m
}
fn build() -> Result<Level, String> {
    let mut level = Level::new(VOID, 2);
    let skin = level.register(chassis())?;
    let glass = level.register(canopy())?;
    let lamps = level.register(lights())?;
    let disc = level.register(wheel())?;
    let span = level.register(road())?;
    let tower = level.register(mast())?;
    let rock = level.register(ridges())?;
    for (i, k) in [
        (SUN_AZ, 159.),
        (SUN_EL, 22.),
        (SUN_POWER, 7.),
        (SUN_WARMTH, 0.95),
        (SKY, 0.),
        (AMBIENT, 1.),
        (WATER, -8.),
        (WATER_ON, 1.),
        (WAVES, 1.),
        (CLOUDS, 0.5),
        (FOG, 0.006),
        (FOG_HEIGHT, 28.),
        (HAZE, 0.85),
        (MIST, 0.1),
        (EXPOSURE, -0.1),
        (BLOOM, 0.17),
        (CONTRAST, 1.12),
        (SATURATION, 1.05),
        (SHARPEN, 0.4),
        (WIND, 0.),
        (FLY, 1.),
    ] {
        level.scene.settings[i] = k;
    }
    let rim = mat(ONE, 0.27, 0.62);
    for (i, (kind, p, finish)) in [
        (skin, ZERO, mat(ONE, 0.21, 0.38)),
        (glass, ZERO, mat(v(0.055, 0.139, 0.178), 0.125, 0.55)),
        (
            lamps,
            ZERO,
            Surface {
                glow: 4.2,
                ..mat(ONE, 0.21, 0.)
            },
        ),
        (disc, v(-0.827, TYRE, FRONT), rim),
        (disc, v(0.827, TYRE, FRONT), rim),
        (disc, v(-0.866, TYRE, BACK), rim),
        (disc, v(0.866, TYRE, BACK), rim),
    ]
    .into_iter()
    .enumerate()
    {
        let mut a = Actor::new(kind, p);
        a.id = 49001 + i as u32;
        a.body = GHOST;
        a.mat = finish;
        a.action = HOVER;
        a.speed = 0.;
        a.amplitude = 0.;
        a.range = 0.05;
        level.scene.spawn(a)?;
    }
    let mut fixed = |kind, p, yaw, s| -> Result<(), String> {
        let mut a = Actor::new(kind, p);
        a.mat = s;
        a.body = GHOST;
        a.rot = Y * yaw;
        level.scene.spawn(a)?;
        Ok(())
    };
    for i in 0..SECTORS {
        let degrees = 360. * i as f32 / SECTORS as f32;
        let p = arc_point(R, degrees.to_radians(), 0.);
        fixed(
            span,
            p,
            degrees,
            Surface {
                texture: LIMESTONE,
                ..mat(ONE, 0.79, 0.)
            },
        )?;
        if i % 6 == 4 {
            fixed(tower, p, degrees, mat(ONE, 0.44, 0.16))?;
        }
    }
    fixed(
        rock,
        ZERO,
        0.,
        Surface {
            texture: SANDSTONE,
            ..mat(ONE, 0.85, 0.)
        },
    )?;
    level.scene.camera = Camera::new(v(4.1, 1.19, -5.7), v(-0.78, 0.44, -0.54), 36.);
    Ok(level)
}
fn main() -> Result<(), String> {
    let out = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "slipstream.scw".into());
    std::fs::write(out, build()?.encode()?).map_err(|e| e.to_string())
}
#[test]
fn circuit() {
    let l = build().unwrap();
    let bytes = l.encode().unwrap();
    assert!(bytes.len() < 8 * 1024 * 1024);
    for i in 0..7 {
        let a = &l.scene.actors[i];
        assert_eq!(a.id, 49001 + i as u32);
        assert_eq!(a.action, HOVER);
    }
}
