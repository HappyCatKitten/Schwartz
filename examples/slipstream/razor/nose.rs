//! Stamped front apron, recessed lamps and a pair of ram-air ducts.
//! The chrome returns share their section with the projector glass.
use super::*;

const COAL: Finish = Finish(v(0.126, 0.145, 0.165), 2.);
const WARM: Finish = Finish(v(0.854, 0.536, 0.27), 2.);
const REFLECTOR: Finish = Finish(v(0.629, 0.731, 0.744), 2.);

fn face(s: f32, x: f32, y: f32, depth: f32) -> V3 {
    // Nose sweeps back around the outer lamp. The same template is used for
    // both the lenses and painted parts so the lenses stay flush.
    let z = -2.428 + 0.021 * x * x + 0.045 * smooth(0.876, 0.986, x);
    v(s * x, y, z + depth)
}

pub(super) fn shell(m: &mut Mesh) {
    let brow = [
        (0., 0.),
        (0.008, 0.002),
        (0.015, 0.007),
        (0.019, 0.014),
        (0.02, 0.022),
    ];
    sheet(m, 43, brow.len(), -Z, |i, j| {
        let u = i as f32 / 21. - 1.;
        let (dz, dy) = brow[j];
        (deck(u, -2.386) - Y * dy - Z * dz, GRAPHITE)
    });
    let apron = [
        (0.501, 0.056, GRAPHITE),
        (0.518, 0.031, GRAPHITE),
        (0.518, 0.012, GUN),
        (0.503, 0.001, GRAPHITE),
        (0.487, 0.001, GRAPHITE),
        (0.481, 0.006, STEALTH),
        (0.476, 0.015, TRIM),
        (0.472, 0.026, VOID),
        (0.35, 0.026, VOID),
        (0.341, 0.009, TRIM),
        (0.336, 0., COAL),
        (0.311, 0., TRIM),
        (0.299, -0.003, TRIM),
        (0.295, -0.002, COAL),
        (0.288, 0.003, COAL),
        (0.282, 0.012, TRIM),
        (0.265, 0.074, TRIM),
        (0.138, 0.082, VOID),
        (0.121, 0.022, STEALTH),
        (0.115, -0.006, STEALTH),
        (0.107, -0.009, GRAPHITE),
        (0.102, -0.008, STEALTH),
        (0.094, -0.003, TRIM),
        (0.085, 0.04, TRIM),
    ];
    sheet(m, 57, apron.len(), -Z, |i, j| {
        let u = i as f32 / 28. - 1.;
        let (y, d, c) = apron[j];
        let x = u.abs() * (0.959 + 0.044 * (1. - smooth(0.094, 0.315, y)));
        let crown = (deck(u, -2.386).y - 0.547) * smooth(0.447, 0.518, y);
        (face(if u < 0. { -1. } else { 1. }, x, y + crown, d), c)
    });
    billet(
        m,
        v(0., 0.105, -2.248),
        v(2.044, 0.051, 0.388),
        Quat::IDENTITY,
        0.014,
        TRIM,
    );
    for s in [-1., 1.] {
        // Matt black surrounds, exposed swept-back polished fins.
        for j in 0..3 {
            let z = -2.221 + j as f32 * 0.002;
            let y = 0.15 + j as f32 * 0.043;
            m.block(
                v(s * 0.989, y, z),
                v(0.071, 0.012, 0.288),
                Quat::euler(X * (-8.)),
                COAL,
            );
        }
        let intake = [
            (0.399, 0.121, 0.001),
            (0.442, 0.265, 0.014),
            (0.497, 0.261, 0.009),
            (0.453, 0.123, -0.001),
        ];
        for (start, width) in [(0., 1.), (0.657, 0.65)] {
            let path = |i: usize, d: f32| {
                let (x, y, z) = intake[i];
                face(s, start + x * width, y, z + d)
            };
            panel(
                m,
                [path(0, 0.), path(1, 0.), path(2, 0.), path(3, 0.)],
                -Z,
                GUN,
            );
            panel(
                m,
                [path(0, 0.), path(0, 0.116), path(1, 0.116), path(1, 0.)],
                -X * s,
                STEALTH,
            );
            panel(
                m,
                [path(2, 0.), path(2, 0.116), path(3, 0.116), path(3, 0.)],
                X * s,
                STEALTH,
            );
            line(m, path(0, 0.), path(1, 0.), 0.0034, CHROME);
        }
        for i in 0..4 {
            let y = 0.14 + i as f32 * 0.033;
            let a = face(s, 0.451, y, 0.024);
            let b = face(s, 0.942, y, 0.018);
            m.block(
                (a + b) * 0.5,
                v(0.443, 0.012, 0.051),
                Quat::euler(v(-9., -s * 2.7, 0.)),
                COAL,
            );
            line(
                m,
                a - Z * 0.026,
                b - Z * 0.026,
                0.0026,
                if i == 0 { WARM } else { CHROME },
            );
        }
        // Finned centre cooler and divider behind the lamps.
        for i in 0..12 {
            let x = (i as f32 + 0.5) * 0.035;
            m.block(
                face(s, x, 0.197, 0.06),
                v(0.009, 0.137, 0.052),
                Quat::euler(Y * (s * 12.)),
                COAL,
            );
        }
        for j in 0..3 {
            let y = 0.379 + 0.026 * j as f32;
            m.cuboid(face(s, 0.139, y, 0.019), v(0.239, 0.007, 0.027), TRIM);
        }
        let chamber = [
            (0.213, 0.474, 0.008),
            (0.258, 0.349, 0.011),
            (0.274, 0.35, 0.009),
            (0.23, 0.474, 0.006),
        ];
        panel(m, chamber.map(|(x, y, z)| face(s, x, y, z)), -Z, CHROME);
        for i in 0..6 {
            let x = 0.334 + i as f32 * 0.099;
            m.cuboid(face(s, x, 0.418, 0.021), v(0.089, 0.072, 0.021), COAL);
            m.cuboid(face(s, x, 0.398, 0.009), v(0.081, 0.009, 0.011), REFLECTOR);
        }
        for y in [0.367, 0.459] {
            let at = |i: usize| face(s, 0.271 + i as f32 * 0.054, y, 0.009);
            for i in 0..11 {
                line(m, at(i), at(i + 1), 0.0026, CHROME);
            }
        }
        for j in 0..4 {
            let y = 0.365 + 0.03 * j as f32;
            m.cuboid(v(s * 0.963, y, -2.305), v(0.019, 0.021, 0.132), TRIM);
        }
    }
    // A small cut-metal S in the centre of the grille.
    billet(
        m,
        v(0., 0.406, -2.422),
        v(0.164, 0.093, 0.013),
        Quat::IDENTITY,
        0.005,
        VOID,
    );
    for s in [-1., 1.] {
        let vertex = |x: f32, y: f32| v(s * x, 0.406 + s * y, -2.431);
        let f = if s > 0. { CHROME } else { VENT };
        panel(
            m,
            [
                vertex(-0.027, 0.027),
                vertex(0.05, 0.027),
                vertex(0.039, 0.014),
                vertex(-0.039, 0.014),
            ],
            -Z,
            f,
        );
        panel(
            m,
            [
                vertex(-0.027, 0.027),
                vertex(-0.011, 0.027),
                vertex(-0.032, 0.),
                vertex(-0.052, 0.),
            ],
            -Z,
            f,
        );
        panel(
            m,
            [
                vertex(-0.052, 0.),
                vertex(-0.044, 0.008),
                vertex(0.017, 0.008),
                vertex(0.01, 0.),
            ],
            -Z,
            f,
        );
    }
}

pub(super) fn trim(m: &mut Mesh) {
    for s in [-1., 1.] {
        // Individual projectors appear as a single line at distance.
        for i in 0..6 {
            let x = 0.334 + i as f32 * 0.099;
            let lens = if i < 2 {
                Finish(v(0.397, 0.563, 0.68), 3.)
            } else {
                LED
            };
            m.block(
                face(s, x, 0.429, -0.003),
                v(0.093, 0.018, 0.008),
                Quat::euler(Y * (-s * x * 2.6)),
                lens,
            );
        }
        for i in 0..4 {
            let y = 0.365 + i as f32 * 0.03;
            let rim = [0.89, 0.901, 0.923, 0.948, 0.96];
            sheet(m, rim.len(), 2, -Z, |j, k| {
                (face(s, rim[j], y + k as f32 * 0.012, -0.004), HOT)
            });
            m.cuboid(v(s * 0.974, y + 0.005, -2.302), v(0.007, 0.009, 0.129), HOT);
        }
        m.cuboid(
            face(s, 0.684, 0.369, 0.003),
            v(0.336, 0.008, 0.01),
            Finish(v(0.213, 0.57, 0.639), 3.),
        );
    }
}
