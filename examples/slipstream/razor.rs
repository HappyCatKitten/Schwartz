//! A low, angular four-wheel coupe. Local origin is at road height, front is -Z.
//! Body shell, glass, illuminated trim and spinning parts have separate poses.
use super::*;

const GRAPHITE: Finish = Finish(v(0.247, 0.279, 0.329), 0.);
const STEALTH: Finish = Finish(v(0.142, 0.164, 0.196), 0.);
const GUN: Finish = Finish(v(0.348, 0.371, 0.435), 0.);
const VOID: Finish = Finish(v(0.021, 0.026, 0.035), 5.);
const TRIM: Finish = Finish(v(0.076, 0.092, 0.116), 2.);
const CHROME: Finish = Finish(v(0.525, 0.605, 0.661), 2.);
const HOT: Finish = Finish(v(0.998, 0.284, 0.037), 3.);
const LED: Finish = Finish(v(0.537, 0.968, 1.), 3.);
const COOL: Finish = Finish(v(0.018, 0.773, 1.), 3.);
const STOP: Finish = Finish(v(1., 0.015, 0.051), 3.);
const VENT: Finish = Finish(v(0.981, 0.253, 0.027), 5.);
const SILHOUETTE: [[f32; 4]; 12] = [
    // Longitudinal position, half beam, centre deck, shoulder.
    [-2.386, 0.929, 0.505, 0.487],
    [-2.202, 0.975, 0.557, 0.551],
    [-1.794, 0.994, 0.617, 0.708],
    [-1.385, 1.016, 0.684, 0.814],
    [-1.022, 1.002, 0.734, 0.783],
    [-0.831, 0.965, 0.762, 0.75],
    [-0.1, 0.956, 0.745, 0.737],
    [0.832, 1.014, 0.779, 0.763],
    [1.32, 1.057, 0.849, 0.864],
    [1.776, 1.057, 0.847, 0.822],
    [2.223, 1.006, 0.836, 0.789],
    [2.312, 0.967, 0.816, 0.78],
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
const FLARE: f32 = 0.46;
const FLOOR: f32 = 0.122;
const HOOD_END: f32 = -0.974;
const DOOR_FRONT: f32 = -0.742;
const DOOR_BACK: f32 = 0.217;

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
    let distance = (z - FRONT).abs().min((z - BACK).abs());
    let swell = 1. - smooth(0.072, 0.505, distance);
    let arch = if z < 0. { 0.053 } else { 0.009 };
    let width = beam + 0.017 * swell * smooth(0.59, 0.955, b);
    let ridge = (edge - center + 0.008 + swell * arch) * smooth(0.601, 0.948, b);
    let lip = 0.022 * saturate((b - 0.934) / 0.066).powi(2);
    let spine = 0.009
        * (1. - smooth(0.01, 0.132, b))
        * smooth(-2.39, -1.7, z)
        * (1. - smooth(-1.22, -0.917, z));
    v(u * width, center - 0.012 * b * b + ridge - lip + spine, z)
}

// The side skin and wheel-arch returns use exactly the same shoulder and
// lower door cross section. t runs from the shoulder to the rocker panel.
fn flank(s: f32, z: f32, t: f32) -> V3 {
    let p = deck(s, z);
    let round = 0.018 * (1. - (1. - saturate(t / 0.078)).powi(3));
    let cut = 0.016 * smooth(0.053, 0.133, t) + 0.039 * smooth(0.105, 0.598, t);
    let rocker = 0.029 * smooth(0.625, 0.854, t) - 0.028 * smooth(0.873, 1., t);
    v(p.x + s * (round - cut + rocker), mix(p.y, FLOOR, t), z)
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
    p.x = s * 0.697;
    if hub < 0. {
        p.y -= 0.028 * saturate((p.y - TYRE) / OPENING);
    }
    p
}
fn wheel_well(m: &mut Mesh, s: f32, hub: f32) {
    let n = X * s;
    let outer = if hub < 0. { 1.061 } else { 1.105 };
    let lip = [
        (OPENING, -0.013, 0., STEALTH),
        (0.38, -0.006, 0., GRAPHITE),
        (0.384, -0.001, 0., GUN),
        (0.39, 0.001, 0., GUN),
        (0.412, 0.001, 0., GUN),
        (0.421, 0., 0., GUN),
        (0.428, -0.003, 0., GRAPHITE),
        (0.434, -0.008, 0.08, GRAPHITE),
        (0.444, -0.012, 0.45, GRAPHITE),
        (0.454, -0.009, 0.901, GRAPHITE),
        (FLARE, 0., 1., GRAPHITE),
    ];
    let count = ARCH_STEPS + 3;
    sheet(m, count, lip.len(), n, |i, j| {
        let (r, x, t, ink) = lip[j];
        let mut p = arch(hub, s, i, r);
        p.x = mix(s * (outer + x), p.x, t);
        (p, ink)
    });
    let inner = |i| {
        let mut p = arch(hub, s, i, OPENING);
        p.x = s * (outer - 0.013);
        p
    };
    sheet(m, count, 2, -Y, |i, j| {
        (if j == 1 { tub(hub, s, i) } else { inner(i) }, VOID)
    });
    // Close the inboard side of the wheel tub. Its lower edge sits
    // behind the tyre, well above the road and inside the sill.
    let center = m.vertex(v(s * 0.697, TYRE, hub), n, [0.5, 0.5], VOID);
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
    for i in 0..7 {
        let step = 1 + ((2 * i + 1) * ARCH_STEPS + 7) / 14;
        let mut p = arch(hub, s, step, 0.403);
        p.x = s * (outer + 0.0005);
        m.tube(p, p + n * 0.004, 0.0095, 0.0085, 9, true, CHROME);
        m.rod(p + n * 0.004, p + n * 0.0048, 0.0043, 6, VOID);
    }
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
                    0., 0.014, 0.042, 0.066, 0.094, 0.127, 0.195, 0.324, 0.466, 0.572, 0.617,
                    0.672, 0.772, 0.824, 0.836, 0.844, 0.853, 0.885, 0.931, 1.,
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
                    z += t * 0.081 * smooth(-0.86, -0.76, z) * (1. - smooth(0.27, 0.75, z))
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
    let vent = |u: f32, t: f32| {
        let start = 0.276 + 0.116 * t;
        let end = 0.811 + 0.059 * t;
        let z = mix(start, end, u);
        let y = mix(0.627 - 0.396 * t, 0.694 - 0.446 * t, u);
        let edge = deck(s, z).y;
        flank(s, z, (edge - y) / (edge - FLOOR)) + n * (0.019 + 0.013 * u)
    };
    sheet(m, 10, 14, n, |i, j| {
        (vent(i as f32 / 9., j as f32 / 13.), VOID)
    });
    for v in [0., 1.] {
        sheet(m, 10, 2, Y, |i, j| {
            let p = vent(i as f32 / 9., v);
            (p - n * (j as f32 * 0.058), STEALTH)
        });
        sheet(m, 10, 2, Z, |i, j| {
            let p = vent(v, i as f32 / 9.);
            (p - n * (j as f32 * 0.061), STEALTH)
        });
    }
    for j in 1..=6 {
        let t = j as f32 / 7.;
        let blade = [
            (0.0, 0.004),
            (0.019, 0.003),
            (0.031, -0.001),
            (0.033, -0.006),
            (0.031, -0.01),
            (0.0, -0.013),
        ];
        sheet(m, 8, blade.len(), n, |i, k| {
            let u = i as f32 / 7.;
            let (x, y) = blade[k];
            let p = vent(u, t) + n * x + Y * y;
            (p, if k == 2 { CHROME } else { TRIM })
        });
    }
    for j in 0..12 {
        let t = j as f32 / 12.;
        let d = (j + 1) as f32 / 12.;
        for v in [0., 1.] {
            m.tube(
                vent(t, v) + n * 0.003,
                vent(d, v) + n * 0.003,
                0.0058,
                0.0058,
                6,
                false,
                VENT,
            );
        }
        m.tube(
            vent(0., t) + n * 0.003,
            vent(0., d) + n * 0.003,
            0.006,
            0.006,
            6,
            false,
            VENT,
        );
    }
    let grip = flank(s, 0.087, 0.093);
    let tilt = Quat::euler(Y * (s * 2.7));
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
    m.cuboid(v(0., 0.311, 0.), v(1.43, 0.368, 4.522), INK);
    for s in [-1., 1.] {
        sill(&mut m, s);

        // Recessed front intake, splitters and small canards.
        let at = |x, y, z| v(s * x, y, z);
        panel(
            &mut m,
            [
                at(0.391, 0.122, -2.438),
                at(0.425, 0.273, -2.374),
                at(0.583, 0.24, -2.307),
                at(0.564, 0.122, -2.325),
            ],
            -Z,
            GUN,
        );
        panel(
            &mut m,
            [
                at(0.975, 0.109, -2.41),
                at(0.878, 0.278, -2.392),
                at(0.814, 0.215, -2.283),
                at(0.724, 0.124, -2.301),
            ],
            -Z,
            GRAPHITE,
        );

        for j in 0..3 {
            m.block(
                at(0.979, 0.185 + 0.041 * j as f32, -2.213),
                v(0.082, 0.013, 0.226),
                Quat::euler(X * (-9.)),
                TRIM,
            );
        }
        // Angular side mirror pods, rear fender louvres and exhaust tips.
        line(
            &mut m,
            at(0.79, 0.762, -0.558),
            at(0.985, 0.852, -0.573),
            0.019,
            STEALTH,
        );
        billet(
            &mut m,
            at(1.035, 0.891, -0.579),
            v(0.21, 0.09, 0.112),
            Quat::euler(Y * (s * 12.)),
            0.031,
            STEALTH,
        );
        billet(
            &mut m,
            at(1.038, 0.893, -0.521),
            v(0.163, 0.058, 0.02),
            Quat::euler(Y * (s * 12.)),
            0.009,
            CHROME,
        );
        // Anchor the raised wing down through the rear deck.
        billet(
            &mut m,
            at(0.681, 0.85, 2.185),
            v(0.057, 0.118, 0.139),
            Quat::euler(X * (-16.)),
            0.015,
            TRIM,
        );
        for j in 0..3 {
            m.block(
                at(0.528 + j as f32 * 0.114, 0.225, 2.281),
                v(0.104, 0.095, 0.147),
                Quat::euler(X * 10.),
                TRIM,
            );
            m.cuboid(
                at(0.528 + j as f32 * 0.114, 0.225, 2.363),
                v(0.091, 0.069, 0.014),
                VOID,
            );
        }
    }
    // Fold the leading edge down to the brow over the lamps.
    let brow = [
        (0., 0.),
        (0.011, 0.002),
        (0.019, 0.007),
        (0.023, 0.014),
        (0.024, 0.022),
    ];
    sheet(&mut m, 35, brow.len(), -Z, |i, j| {
        let u = i as f32 / 17. - 1.;
        let (dz, dy) = brow[j];
        (deck(u, -2.386) - Y * dy - Z * dz, GRAPHITE)
    });
    let fascia = [
        (0.364, -2.367, 1.868, 0.228, 0.066, 0.023, VOID),
        (0.451, -2.385, 1.863, 0.032, 0.049, 0.012, STEALTH),
        (0.264, -2.368, 1.891, 0.022, 0.085, 0.008, TRIM),
        (0.199, -2.303, 1.944, 0.186, 0.112, 0.034, VOID),
        (0.109, -2.234, 2.013, 0.062, 0.436, 0.025, TRIM),
        (0.132, -2.345, 2.032, 0.018, 0.211, 0.008, GRAPHITE),
        (0.47, 2.265, 1.928, 0.646, 0.118, 0.043, STEALTH),
        (0.628, 2.329, 1.917, 0.162, 0.029, 0.012, VOID),
        (0.346, 2.327, 1.91, 0.103, 0.058, 0.022, TRIM),
    ];
    for (y, z, w, h, d, r, finish) in fascia {
        billet(&mut m, v(0., y, z), v(w, h, d), Quat::IDENTITY, r, finish);
    }
    for j in -9..=9 {
        m.cuboid(
            v(0.046 * j as f32, 0.189, -2.349),
            v(0.011, 0.112, 0.052),
            TRIM,
        );
    }

    for i in -4..=4 {
        m.block(
            v(i as f32 * 0.093, 0.181, 2.201),
            v(0.015, 0.12, 0.425),
            Quat::euler(X * (-15.)),
            TRIM,
        );
    }
    m.block(
        v(0., 0.898, 2.186),
        v(2.016, 0.102, 0.245),
        Quat::euler(-X * 16.),
        GRAPHITE,
    );
    m.block(
        v(0., 0.966, 2.243),
        v(2.034, 0.027, 0.165),
        Quat::euler(-X * 7.),
        GUN,
    );
    for vert in &mut m.verts {
        if vert.style == 0. {
            vert.style = schwartz::mesh::PAINT_STYLE;
        }
    }
    m
}

pub(super) fn windows() -> Mesh {
    let mut m = Mesh::default();

    let profile = [
        [-0.985, 0.747, 0.702, 0.783, 0.742],
        [-0.867, 0.815, 0.727, 0.814, 0.744],
        [-0.214, 1.161, 0.658, 0.854, 0.737],
        [-0.127, 1.191, 0.651, 0.851, 0.739],
        [0.764, 1.191, 0.635, 0.83, 0.757],
        [0.958, 1.136, 0.625, 0.81, 0.766],
        [1.681, 0.842, 0.714, 0.749, 0.808],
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
            line(&mut m, p(i, s), p(i + 1, s), 0.018, CHROME);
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
        m.cuboid(at(0.596, 0.419, -2.413), v(0.577, 0.021, 0.012), LED);
        m.cuboid(at(0.641, 0.328, -2.407), v(0.328, 0.012, 0.015), LED);
        m.cuboid(at(0.917, 0.405, -2.402), v(0.046, 0.066, 0.018), HOT);
        for j in 0..4 {
            m.cuboid(
                at(0.942, 0.38 + j as f32 * 0.017, -2.357),
                v(0.013, 0.009, 0.094),
                HOT,
            );
        }
        m.block(
            at(1.024, 0.885, -0.635),
            v(0.122, 0.01, 0.011),
            Quat::euler(Y * (s * 12.)),
            HOT,
        );
        m.cuboid(at(0.982, 0.073, 0.), v(0.078, 0.012, 1.874), COOL);
        m.cuboid(at(0.721, 0.642, 2.351), v(0.439, 0.028, 0.018), STOP);
        for j in 0..7 {
            m.block(
                at(0.55 + 0.06 * j as f32, 0.599, 2.35),
                v(0.021, 0.04, 0.021),
                Quat::euler(Z * (s * -30.)),
                STOP,
            );
        }
    }
    m.cuboid(v(0., 0.079, -2.421), v(1.806, 0.009, 0.036), COOL);
    m.cuboid(v(0., 0.64, 2.351), v(0.996, 0.012, 0.022), STOP);
    m.cuboid(v(0., 0.94, 2.31), v(0.685, 0.012, 0.01), STOP);
    m
}

pub(super) fn turbine() -> Mesh {
    let mut m = Mesh::default();
    m.tube(-X * 0.113, X * 0.113, TYRE, TYRE, 96, false, RUBBER);
    for s in [-1., 1.] {
        let n = X * s;
        // Revolve the sidewall and rolled rim as continuous contours.
        // Each profile moves from the tread inward toward the axle.
        let rubber = [
            (0.113, TYRE),
            (0.129, 0.342),
            (0.143, 0.336),
            (0.152, 0.326),
            (0.155, 0.314),
            (0.155, 0.302),
            (0.153, 0.299),
        ];
        let bead = [
            (0.152, 0.303),
            (0.159, 0.303),
            (0.164, 0.301),
            (0.166, 0.299),
            (0.166, 0.296),
            (0.163, 0.293),
            (0.161, 0.291),
        ];
        let lip = [
            (0.161, 0.292),
            (0.164, 0.265),
            (0.18, 0.264),
            (0.185, 0.262),
            (0.187, 0.259),
            (0.186, 0.255),
            (0.183, 0.253),
            (0.161, 0.251),
        ];
        for (profile, coat) in [(&rubber[..], RUBBER), (&bead[..], INK), (&lip[..], TRIM)] {
            sheet(&mut m, 97, profile.len(), n, |i, j| {
                let (x, r) = profile[j];
                let (sin, cos) = (i as f32 * TAU / 96.).sin_cos();
                (n * x + v(0., cos, sin) * r, coat)
            });
        }
        m.rod(n * 0.15, n * 0.156, 0.258, 64, VOID);
        m.rod(n * 0.156, n * 0.159, 0.202, 48, TRIM);
        let ring = |t: f32, r: f32, x: f32| n * x + v(0., t.cos(), t.sin()) * r;
        for i in 0..12 {
            let a = i as f32 * TAU / 12.;
            let a0 = ring(a, 0.06, 0.183);
            let a1 = ring(a + 0.22, 0.06, 0.183);
            let b0 = ring(a + 0.29, 0.259, 0.181);
            let b1 = ring(a + 0.415, 0.259, 0.181);
            let r0 = ring(a + 0.109, 0.06, 0.192);
            let r1 = ring(a + 0.344, 0.259, 0.188);
            panel(&mut m, [a0, b0, r1, r0], n, STEEL);
            panel(&mut m, [r0, r1, b1, a1], n, ALLOY);
            line(&mut m, a0, b0, 0.004, CHROME);
            let pin = ring(a, 0.077, 0.191);
            line(&mut m, pin, pin + n * 0.009, 0.006, CHROME);
            sheet(&mut m, 8, 2, n, |j, k| {
                (
                    ring(a + 0.415 * j as f32 / 7., 0.271 + 0.01 * k as f32, 0.166),
                    HOT,
                )
            });
        }
        for (z, r, material) in [
            (0.188, 0.086, TRIM),
            (0.196, 0.041, ALLOY),
            (0.201, 0.032, INK),
        ] {
            m.rod(n * (z - 0.03), n * z, r, 16, material);
        }
        for x in [0.035, 0.093] {
            m.tube(
                n * x,
                n * (x + 0.009),
                TYRE + 0.0007,
                TYRE + 0.0007,
                96,
                false,
                INK,
            );
        }
    }
    m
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
                    let u = inner.x / (section(&SILHOUETTE, inner.z)[0] + 0.017);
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
