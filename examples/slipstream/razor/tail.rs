//! Coachwork downstream of the rear arches. Distances are in metres.
//! The optics have separate housings and illuminated cores.
use super::*;

const END: f32 = 2.312;
const SATIN: Finish = Finish(v(0.174, 0.194, 0.211), 2.);
const TITANIUM: Finish = Finish(v(0.481, 0.443, 0.391), 2.);
const BRASS: Finish = Finish(v(0.736, 0.462, 0.215), 2.);
const POLISH: Finish = Finish(v(0.868, 0.842, 0.774), 2.);
const SMOKE: Finish = Finish(v(0.203, 0.028, 0.025), 1.);
const LAMPS: [f32; 3] = [0.667, 0.620, 0.573];

pub(super) fn shell(m: &mut Mesh) {
    stern(m);
    wing(m);
    diffuser(m);
    plate(m);
    for s in [-1., 1.] {
        optics(m, s, false);
        manifold(m, s);
    }
}

pub(super) fn trim(m: &mut Mesh) {
    for s in [-1., 1.] {
        optics(m, s, true);
        m.cuboid(
            v(s * 0.117, 0.493, 2.447),
            v(0.055, 0.005, 0.007),
            Finish(v(0.82, 0.661, 0.388), 3.),
        );
    }
    // A warm, independently lit backing leaves the embossed type readable
    // both in the tunnel and in direct sunlight.
    m.cuboid(
        v(0., 0.404, 2.435),
        v(0.374, 0.145, 0.005),
        Finish(v(0.531, 0.463, 0.334), 3.),
    );
}

fn fastener(m: &mut Mesh, a: V3, n: V3, r: f32) {
    m.tube(a - n * 0.001, a + n * 0.002, r, r * 0.91, 8, true, TITANIUM);
    m.rod(a + n * 0.002, a + n * 0.0027, r * 0.51, 6, VOID);
}

// Fold over the actual deck edge. The reveal for the lenses backs away
// into the body and opens into a deep, shaded machinery bay underneath.
fn stern(m: &mut Mesh) {
    let edge = deck(1., END).y;
    let heel = flank(1., END, 1.).y;
    let u = lane(-1., 1., 44);
    let folds = [
        (0., 0.),
        (0.003, 0.009),
        (0.009, 0.016),
        (0.017, 0.019),
        (0.036, 0.024),
        (0.064, 0.033),
        (0.079, 0.039),
    ];
    let across = |x: f32, y: f32, z: f32| {
        let p = flank(1., END, (edge - y) / (edge - heel));
        v(x * p.x, y, mix(z, END, smooth(0.835, 1., x.abs())))
    };
    sheet(m, u.len(), folds.len() + 4, Z, |i, j| {
        let x = u[i];
        let top = deck(x, END);
        let (y, z) = if j < folds.len() {
            let (drop, dz) = folds[j];
            (top.y - drop, END + dz)
        } else {
            [
                (0.737, 2.374),
                (0.722, 2.376),
                (0.714, 2.373),
                (0.707, 2.366),
            ][j - folds.len()]
        };
        let p = if j == 0 { top } else { across(x, y, z) };
        (p, if j < 3 { GUN } else { GRAPHITE })
    });
    let bulkhead = [
        (0.707, 2.366),
        (0.700, 2.340),
        (0.692, 2.295),
        (0.516, 2.257),
        (0.478, 2.234),
        (0.389, 2.192),
        (heel, 2.165),
    ];
    // Close the rising side skirts at their exact sample positions. The
    // machinery bay narrows below the bumper to expose the rear tyres.
    let skirt = lane(END, BACK + FLARE, 10);
    sheet(m, u.len(), bulkhead.len() + skirt.len() - 1, Z, |i, j| {
        let x = u[i];
        if j < bulkhead.len() {
            let (y, z) = bulkhead[j];
            return (across(x, y, z), if j < 2 { TRIM } else { VOID });
        }
        let k = j + 1 - bulkhead.len();
        let outside = flank(1., skirt[k], 1.);
        let mid = mix(2.165, 2.079, k as f32 / 10.);
        let edge = smooth(0.835 - 0.032 * k as f32, 1., x.abs());
        (v(x * outside.x, outside.y, mix(mid, outside.z, edge)), VOID)
    });
    // The wedge-shaped casting above the lights has an inset model mark.
    let begin = m.verts.len();
    stamp(
        m,
        "RAZOR",
        v(-0.634, 0.780, 2.365),
        0.041,
        0.025,
        0.0048,
        Finish(v(0.798, 0.759, 0.665), 1.),
    );
    for vertex in &mut m.verts[begin..] {
        vertex.p.z -= 0.31 * (vertex.p.y - 0.78);
        vertex.n = (Z + Y * 0.31).norm();
    }
    for i in 0..3 {
        let p = v(0.673 + 0.026 * i as f32, 0.778, 2.365);
        m.block(
            p,
            v(0.012, 0.049, 0.008),
            Quat::euler(v(-17., 0., -24.)),
            if i == 2 { BRASS } else { CHROME },
        );
    }
}

// One continuous tangent path per side, starting on the centreline.
// u measures distance on the straight portions. The two radii of the
// corner turn the blades onto the quarters without mitred seams.
fn rail(s: f32, u: f32, y: f32, out: f32) -> V3 {
    let arc = ((u - 0.893) / 0.252).clamp(0., 1.) * (PI * 0.5);
    let side = (u - 1.145).max(0.);
    let (a, b) = arc.sin_cos();
    let x = u.min(0.893) + (0.170 + out) * a + 0.012 * smooth(0., 0.29, side);
    let z = 2.215 + (0.147 + out) * b - side + 0.004 * (1. - smooth(0., 0.893, u));
    let y = y - 0.012 * smooth(0.63, 1.26, u) - 0.011 * side;
    v(s * x, y, z)
}

fn optics(m: &mut Mesh, s: f32, lit: bool) {
    let mut path = vec![0., 0.19, 0.47, 0.66, 0.80, 0.893];
    path.extend(lane(0.893, 1.145, 12).into_iter().skip(1));
    path.extend([
        1.197, 1.262, 1.324, 1.350, 1.375, 1.414, 1.446, 1.458, 1.474, 1.491,
    ]);
    let exterior = Z + X * s;
    let at = |i: usize, dy: f32, d: f32| rail(s, path[i], dy, d);
    let strip = |m: &mut Mesh, profile: &[(f32, f32)], ink: Finish, axis: V3| {
        sheet(m, path.len(), profile.len(), axis, |i, j| {
            let (y, d) = profile[j];
            (at(i, y, d), ink)
        });
    };
    if !lit {
        strip(
            m,
            &[
                (0.504, -0.071),
                (0.504, -0.024),
                (0.510, -0.015),
                (0.525, -0.011),
                (0.672, -0.011),
                (0.693, -0.014),
                (0.70, -0.065),
            ],
            VOID,
            exterior,
        );
        // Rolled graphite slats stand proud of the recessed emitters.
        for (k, y) in [0.698, 0.645, 0.598, 0.551, 0.511].into_iter().enumerate() {
            let reach = if k == 0 { 0.016 } else { 0.02 };
            strip(
                m,
                &[
                    (y - 0.010, -0.017),
                    (y - 0.007, reach - 0.004),
                    (y - 0.004, reach),
                    (y + 0.001, reach),
                    (y + 0.004, reach - 0.003),
                    (y + 0.007, -0.021),
                ],
                if k == 0 { SATIN } else { TRIM },
                exterior,
            );
        }
        let last = path.len() - 1;
        panel(
            m,
            [
                at(last, 0.504, -0.073),
                at(last, 0.504, 0.001),
                at(last, 0.701, 0.001),
                at(last, 0.701, -0.073),
            ],
            -Z,
            TRIM,
        );
        for j in 0..5 {
            let x = s * (0.095 + 0.155 * j as f32);
            m.block(
                v(x, 0.538, 2.364),
                v(0.015, 0.055, 0.026),
                Quat::euler(Z * (s * 26.)),
                SATIN,
            );
        }
    }
    for (k, y) in LAMPS.into_iter().enumerate() {
        if !lit {
            strip(
                m,
                &[
                    (y - 0.014, -0.013),
                    (y - 0.011, 0.006),
                    (y - 0.007, 0.009),
                    (y + 0.007, 0.009),
                    (y + 0.011, 0.006),
                    (y + 0.014, -0.013),
                ],
                SMOKE,
                exterior,
            );
            continue;
        }
        let beam = [
            v(0.987, 0.122, 0.041),
            STOP.0 * 0.87,
            v(0.804, 0.089, 0.026),
        ][k];
        let h = [0.0063, 0.0051, 0.0047][k];
        let contour = [(-1., 0.008), (-0.67, 0.012), (0.67, 0.012), (1., 0.008)];
        sheet(m, path.len() - 3, contour.len(), exterior, |i, j| {
            let t = path[i];
            let (dy, d) = contour[j];
            let taper = 1. - 0.62 * smooth(1.37, 1.458, t);
            let tint = beam.lerp(HOT.0, smooth(1.262, 1.35, t));
            (
                at(i, y + h * dy * taper, d),
                Finish(tint * if j == 1 || j == 2 { 1. } else { 0.63 }, 3.),
            )
        });
    }
}

// Solid rectangular stock with its narrow axis in the requested direction.
fn spar(m: &mut Mesh, a: V3, b: V3, axis: V3, width: f32, depth: f32, finish: Finish) {
    let dir = (b - a).norm();
    let up = dir.cross(axis).norm();
    let u = up.cross(dir) * (width * 0.5);
    let v = up * (depth * 0.5);
    for s in [-1., 1.] {
        let w = s * u;
        let h = s * v;
        panel(m, [a + w - v, b + w - v, b + w + v, a + w + v], w, finish);
        panel(m, [a + h - u, b + h - u, b + h + u, a + h + u], h, finish);
        let c = if s > 0. { b } else { a };
        panel(
            m,
            [c - u - v, c + u - v, c + u + v, c - u + v],
            dir * s,
            finish,
        );
    }
}

fn wing(m: &mut Mesh) {
    // A slim cambered extrusion with a swept leading edge. Tip plates
    // terminate both skins and carry the outer deck loads.
    let top = [
        (2.111, 1.035),
        (2.116, 1.042),
        (2.134, 1.046),
        (2.199, 1.049),
        (2.312, 1.053),
        (2.374, 1.059),
        (2.393, 1.057),
        (2.398, 1.052),
    ];
    let bottom = [
        (2.111, 1.035),
        (2.119, 1.027),
        (2.147, 1.021),
        (2.218, 1.020),
        (2.302, 1.027),
        (2.367, 1.040),
        (2.392, 1.045),
        (2.398, 1.052),
    ];
    let profile = |x: f32, (z, y): (f32, f32)| {
        let tip = smooth(0.61, 1., x.abs());
        v(x * 1.014, y - 0.007 * tip, z - 0.056 * tip)
    };
    for (skin, axis, ink) in [(top, Y, GRAPHITE), (bottom, -Y, TRIM)] {
        sheet(m, 31, skin.len(), axis, |i, j| {
            let x = i as f32 / 15. - 1.;
            (profile(x, skin[j]), ink)
        });
    }
    // A folded bright edge separates the dark underside from the sky.
    let hem = [
        (2.390, 1.044),
        (2.397, 1.045),
        (2.401, 1.048),
        (2.401, 1.052),
        (2.394, 1.055),
    ];
    sheet(m, 31, hem.len(), Z, |i, j| {
        (profile(i as f32 / 15. - 1., hem[j]), TITANIUM)
    });
    for s in [-1., 1.] {
        let n = X * s;
        for i in 1..top.len() {
            let a = profile(s, top[i - 1]);
            let b = profile(s, top[i]);
            let c = profile(s, bottom[i]);
            let d = profile(s, bottom[i - 1]);
            if i == 1 || i == top.len() - 1 {
                let p = if i == 1 { [a, b, c] } else { [a, b, d] };
                let k = p.map(|q| m.vertex(q, n, [0., 0.], SATIN));
                if (b - a).cross(p[2] - a).dot(n) > 0. {
                    m.tri(k[0], k[1], k[2]);
                } else {
                    m.tri(k[0], k[2], k[1]);
                }
            } else {
                panel(m, [a, b, c, d], n, SATIN);
            }
        }
        let foot = deck(0.451 * s, 2.218);
        billet(
            m,
            foot + Y * 0.006,
            v(0.118, 0.023, 0.164),
            Quat::IDENTITY,
            0.008,
            TRIM,
        );
        let pivot = foot + Y * 0.024 + Z * 0.025;
        // Two anodized cheeks per pylon, with an open triangular window.
        for dx in [-0.029, 0.029] {
            let x = pivot.x + dx;
            let root = pivot + X * dx - Y * 0.012;
            let mid = v(x, 0.978, 2.275);
            let fore = v(x, 1.036, 2.164);
            let aft = v(x, 1.038, 2.342);
            spar(m, root, mid, X, 0.012, 0.026, SILVER);
            spar(m, mid, fore, X, 0.012, 0.021, SATIN);
            spar(m, mid, aft, X, 0.012, 0.018, TITANIUM);
            spar(m, mid + Z * 0.011, aft + Z * 0.011, X, 0.014, 0.0038, BRASS);
        }
        for joint in [pivot, v(pivot.x, 0.978, 2.275)] {
            m.rod(joint - X * 0.041, joint + X * 0.041, 0.012, 12, CHROME);
            fastener(m, joint + n * 0.041, n, 0.009);
        }
        for dx in [-0.043, 0.043] {
            fastener(m, foot + v(dx, 0.018, -0.052), Y, 0.006);
        }
        // Each outboard buttress widens at the deck and narrows toward
        // the wing. A continuous folded side face catches the sky.
        let lower = deck(0.939 * s, 2.041);
        let sections = [
            (lower.y - 0.011, 2.007, 2.252, 0.952, 0.045),
            (lower.y + 0.013, 2.016, 2.257, 0.961, 0.043),
            (0.983, 2.068, 2.290, 0.986, 0.036),
            (1.019, 2.076, 2.330, 0.997, 0.027),
            (1.049, 2.096, 2.345, 1.005, 0.020),
        ];
        let corner = |j: usize, k: usize| {
            let (y, a, b, x, w) = sections[j];
            let (side, z) = match k % 4 {
                0 => (x + w, a),
                1 => (x + w, b),
                2 => (x - w, b),
                _ => (x - w, a),
            };
            v(s * side, y, z)
        };
        for (k, axis) in [n, Z, -n, -Z].into_iter().enumerate() {
            sheet(m, 2, sections.len(), axis, |i, j| {
                (corner(j, k + i), if k == 0 { GRAPHITE } else { TRIM })
            });
        }
        let end = sections.len() - 1;
        panel(m, [0, 1, 2, 3].map(|i| corner(end, i)), Y, STEALTH);
        for z in [2.148, 2.284] {
            fastener(m, v(s * 1.025, 1.032, z), n, 0.007);
        }
    }
}

fn diffuser(m: &mut Mesh) {
    // The undertray rises between the fins as it leaves the flat floor.
    let ribs = [
        (1.919, 0.122),
        (2.054, 0.113),
        (2.166, 0.125),
        (2.247, 0.151),
        (2.286, 0.158),
    ];
    let exit = |x: f32, j: usize| {
        let (z, y) = ribs[j];
        let lift = smooth(0.64, 0.96, x.abs());
        v(x, y + 0.031 * lift, z - 0.091 * lift)
    };
    for face in [-1., 1.] {
        sheet(m, 25, ribs.len(), Y * face, |i, j| {
            let x = 0.965 * (i as f32 / 12. - 1.);
            (
                exit(x, j) + Y * (face * 0.009),
                if face < 0. { VOID } else { TRIM },
            )
        });
    }
    sheet(m, 25, 2, Z, |i, j| {
        let p = exit(0.965 * (i as f32 / 12. - 1.), ribs.len() - 1);
        (p + Y * mix(-0.009, 0.009, j as f32), SATIN)
    });
    for s in [-1., 1.] {
        for x in [0.043, 0.124, 0.208, 0.283, 0.724, 0.804, 0.901] {
            let rake = s * (x * 0.085);
            let last = exit(s * x, 4);
            let rising = if x > 0.7 { 0.146 } else { 0.095 };
            let root = v(s * x - rake, 0.108, 1.912);
            let tip = last + v(0., -0.044, 0.079);
            let upper = last + v(0., rising, 0.043);
            let crest = root + Y * 0.126;
            let half = X * 0.008;
            for side in [-1., 1.] {
                panel(
                    m,
                    [root, tip, upper, crest].map(|p| p + half * side),
                    X * side,
                    TRIM,
                );
            }
            for (a, b, axis, material) in [
                (root, tip, -Y, INK),
                (tip, upper, Z, SATIN),
                (upper, crest, Y, STEEL),
            ] {
                panel(m, [a - half, a + half, b + half, b - half], axis, material);
            }
        }
        // Reinforcement ribs in the open centre of the valance.
        let a = v(0.265 * s, 0.327, 2.254);
        let b = v(0.075 * s, 0.183, 2.324);
        spar(m, a, b, Z, 0.048, 0.032, SATIN);
        spar(m, a + Z * 0.025, b + Z * 0.025, Z, 0.004, 0.012, TITANIUM);
        billet(
            m,
            v(s * 0.824, 0.419, 2.281),
            v(0.264, 0.153, 0.145),
            Quat::IDENTITY,
            0.022,
            VOID,
        );
        for j in 0..3 {
            let y = 0.355 + 0.047 * j as f32;
            m.block(
                v(s * 0.821, y, 2.343),
                v(0.223, 0.018, 0.143),
                Quat::euler(X * (-9.)),
                TRIM,
            );
        }
    }
}

// Rolled hollow tips. Each ring traces four rounded corners connected by
// straight walls. The innermost returns continue into the dark silencer.
fn port(m: &mut Mesh, c: V3) {
    let rolls = [
        (-0.128, 0.082, 0.041, 0.020, STEEL),
        (-0.048, 0.092, 0.047, 0.021, TITANIUM),
        (-0.018, 0.094, 0.047, 0.021, CHROME),
        (-0.008, 0.096, 0.049, 0.022, POLISH),
        (0.000, 0.095, 0.048, 0.022, POLISH),
        (0.004, 0.091, 0.044, 0.020, POLISH),
        (0.004, 0.086, 0.039, 0.018, POLISH),
        (0.001, 0.083, 0.036, 0.017, TITANIUM),
        (-0.012, 0.082, 0.035, 0.016, SATIN),
        (-0.032, 0.080, 0.033, 0.015, TRIM),
        (-0.078, 0.074, 0.029, 0.013, TRIM),
    ];
    sheet(m, 25, rolls.len(), Z, |i, j| {
        let (dz, w, h, r, ink) = rolls[j];
        let corner = (i / 6) % 4;
        let a = (corner as f32 + (i % 6) as f32 / 5.) * PI * 0.5;
        let (sn, cs) = a.sin_cos();
        let dx = if corner == 0 || corner == 3 {
            w - r
        } else {
            r - w
        };
        let dy = if corner < 2 { h - r } else { r - h };
        let p = v(dx + cs * r, dy + sn * r, dz);
        (c + p - Z * (p.y * 0.105), ink)
    });
    m.cuboid(c - Z * 0.074, v(0.159, 0.065, 0.009), VOID);
}

fn manifold(m: &mut Mesh, s: f32) {
    let at = |x, y, z| v(s * x, y, z);
    let b = at(0.467, 0.419, 2.273);
    billet(m, b, v(0.479, 0.157, 0.182), Quat::IDENTITY, 0.036, SATIN);
    billet(
        m,
        b + Z * 0.074,
        v(0.465, 0.137, 0.058),
        Quat::IDENTITY,
        0.025,
        TRIM,
    );
    for x in [0.358, 0.576] {
        port(m, at(x, 0.419, 2.443));
    }
    for i in 0..11 {
        let (y, z) = (0.484, 2.365);
        m.block(
            at(0.302 + i as f32 * 0.033, y, z),
            v(0.015, 0.022, 0.011),
            Quat::euler(Z * (s * 26.)),
            STEEL,
        );
    }
    for x in [0.262, 0.672] {
        fastener(m, at(x, 0.371, 2.376), Z, 0.007);
    }

    // A continuous polished return pipe with swept circular sections.
    // The centre descends toward the diffuser and bows out of the bay.
    let mut path = vec![at(0.319, 0.389, 2.239), at(0.319, 0.341, 2.272)];
    for j in 0..=24 {
        let a = PI * j as f32 / 24.;
        let (sn, cs) = a.sin_cos();
        path.push(at(0.479 - 0.16 * cs, 0.31 - 0.107 * sn, 2.294 + 0.058 * sn));
    }
    path.extend([at(0.639, 0.341, 2.272), at(0.639, 0.389, 2.239)]);
    let tangent = |j: usize| (path[(j + 1).min(path.len() - 1)] - path[j.saturating_sub(1)]).norm();
    sheet(m, 21, path.len(), -Z, |i, j| {
        let axis = tangent(j);
        let side = axis.cross(Z).norm();
        let face = side.cross(axis);
        let (sn, cs) = (TAU * i as f32 / 20.).sin_cos();
        let end = j.min(path.len() - 1 - j);
        let ink = match end {
            0..=2 => SATIN,
            3 => TITANIUM,
            4 => CHROME,
            _ => POLISH,
        };
        (path[j] + (face * cs + side * sn) * 0.041, ink)
    });
    for j in [2, 6, path.len() - 7, path.len() - 3] {
        let t = tangent(j);
        let p = path[j];
        let band = if j == 2 || j == path.len() - 3 {
            0.016
        } else {
            0.004
        };
        m.tube(
            p - t * band,
            p + t * band,
            0.044,
            0.044,
            20,
            false,
            TITANIUM,
        );
        for a in [-1., 1.] {
            let at = p + t * (a * band);
            m.tube(at, at + t * (a * 0.004), 0.044, 0.040, 20, false, CHROME);
        }
    }
    // A finned heat sink, outboard of the hot pipe.
    let core = at(0.795, 0.277, 2.249);
    m.rod(core - Z * 0.144, core + Z * 0.054, 0.068, 20, SATIN);
    for i in 0..5 {
        let p = core + Z * (0.024 * i as f32 - 0.072);
        m.rod(p, p + Z * 0.009, 0.081, 18, STEEL);
    }
    m.tube(
        core + Z * 0.054,
        core + Z * 0.062,
        0.069,
        0.059,
        18,
        false,
        TITANIUM,
    );
    m.rod(core + Z * 0.054, core + Z * 0.064, 0.059, 18, TRIM);
    m.rod(core + Z * 0.064, core + Z * 0.067, 0.024, 6, TITANIUM);
}

// Compact stroke alphabet for raised metal badges and plate ink. A slash
// lifts the tool, allowing separate strokes inside the same glyph.
fn stamp(m: &mut Mesh, text: &str, c: V3, h: f32, w: f32, weight: f32, ink: Finish) {
    let advance = w + weight * 2.7;
    let origin = c - X * (advance * (text.len() - 1) as f32 * 0.5);
    for (i, key) in text.bytes().enumerate() {
        let stroke: &[u8] = match key {
            b'S' => b"68180705145463615000",
            b'C' => b"6858180701105061",
            b'Z' => b"08680060",
            b'7' => b"08686720",
            b'-' => b"0454",
            b'R' => b"00085867655404/3460",
            b'A' => b"000728486760/0363",
            b'O' => b"185867615010010718",
            b'H' => b"0008/0464/6068",
            b'W' => b"0810335068",
            b'T' => b"0868/3830",
            _ => continue,
        };
        let o = origin + X * (i as f32 * advance);
        let point = |p: &[u8]| {
            let x = (p[0] - b'0') as f32 / 6. - 0.5;
            let y = (p[1] - b'0') as f32 / 8. - 0.5;
            o + X * (x * w + y * 0.13 * h) + Y * (h * y)
        };
        for segment in stroke.split(|b| *b == b'/') {
            for j in (0..segment.len() - 2).step_by(2) {
                let a = point(&segment[j..]);
                let b = point(&segment[j + 2..]);
                let t = (b - a).norm() * (weight * 0.5);
                let d = Z.cross(t);
                panel(m, [a - t - d, b + t - d, b + t + d, a - t + d], Z, ink);
            }
        }
    }
}

fn plate(m: &mut Mesh) {
    let at = |y, z| v(0., y, z);
    billet(
        m,
        at(0.404, 2.346),
        v(0.443, 0.200, 0.119),
        Quat::IDENTITY,
        0.026,
        TRIM,
    );
    billet(
        m,
        at(0.404, 2.403),
        v(0.42, 0.182, 0.046),
        Quat::IDENTITY,
        0.017,
        TITANIUM,
    );
    m.cuboid(at(0.404, 2.427), v(0.392, 0.163, 0.012), VOID);
    for s in [-1., 1.] {
        m.cuboid(v(s * 0.19, 0.404, 2.436), v(0.008, 0.157, 0.009), BRASS);
        m.cuboid(at(0.404 + 0.076 * s, 2.436), v(0.376, 0.008, 0.009), BRASS);
        for y in [0.348, 0.46] {
            fastener(m, v(s * 0.172, y, 2.438), Z, 0.007);
        }
    }
    m.cuboid(at(0.494, 2.426), v(0.336, 0.012, 0.045), TRIM);
    stamp(m, "SCHWARTZ", at(0.46, 2.439), 0.018, 0.013, 0.0027, STEEL);
    stamp(m, "SCZ-77", at(0.391, 2.44), 0.083, 0.035, 0.008, VOID);
}
