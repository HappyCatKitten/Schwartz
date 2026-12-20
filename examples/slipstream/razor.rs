//! A low, angular four-wheel coupe. Local origin is at road height, front is -Z.
//! Body shell, glass, illuminated trim and spinning parts have separate poses.
use super::*;

#[path = "razor/nose.rs"]
mod nose;
#[path = "razor/tail.rs"]
mod tail;
#[path = "razor/wheels.rs"]
mod wheels;

const GRAPHITE: Finish = Finish(v(0.167, 0.304, 0.323), 0.);
const STEALTH: Finish = Finish(v(0.111, 0.162, 0.174), 0.);
const GUN: Finish = Finish(v(0.284, 0.41, 0.42), 0.);
const VOID: Finish = Finish(v(0.021, 0.026, 0.035), 5.);
const TRIM: Finish = Finish(v(0.076, 0.092, 0.116), 2.);
const CHROME: Finish = Finish(v(0.525, 0.605, 0.661), 2.);
const HOT: Finish = Finish(v(0.998, 0.284, 0.037), 3.);
const LED: Finish = Finish(v(0.749, 0.943, 1.), 3.);
const COOL: Finish = Finish(v(0.014, 0.372, 0.44), 3.);
const STOP: Finish = Finish(v(1., 0.036, 0.009), 3.);
const VENT: Finish = Finish(v(0.65, 0.434, 0.227), 2.);
const SILHOUETTE: [[f32; 4]; 14] = [
    // Longitudinal position, half beam, centre deck and shoulder.
    // The wedge carries over both tyres. Neither opening lifts the bonnet.
    [-2.386, 0.953, 0.547, 0.522],
    [-2.202, 0.99, 0.597, 0.578],
    [-1.903, 1.014, 0.668, 0.656],
    [-1.622, 1.03, 0.727, 0.739],
    [-1.326, 1.034, 0.76, 0.783],
    [-0.977, 1.019, 0.794, 0.799],
    [-0.73, 0.995, 0.807, 0.811],
    [-0.23, 0.968, 0.809, 0.828],
    [318. / 1000., 0.998, 0.825, 0.857],
    [0.805, 1.045, 0.858, 0.916],
    [1.32, 1.077, 0.899, 0.939],
    [1.789, 1.076, 0.902, 0.93],
    [2.223, 1.045, 0.901, 0.917],
    [2.312, 1.005, 0.89, 0.896],
];
fn panel(m: &mut Mesh, pts: [V3; 4], axis: V3, f: Finish) {
    let [a, b, c, d] = pts;
    if (b - a).cross(d - a).dot(axis) >= 0. {
        m.panel(pts, f)
    } else {
        m.panel([a, d, c, b], f)
    }
}
fn line(m: &mut Mesh, a: V3, b: V3, r: f32, f: Finish) {
    m.rod(a, b, r, 6, f);
}

const ARCH_STEPS: usize = 44;
const OPENING: f32 = 0.378;
const FLARE: f32 = 0.398;
const FLOOR: f32 = 0.122;
const HOOD_END: f32 = -0.974;
const DOOR_FRONT: f32 = -0.742;
const DOOR_BACK: f32 = 0.607;

// A sheet has shared vertices along both curvatures. Taking the bisector
// of unit tangents avoids bias from closely spaced bevel control points.
// Split sheets at real breaks such as glazing gaskets and the inside lip.
fn sheet(
    m: &mut Mesh,
    width: usize,
    height: usize,
    outside: V3,
    sample: impl Fn(usize, usize) -> (V3, Finish),
) {
    let first = m.verts.len();
    let at = |i: usize, j: usize| first + i + width * j;
    for j in 0..height {
        for i in 0..width {
            let (p, f) = sample(i, j);
            m.vertex(
                p,
                ZERO,
                [
                    i as f32 / (width - 1) as f32,
                    j as f32 / (height - 1) as f32,
                ],
                f,
            );
        }
    }
    let i = width / 2;
    let j = height / 2;
    let c = m.verts[at(i, j)].p;
    let dx = c - m.verts[at(i - 1, j)].p;
    let dy = c - m.verts[at(i, j - 1)].p;
    let reverse = dx.cross(dy).dot(outside) < 0.;
    let tangent = |a: V3, p: V3, b: V3| (p - a).norm() + (b - p).norm();
    for j in 0..height {
        for i in 0..width {
            let k = at(i, j);
            let p = m.verts[k].p;
            let x = tangent(
                m.verts[at(i.saturating_sub(1), j)].p,
                p,
                m.verts[at((i + 1).min(width - 1), j)].p,
            );
            let y = tangent(
                m.verts[at(i, j.saturating_sub(1))].p,
                p,
                m.verts[at(i, (j + 1).min(height - 1))].p,
            );
            let n = x.cross(y).norm();
            m.verts[k].n = if reverse { -n } else { n };
            if i > 0 && j > 0 {
                let b = k as u32;
                let a = b - width as u32;
                if reverse {
                    m.quad(a - 1, b - 1, b, a)
                } else {
                    m.quad(a - 1, a, b, b - 1)
                }
            }
        }
    }
}

// Cast panels with a constant-radius edge and a three-way corner blend.
// The faces share normals analytically along all twelve rounds.
fn billet(m: &mut Mesh, center: V3, size: V3, q: Quat, r: f32, f: Finish) {
    let axes = q.axes();
    let half = size * 0.5 - ONE * r;
    for d in 0..3 {
        let a = (d + 1) % 3;
        let b = (d + 2) % 3;
        for sign in [-1., 1.] {
            let base = axes[d] * sign * half.array()[d];
            let u = axes[a] * sign;
            let v = axes[b];
            let samples = [-1., -0.429, 0., 0., 0.429, 1.];
            let first = m.verts.len() as u32;
            for (j, &y) in samples.iter().enumerate() {
                for (i, &x) in samples.iter().enumerate() {
                    let n = (axes[d] * sign + u * x + v * y).norm();
                    let p = base
                        + u * half.array()[a] * (if i < 3 { -1. } else { 1. })
                        + v * half.array()[b] * (if j < 3 { -1. } else { 1. });
                    let k = m.vertex(center + p + n * r, n, [x, y], f);
                    if i > 0 && j > 0 {
                        m.quad(k - 7, k - 6, k, k - 1)
                    }
                }
            }
            debug_assert_eq!(m.verts.len() as u32, first + 36);
        }
    }
}

fn lane(a: f32, b: f32, steps: usize) -> Vec<f32> {
    (0..=steps)
        .map(|i| mix(a, b, i as f32 / steps as f32))
        .collect()
}

fn deck(u: f32, z: f32) -> V3 {
    let [beam, center, edge] = section(&SILHOUETTE, z);
    let b = u.abs();
    // Two long press lines and a narrow chamfer, with a planar centre.
    let swage = smooth(0.595, 0.704, b);
    let shelf = smooth(0.833, 0.931, b);
    let lip = 0.008 * saturate((b - 0.963) / 0.037).powi(2);
    let spine = 0.008
        * (1. - smooth(0.012, 0.132, b))
        * smooth(-2.39, -1.7, z)
        * (1. - smooth(-1.22, -0.917, z));
    let y = center + (edge - center) * (swage * 0.62 + shelf * 0.38) - 0.006 * b * b
        + 0.011 * swage
        - 0.002 * shelf
        - lip;
    v(u * beam, y + spine, z)
}

// The diagonal swage and undercut are shared with the wheel returns.
// Their position follows the belt line, independent of the tyre radius.
fn flank(s: f32, z: f32, t: f32) -> V3 {
    let p = deck(s, z);
    let edge = 0.013 * (1. - (1. - saturate(t / 0.056)).powi(3));
    let forward = 1. - smooth(-0.898, 0.975, z);
    let fold = 0.13 + forward * 0.35;
    let door = smooth(-1.08, -0.79, z) * (1. - smooth(0.839, 1.083, z));
    let blade = 0.014 * smooth(fold - 0.09, fold, t) - 0.038 * smooth(fold, fold + 0.048, t);
    let waist = -0.031 * smooth(0.076, 0.758, t) + door * blade;
    let rocker = 0.02 * smooth(0.655, 0.87, t) - 0.029 * smooth(0.884, 1., t);
    let heel = FLOOR + 0.248 * smooth(1.769, 2.312, z);
    v(p.x + s * (edge + waist + rocker), mix(p.y, heel, t), z)
}

fn recess(p: V3, normal: V3, shade: Finish, d: f32) -> (V3, Finish) {
    let t = 1. - smooth(0.0022, 0.008, d);
    (
        p - normal * (t * 0.005),
        Finish(shade.0.lerp(VOID.0, t), 0.),
    )
}

fn bonnet(m: &mut Mesh, zs: &[f32]) {
    // The innermost and outermost columns form actual stamped edges.
    // The louvres below bridge the recessed floor of each air outlet.
    let half = [
        0., 0.045, 0.109, 0.166, 0.18, 0.188, 0.207, 0.222, 0.354, 0.505, 0.518, 0.537, 0.545,
        0.554, 0.605, 0.631, 0.6375, 0.6425, 0.649, 0.702, 0.769, 0.858, 0.913, 0.935, 0.955,
        0.976, 0.99, 1.,
    ];
    let mid = half.len() - 1;
    sheet(m, 2 * mid + 1, zs.len(), Y, |i, j| {
        let u: f32 = half[i.abs_diff(mid)] * if i < mid { -1. } else { 1. };
        let z = zs[j];
        let b = u.abs();
        let pocket = (b - 0.18).min(0.545 - b).min(z + 1.947).min(-1.212 - z);
        let cut = smooth(0., 0.027, pocket);
        let p = deck(u, z) - Y * (cut * 0.048);
        let finish = Finish(GRAPHITE.0.lerp(VOID.0, cut), 0.);
        let door = (DOOR_FRONT - z).max(z - DOOR_BACK).abs().max(0.855 - b);
        if door < 0.008 {
            return recess(p, X * u.signum(), finish, door);
        }
        let gap = (b - 0.64).max(z - HOOD_END).max(-2.327 - z).abs();
        recess(p, Y, finish, gap)
    });
}

fn hood_vent(m: &mut Mesh, s: f32) {
    for j in 0..5 {
        let z = -1.918 + j as f32 * 0.137;
        let angle = [
            (0., -0.018),
            (0.012, -0.011),
            (0.084, 0.004),
            (0.098, 0.0045),
            (0.104, 0.002),
            (0.108, -0.005),
        ];
        sheet(m, 5, angle.len(), Y, |i, k| {
            let (x, d) = angle[k];
            let p = deck(s * (0.19 + 0.343 * i as f32 / 4.), z + x);
            (p + Y * d, if k == 4 { GUN } else { STEALTH })
        });
    }
}

// At equal angles the lip stays circular even where the bonnet rises.
// The innermost edge leaves 34 mm of clearance around the moving tyre.
fn arch(hub: f32, s: f32, i: usize, r: f32) -> V3 {
    let a = (i.saturating_sub(1).min(ARCH_STEPS) as f32) * PI / ARCH_STEPS as f32;
    let y = if i == 0 || i == ARCH_STEPS + 2 {
        FLOOR
    } else {
        TYRE + r * a.sin()
    };
    let z = hub + r * a.cos();
    let top = deck(s, z);
    flank(s, z, (top.y - y) / (top.y - FLOOR))
}
// The front wheel tub narrows at its inboard edge to fit under the
// falling centre of the hood. Its outside lip retains the full clearance.
fn tub(hub: f32, s: f32, i: usize) -> V3 {
    let mut p = arch(hub, s, i, OPENING);
    p.x = s * if hub < 0. { 0.665 } else { 0.697 };
    if hub < 0. {
        p.y -= 0.028 * saturate((p.y - TYRE) / OPENING);
    }
    p
}
fn wheel_well(m: &mut Mesh, s: f32, hub: f32) {
    // Fold the pressed skin into the tub. A short chamfer catches a single
    // highlight without an applied fender, exposed fasteners or bolt-on flare.
    let n = X * s;
    let lip = [
        (OPENING, -0.009, TRIM),
        (0.38, -0.002, STEALTH),
        (0.384, 0.0007, GRAPHITE),
        (0.389, 0.001, GRAPHITE),
        (FLARE, 0., GRAPHITE),
    ];
    let count = ARCH_STEPS + 3;
    sheet(m, count, lip.len(), n, |i, j| {
        let (r, x, ink) = lip[j];
        (arch(hub, s, i, r) + n * x, ink)
    });
    let inner = |i| arch(hub, s, i, OPENING) - n * 0.009;
    sheet(m, count, 2, -Y, |i, j| {
        (if j == 1 { tub(hub, s, i) } else { inner(i) }, VOID)
    });
    // Close the inboard side of the wheel tub. Its lower edge sits
    // behind the tyre, well above the road and inside the sill.
    let center = m.vertex(v(tub(hub, s, 1).x, TYRE, hub), n, [0.5, 0.5], VOID);
    for i in 0..count {
        let p = tub(hub, s, i);
        let k = m.vertex(p, n, [p.z - hub, p.y - TYRE], VOID);
        if i > 0 {
            if s > 0. {
                m.tri(center, k, k - 1)
            } else {
                m.tri(center, k - 1, k)
            }
        }
    }
    wheels::brake(m, hub, s);
}

fn body(m: &mut Mesh) {
    // Include the end points of every opening on both mating surfaces.
    let mut spans = [
        lane(-2.386, FRONT - FLARE, 12),
        (1..=ARCH_STEPS + 1)
            .rev()
            .map(|i| arch(FRONT, 1., i, FLARE).z)
            .collect(),
        lane(FRONT + FLARE, BACK - FLARE, 34),
        (1..=ARCH_STEPS + 1)
            .rev()
            .map(|i| arch(BACK, 1., i, FLARE).z)
            .collect(),
        lane(BACK + FLARE, 2.312, 10),
    ];
    for z in [-2.327, HOOD_END] {
        let i = usize::from(z > -1.9);
        spans[i].extend([z - 0.009, z - 0.0023, z + 0.0023, z + 0.009]);
    }
    for z in [-1.947, -1.212] {
        let d = if z < -1.5 { 1. } else { -1. };
        spans[usize::from(d < 0.)].extend([z, z + d * 0.008, z + d * 0.027, z + d * 0.038]);
    }
    for z in [DOOR_FRONT, DOOR_BACK] {
        spans[2].extend([z - 0.009, z - 0.0022, z + 0.0022, z + 0.009]);
    }
    for span in &mut spans {
        span.sort_unstable_by(f32::total_cmp);
        span.dedup_by(|a, b| (*a - *b).abs() < 0.0001);
    }
    let mut deck_rows = vec![-2.386];
    for span in &spans {
        deck_rows.extend_from_slice(&span[1..])
    }
    bonnet(m, &deck_rows);
    for s in [-1., 1.] {
        for (k, zs) in spans.iter().enumerate() {
            let ts: &[f32] = if k == 1 || k == 3 {
                &[0., 0.019, 0.043, 0.075, 0.132, 0.243, 0.54, 0.866, 1.]
            } else {
                &[
                    0., 0.014, 0.042, 0.066, 0.094, 0.127, 0.178, 0.202, 0.245, 0.284, 0.316,
                    0.355, 0.391, 0.43, 0.462, 0.48, 0.505, 0.54, 0.572, 0.617, 0.672, 0.772,
                    0.824, 0.836, 0.844, 0.853, 0.885, 0.931, 1.,
                ]
            };
            sheet(m, zs.len(), ts.len(), X * s, |i, j| {
                let mut z = zs[i];
                let mut t = ts[j];
                if k == 1 || k == 3 {
                    let hub = if k == 1 { FRONT } else { BACK };
                    let d = (z - hub) / FLARE;
                    let y = if d.abs() > 0.99999 {
                        TYRE
                    } else {
                        TYRE + FLARE * (1. - d * d).sqrt()
                    };
                    let edge = deck(s, z).y;
                    t *= (edge - y) / (edge - FLOOR);
                }
                let gap = (DOOR_FRONT - z)
                    .max(z - DOOR_BACK)
                    .max((t - 0.84) * 0.6)
                    .abs();
                if k == 2 {
                    z += t * 0.077 * smooth(-0.924, -0.74, z) * (1. - smooth(0.64, 0.933, z))
                }
                let p = flank(s, z, t);
                let shade = GRAPHITE
                    .0
                    .lerp(GUN.0, 1. - smooth(0.066, 0.13, t))
                    .lerp(STEALTH.0, smooth(0.625, 0.735, t));
                recess(p, X * s, Finish(shade, 0.), gap)
            });
        }
        for hub in [FRONT, BACK] {
            wheel_well(m, s, hub);
            // Seal narrow bevel joints between the arc and the straight flank.
            for z in [hub - FLARE, hub + FLARE] {
                sheet(m, 3, 13, X * s, |i, j| {
                    let p = flank(s, z + (i as f32 - 1.) * 0.017, j as f32 / 12.);
                    (p - X * (s * 0.013), VOID)
                });
            }
        }
        hood_vent(m, s);
    }
}

fn sill(m: &mut Mesh, s: f32) {
    let n = X * s;
    // A carbon splitter follows the rocker and kicks up toward the rear vent.
    let section = [
        (-0.138, 0.147),
        (0.023, 0.16),
        (0.059, 0.136),
        (0.078, 0.113),
        (0.079, 0.093),
        (0.074, 0.082),
        (-0.132, 0.082),
    ];
    let rows = lane(-0.969, 0.992, 36);
    sheet(m, rows.len(), section.len(), n, |i, j| {
        let z = rows[i];
        let (x, y) = section[j];
        let kick = smooth(0.283, 0.886, z);
        let heel = 0.991 + kick * 0.026 - 0.025 * smooth(0.85, 0.98, z.abs());
        let p = v(s * (heel + x), y + kick * (y - 0.082) * 0.373, z);
        (p, if j < 4 { STEALTH } else { TRIM })
    });
    // The lower strakes flare into the quarter panel. Follow the actual
    // stamped surface so they never hover or sink around the undercut.
    let at = |z: f32, y: f32| {
        let edge = deck(s, z).y;
        flank(s, z, (edge - y) / (edge - FLOOR))
    };
    for blade in 0..4 {
        let start = -0.793 + 0.159 * blade as f32;
        let end = 0.925;
        let foot = 0.174 + 0.042 * blade as f32;
        let profile = [
            (-0.006, -0.012),
            (0.023, -0.012),
            (0.033, -0.005),
            (0.034, 0.001),
            (0.029, 0.007),
            (-0.006, 0.014),
        ];
        sheet(m, 25, profile.len(), n, |i, j| {
            let t = i as f32 / 24.;
            let z = mix(start, end, t);
            let f = 0.25 + 0.75 * smooth(0., 0.36, t);
            let (x, h) = profile[profile.len() - 1 - j];
            let y = foot + h * f + 0.012 * t + 0.046 * t * t;
            let coat = if blade == 0 && j == 2 {
                VENT
            } else if j < 3 {
                TRIM
            } else {
                INK
            };
            (at(z, y) + n * (x * f), coat)
        });
    }
    // A slim intake behind the front tyre, with vertical brass separators.
    let inlet = |u: f32, t: f32| {
        let z = mix(-0.888, -0.648, u) + t * 0.076;
        let y = 0.754 - 0.157 * t + u * 0.014;
        at(z, y) + n * 0.007
    };
    sheet(m, 9, 7, n, |i, j| {
        (inlet(i as f32 / 8., j as f32 / 6.), VOID)
    });
    for i in 0..5 {
        let u = i as f32 / 4.;
        sheet(m, 4, 8, n, |k, j| {
            let t = j as f32 / 7.;
            let r = [(-0.007, 0.), (-0.004, 0.011), (0.003, 0.011), (0.009, 0.)];
            let (dz, x) = r[k];
            (
                inlet(u, t) + Z * dz + n * x,
                if k == 1 { VENT } else { TRIM },
            )
        });
    }
    let grip = flank(s, 0.463, 0.102);
    let tilt = Quat::euler(Y * (s * 6.1));
    billet(m, grip, v(0.023, 0.037, 0.164), tilt, 0.007, TRIM);
    billet(
        m,
        grip + n * 0.013 + Z * 0.009,
        v(0.008, 0.015, 0.119),
        tilt,
        0.003,
        GUN,
    );
}

pub(super) fn shell() -> Mesh {
    let mut m = Mesh::default();
    body(&mut m);
    m.cuboid(v(0., 0.311, -0.106), v(1.315, 0.368, 4.372), INK);
    for s in [-1., 1.] {
        sill(&mut m, s);

        let at = |x, y, z| v(s * x, y, z);
        // Low-profile mirrors with painted housings and reflective insets.
        line(
            &mut m,
            at(0.79, 0.813, -0.558),
            at(0.985, 0.899, -0.573),
            0.019,
            STEALTH,
        );
        billet(
            &mut m,
            at(1.035, 0.921, -0.579),
            v(0.21, 0.09, 0.112),
            Quat::euler(Y * (s * 12.)),
            0.031,
            STEALTH,
        );
        billet(
            &mut m,
            at(1.038, 0.923, -0.521),
            v(0.163, 0.058, 0.02),
            Quat::euler(Y * (s * 12.)),
            0.009,
            CHROME,
        );
    }
    nose::shell(&mut m);
    tail::shell(&mut m);
    for vert in &mut m.verts {
        if vert.style == 0. {
            vert.style = schwartz::mesh::PAINT_STYLE;
        }
    }
    m
}

pub(super) fn windows() -> Mesh {
    let mut m = Mesh::default();

    // A low canopy sits between the flying buttresses. They meet the roof
    // ahead of the back axle and leave the head of the door glass exposed.
    let profile = [
        [-1.052, 0.791, 0.732, 0.862, 0.804],
        [-0.915, 0.855, 0.736, 0.876, 0.811],
        [-0.133, 1.197, 0.681, 0.861, 0.823],
        [-0.031, 1.224, 0.671, 0.856, 0.829],
        [0.693, 1.223, 0.658, 0.858, 0.89],
        [0.906, 1.173, 0.656, 0.862, 0.914],
        [1.761, 0.895, 0.785, 0.832, 0.903],
    ];
    let control = |i: usize, u: f32| {
        let [z, h, w, _, _] = profile[i];
        v(
            w * u,
            h - 0.032 * u.abs().powi(2),
            z + (if i < 2 { 0.067 } else { 0. }) * u * u,
        )
    };
    let windscreen = |u: f32, t: f32| {
        let bow = 0.028 * t * (1. - t);
        control(0, u).lerp(control(2, u), t) + Y * bow
    };
    let p = |i: usize, u: f32| {
        if i == 1 {
            windscreen(u, 0.15)
        } else {
            control(i, u)
        }
    };
    let belt = |i: usize, s: f32| {
        let [z, _, _, w, h] = profile[i];
        v(w * s, h - 0.011, z)
    };
    // Windshield, roof and rear glass are separate tangent strips.
    // All share the same curved rubber gaskets along their actual edges.
    sheet(&mut m, 25, 11, Y, |i, j| {
        let u = i as f32 / 12. - 1.;
        let t = j as f32 / 10.;
        (windscreen(u, t), BASE)
    });
    for (first, last, coat) in [(2, 5, TRIM), (5, 6, BASE)] {
        sheet(&mut m, 25, last - first + 1, Y, |i, j| {
            (p(first + j, i as f32 / 12. - 1.), coat)
        });
    }
    for k in [0, 2, 4, 5] {
        for j in -12..12 {
            let a = p(k, j as f32 / 12.);
            let b = p(k, (j + 1) as f32 / 12.);
            m.tube(a, b, 0.009, 0.009, 6, false, INK);
        }
    }
    for s in [-1., 1.] {
        for (first, last, coat) in [(0, 2, BASE), (2, 4, BASE), (4, 5, BASE), (5, 6, TRIM)] {
            let start = m.verts.len();
            let count = last - first;
            sheet(&mut m, count + 1, 2, X * s, |i, j| {
                let k = first + i;
                (if j == 0 { p(k, s) } else { belt(k, s) }, coat)
            });
            // The broad side window is flat toughened glass. Fit its
            // optical plane to both diagonals so the trim at the corners
            // cannot introduce a kink in the reflection.
            if first == 2 {
                let d = p(first, s) - belt(last, s);
                let e = p(last, s) - belt(first, s);
                let n = d.cross(e).norm() * s;
                for vert in &mut m.verts[start..] {
                    vert.n = n
                }
            }
        }
        for i in 0..6 {
            line(&mut m, p(i, s), p(i + 1, s), 0.018, TRIM);
            line(&mut m, belt(i, s), belt(i + 1, s), 0.013, TRIM);
        }
        line(&mut m, p(2, s), belt(1, s), 0.032, TRIM);
        line(&mut m, belt(4, s), p(4, s), 0.032, TRIM);
        line(
            &mut m,
            belt(4, s).lerp(belt(3, s), 0.23),
            p(4, s).lerp(p(3, s), 0.22),
            0.016,
            TRIM,
        );
        for j in 0..5 {
            let a = j as f32 * 0.154 + 0.103;
            let at = |t: f32| p(5, s).lerp(p(6, s), t) + X * (s * 0.012);
            let a0 = at(a);
            let a1 = at(a + 0.068);
            let d0 = belt(5, s).lerp(belt(6, s), a * 0.85);
            let d1 = belt(5, s).lerp(belt(6, s), a * 0.85 + 0.065);
            panel(&mut m, [a0, a1, d1, d0], X * s, VOID);
        }
    }
    for i in 0..7 {
        let t = i as f32 / 7.;
        let u = p(5, 1.).lerp(p(6, 1.), t) + Y * 0.042;
        m.block(
            v(0., u.y, u.z),
            v(2. * u.x, 0.033, 0.084),
            Quat::euler(X * 13.),
            TRIM,
        );
    }
    for vert in &mut m.verts {
        if vert.style == 0. {
            vert.style = schwartz::mesh::GLAZING_STYLE;
        }
    }
    m
}

pub(super) fn trim() -> Mesh {
    let mut m = Mesh::default();
    for s in [-1., 1.] {
        let at = |x, y, z| v(s * x, y, z);

        m.block(
            at(1.024, 0.919, -0.635),
            v(0.122, 0.01, 0.011),
            Quat::euler(Y * (s * 12.)),
            HOT,
        );
        m.cuboid(at(0.982, 0.073, 0.), v(0.078, 0.012, 1.874), COOL);
    }
    nose::trim(&mut m);
    tail::trim(&mut m);
    m
}

pub(super) fn turbine() -> Mesh {
    wheels::turbine()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_wells_clear_the_wheels_between_every_sample() {
        let wheel = turbine();
        let radius = wheel
            .verts
            .iter()
            .map(|q| q.p.y.hypot(q.p.z))
            .fold(0., f32::max);
        for hub in [FRONT, BACK] {
            for s in [-1., 1.] {
                for step in 1..=ARCH_STEPS {
                    let a = arch(hub, s, step, OPENING);
                    let b = arch(hub, s, step + 1, OPENING);
                    let p = a.lerp(b, 0.5);
                    let clearance = (p.y - TYRE).hypot(p.z - hub) - radius;
                    assert!(clearance > 0.032, "clearance {clearance}");
                    let inner = tub(hub, s, step);
                    assert!((inner.y - TYRE).hypot(inner.z - hub) > radius + 0.004);
                    let u = inner.x / section(&SILHOUETTE, inner.z)[0];
                    assert!(
                        inner.y < deck(u, inner.z).y - 0.003,
                        "wheel well above hood at {inner:?}"
                    );
                    let q = arch(hub, s, step, FLARE);
                    let top = deck(s, q.z);
                    assert!(top.y > q.y, "arch crosses shoulder at {q:?}");
                    assert!((flank(s, q.z, 0.) - top).len() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn painted_surfaces_have_valid_indices_and_unit_normals() {
        for (name, mesh) in [
            ("body", shell()),
            ("glass", windows()),
            ("lamps", trim()),
            ("wheel", turbine()),
        ] {
            let (triangles, remainder) = mesh.indices.as_chunks::<3>();
            assert!(remainder.is_empty());
            assert!(!triangles.is_empty());

            for v in &mesh.verts {
                assert!(v.p.len().is_finite());
                assert!((v.n.len() - 1.).abs() < 1e-4, "{name} {v:?}");
            }

            for face in triangles {
                let [a, b, c] = face.map(|k| mesh.verts[k as usize]);
                let cross = (b.p - a.p).cross(c.p - a.p);
                assert!(cross.len() > 1e-11, "{name} {face:?} {:?}", a.p);
                assert!(cross.dot(a.n + b.n + c.n) > 0., "winding {name} {face:?}");
            }
        }
    }

    #[test]
    fn panel_lines_recess_five_millimetres_and_meet_the_paint() {
        for normal in [X, -X, Y] {
            let p = normal * 0.92;
            let (seam, dark) = recess(p, normal, GRAPHITE, 0.);
            let (field, paint) = recess(p, normal, GRAPHITE, 0.009);
            assert!((normal.dot(field - seam) - 0.005).abs() < 1e-6);
            assert_eq!(field, p);
            assert_eq!(paint.0, GRAPHITE.0);
            assert!(dark.0.len() < paint.0.len() * 0.2);
        }
    }
}
