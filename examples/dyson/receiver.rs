//! Eclipse induction receiver. Its two bearing races can turn independently
//! behind the collector, which stays registered to the equatorial truss.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const TILE: Finish = Finish(v(0.536, 0.509, 0.449), 1.);
const CLAY: Finish = Finish(v(0.339, 0.332, 0.302), 13.);
const WHITE: Finish = Finish(v(0.701, 0.682, 0.615), 13.);
const NICKEL: Finish = Finish(v(0.714, 0.729, 0.727), 2.);
const TITANIUM: Finish = Finish(v(0.372, 0.373, 0.369), 2.);
const BLUE: Finish = Finish(v(0.495, 0.663, 0.732), 3.);
const PILOT: Finish = Finish(v(1., 0.543, 0.242), 3.);
const RUBBER: Finish = Finish(v(0.073, 0.078, 0.082), 5.);
const COPPER: Finish = Finish(v(0.741, 0.477, 0.315), 10.);
const BRONZE: Finish = Finish(v(0.483, 0.337, 0.239), 10.);
const GOLD: Finish = Finish(v(0.825, 0.629, 0.398), 10.);
const POLISHED: Finish = Finish(v(0.901, 0.902, 0.887), 11.);
const INK: Finish = Finish(v(0.104, 0.114, 0.119), 13.);
const FRAME: Finish = Finish(v(0.198, 0.212, 0.217), 13.);
const RED: Finish = Finish(v(0.486, 0.207, 0.102), 13.);
const PLASMA: Finish = Finish(v(1., 0.631, 0.286), 14.);
const LENS: Finish = Finish(v(0.038, 0.064, 0.09), 15.);
const SAFFRON: Finish = Finish(v(0.937, 0.428, 0.071), 13.);
const COOLANT: Finish = Finish(v(0.021, 0.348, 0.516), 3.);
const ENAMEL: Finish = Finish(v(0.041, 0.119, 0.154), 13.);
const DEG: f32 = PI / 180.;

pub(super) fn receiver() -> (Mesh, Mesh, Mesh) {
    let mut fixed = Mesh::empty(98_000, 312_000);
    let mut fan = Mesh::empty(20_000, 84_000);
    let mut wheel = Mesh::empty(40_000, 92_000);
    collector(&mut fixed);
    manifold(&mut fixed);
    bridge(&mut fixed);
    yokes(&mut fixed);
    impeller(&mut fan);
    armature(&mut wheel);
    for part in [&mut fixed, &mut fan, &mut wheel] {
        super::occlusion::bake(part, 0.071);
    }
    (fixed, fan, wheel)
}

// A right handed local frame, radial / tangential / axial.
fn radial(a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    v(c, s, 0.)
}
fn at(a: f32, r: f32, y: f32, z: f32) -> V3 {
    let d = radial(a);
    d * r + Z.cross(d) * y + Z * z
}

// Turn a closed CCW (radius,z) section. Split vertices across the profile
// for crisp tool cuts and interpolate around the spindle for clean highlights.
fn turn(m: &mut Mesh, path: &[(f32, f32)], span: [f32; 2], n: usize, f: Finish) {
    let [a, b] = span;
    for i in 0..path.len() {
        let (r, z) = path[i];
        let (s, w) = path[(i + 1) % path.len()];
        for j in 0..=n {
            let u = j as f32 / n as f32;
            let d = radial(mix(a, b, u));
            let normal = (d * (w - z) - Z * (s - r)).norm();
            let k = m.vertex(d * r + Z * z, normal, [u, 0.], f);
            m.vertex(d * s + Z * w, normal, [u, 1.], f);
            if j > 0 {
                m.quad(k - 2, k, k + 1, k - 1);
            }
        }
    }
    if b - a < TAU - 0.0001 {
        for (angle, sign) in [(a, -1.), (b, 1.)] {
            let d = radial(angle);
            let normal = Z.cross(d) * sign;
            let k = m.verts.len() as u32;
            for &(r, z) in path {
                m.vertex(d * r + Z * z, normal, [r, z], f);
            }
            for i in 1..path.len() as u32 - 1 {
                if sign < 0. {
                    m.tri(k, k + i, k + i + 1);
                } else {
                    m.tri(k, k + i + 1, k + i);
                }
            }
        }
    }
}

fn segment(m: &mut Mesh, dims: [f32; 4], span: [f32; 2], f: Finish) {
    let [r, s, z, w] = dims;
    let c = ((s - r).min(w - z) * 0.154).min(0.064);
    let path = [
        (r + c, z),
        (s - c, z),
        (s, z + c),
        (s, w - c),
        (s - c, w),
        (r + c, w),
        (r, w - c),
        (r, z + c),
    ];
    let n = (((span[1] - span[0]) * r.sqrt() * 12.).ceil() as usize).max(2);
    turn(m, &path, span, n, f);
}
fn ring(m: &mut Mesh, dims: [f32; 4], f: Finish) {
    segment(m, dims, [0., TAU], f);
}

// Eight-sided milled block with a perimeter bevel on both end plates.
fn pad(m: &mut Mesh, a: f32, p: V3, size: V3, f: Finish) {
    let half = size * 0.5;
    let cut = half.x.min(half.y) * 0.34;
    let h = (cut * 0.46).min(half.z * 0.44).min(0.055);
    let profile = |b: f32, z: f32| {
        let x = half.x - b;
        let y = half.y - b;
        let c = cut - b * 0.58;
        [
            (x - c, -y),
            (x, -y + c),
            (x, y - c),
            (x - c, y),
            (-x + c, y),
            (-x, y - c),
            (-x, -y + c),
            (-x + c, -y),
        ]
        .map(|(r, t)| p + at(a, r, t, z))
    };
    let slices = [
        profile(h, -half.z),
        profile(0., -half.z + h),
        profile(0., half.z - h),
        profile(h, half.z),
    ];
    for pair in slices.windows(2) {
        for i in 0..8 {
            let j = (i + 1) % 8;
            m.panel([pair[0][i], pair[0][j], pair[1][j], pair[1][i]], f);
        }
    }
    for (points, sign) in [(slices[0], -1.), (slices[3], 1.)] {
        let k = m.verts.len() as u32;
        for q in points {
            m.vertex(q, Z * sign, [q.x, q.y], f);
        }
        for i in 1..7 {
            if sign < 0. {
                m.tri(k, k + i + 1, k + i);
            } else {
                m.tri(k, k + i, k + i + 1);
            }
        }
    }
}

fn tab(m: &mut Mesh, a: f32, p: V3, size: V3, f: Finish) {
    m.block(p, size, Quat::axis(Z, a), f);
}

fn stud(m: &mut Mesh, p: V3, r: f32, sign: f32) {
    let d = Z * (r * sign);
    m.tube(p - d * 0.1, p + d * 0.24, r, r * 0.92, 10, false, TITANIUM);
    m.tube(
        p + d * 0.23,
        p + d * 0.55,
        r * 0.73,
        r * 0.66,
        6,
        true,
        POLISHED,
    );
}

// Parallel-transport the section along a formed pipe. Ends sink into collars.
fn pipe(m: &mut Mesh, points: &[V3], r: f32, f: Finish) {
    let mut axis = if (points[1] - points[0]).norm().z.abs() < 0.94 {
        Z
    } else {
        Y
    };
    for (i, &p) in points.iter().enumerate() {
        let t = (points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)]).norm();
        axis = (axis - t * t.dot(axis)).norm();
        let other = t.cross(axis);
        let k = m.verts.len() as u32;
        for l in 0..10 {
            let u = l as f32 / 10.;
            let (s, c) = (u * TAU).sin_cos();
            let n = axis * c + other * s;
            m.vertex(p + n * r, n, [u, i as f32], f);
        }
        if i > 0 {
            for j in 0..10 {
                let b = k + (j + 1) % 10;
                m.quad(k + j - 10, b - 10, b, k + j);
            }
        }
    }
}

fn line(m: &mut Mesh, controls: [V3; 4], r: f32, f: Finish) {
    let [p, q, s, t] = controls;
    let points: [V3; 17] = std::array::from_fn(|i| {
        let u = i as f32 / 16.;
        p.lerp(q, u)
            .lerp(q.lerp(s, u), u)
            .lerp(q.lerp(s, u).lerp(s.lerp(t, u), u), u)
    });
    pipe(m, &points, r, f);
}

// The front optical window has a luminous central focus and a darker lens
// between the focus and the annular pilot. The axis has its own vertex.
fn collector(m: &mut Mesh) {
    ring(m, [0.25, 0.666, -1.295, 1.278], FRAME);
    ring(m, [0.64, 0.717, -1.209, -0.942], TITANIUM);
    ring(m, [0.635, 0.712, 0.672, 1.135], NICKEL);
    ring(m, [0.57, 0.69, -1.369, -1.148], NICKEL);
    ring(m, [0.493, 0.595, -1.437, -1.243], GOLD);
    ring(m, [0.435, 0.506, -1.453, -1.297], INK);
    ring(m, [0.403, 0.448, -1.449, -1.383], POLISHED);
    // Discontinuous segments and radial shims around the optical pickup.
    for i in 0..24 {
        let a = i as f32 * TAU / 24.;
        let f = if i % 4 == 2 { PILOT } else { BRONZE };
        segment(m, [0.42, 0.445, -1.459, -1.438], [a - 0.108, a + 0.108], f);
        tab(
            m,
            a,
            at(a, 0.421, 0., -1.462),
            v(0.069, 0.011, 0.007),
            FRAME,
        );
    }
    let center = m.vertex(-Z * 1.527, -Z, [0.5, 0.5], Finish(v(1., 0.923, 0.716), 14.));
    const N: u32 = 84;
    for (i, (r, f)) in [
        (0.097, Finish(v(1., 0.819, 0.475), 14.)),
        (0.124, PLASMA),
        (0.167, Finish(v(0.771, 0.333, 0.125), 14.)),
        (0.204, Finish(v(0.231, 0.096, 0.049), 14.)),
        (0.215, Finish(v(0.125, 0.08, 0.051), 14.)),
        // Split the interface so that each face carries one material.
        (0.215, LENS),
        (0.29, LENS),
        (0.357, LENS),
        (0.424, LENS),
    ]
    .into_iter()
    .enumerate()
    {
        let base = m.verts.len() as u32;
        for j in 0..N {
            let d = radial(TAU * j as f32 / N as f32);
            let xy = d * r;
            let p = xy - Z * (1.527 - r * r * 0.49);
            let k = m.vertex(p, (xy * 0.98 - Z).norm(), [xy.x + 0.5, xy.y + 0.5], f);
            let next = base + (j + 1) % N;
            if i == 0 {
                m.tri(center, next, k);
            } else if m.verts[(k - N) as usize].style == f.1 {
                m.quad(k - N, next - N, next, k);
            }
        }
    }
    // Twenty-four curved iris leaves mask the edge of the focusing lens.
    // The recess between each blade and its raised, rubbed edge catches a
    // different angle of the incoming light.
    let pitch = TAU / 24.;
    for i in 0..24 {
        let blade = |r: f32, w: f32, h: f32| {
            let angle = (i as f32 + w) * pitch + 0.38 * ((0.402 - r) / 0.146).powi(2);
            at(angle, r, 0., -1.534 + 0.49 * r * r - h)
        };
        for j in 0..6 {
            let r0 = 0.402 - 0.024 * j as f32;
            let r1 = r0 - 0.024;
            for (w0, w1, d0, d1, f) in [
                (0., 0.055, 0.001, 0.002, INK),
                (0.055, 0.128, 0.002, 0.008, BRONZE),
                (
                    0.128,
                    1.,
                    0.008,
                    0.001,
                    if i % 3 == 1 { TITANIUM } else { FRAME },
                ),
            ] {
                m.panel(
                    [
                        blade(r0, w0, d0),
                        blade(r1, w0, d0),
                        blade(r1, w1, d1),
                        blade(r0, w1, d1),
                    ],
                    f,
                );
            }
        }
    }
    ring(m, [0.25, 0.264, -1.516, -1.498], BRONZE);
    for i in 0..6 {
        let a = i as f32 * TAU / 6.;
        optical_clamps(m, a);
        segment(
            m,
            [0.505, 0.694, -1.461, -1.307],
            [a - 0.155, a + 0.155],
            FRAME,
        );
        stud(m, at(a, 0.608, 0., -1.46), 0.047, -1.);
        // Each opposing pair of pickups has a cold reference window.
        // Leave the indexed bronze sectors between them exposed.
        segment(
            m,
            [0.577, 0.671, -1.388, -1.355],
            [a + 0.211, a + 0.836],
            INK,
        );
        segment(
            m,
            [0.594, 0.638, -1.397, -1.379],
            [a + 0.254, a + 0.792],
            ENAMEL,
        );
        segment(
            m,
            [0.602, 0.627, -1.402, -1.392],
            [a + 0.281, a + 0.613],
            COOLANT,
        );
        for j in 0..2 {
            let b = a + 0.666 + j as f32 * 0.074;
            tab(m, b, at(b, 0.615, 0., -1.398), v(0.052, 0.019, 0.014), GOLD);
        }
    }
    // A removable back cap with amber access tabs.
    m.tube(Z * 1.204, Z * 1.389, 0.613, 0.489, 64, true, TITANIUM);
    ring(m, [0.22, 0.459, 1.364, 1.414], INK);
    ring(m, [0.272, 0.297, 1.403, 1.423], BLUE);
    m.tube(Z * 1.38, Z * 1.465, 0.212, 0.155, 12, true, GOLD);
    for j in 0..12 {
        let a = j as f32 * TAU / 12.;
        stud(m, at(a, 0.387, 0., 1.413), 0.044, 1.);
    }
}

// Twisted hollow vanes. The rounded leading edge and the asymmetric pressure
// and suction faces run from the root collar into the outer retaining band.
fn vane(m: &mut Mesh, a: f32) {
    // Sample both noses more densely to resolve the small trailing radius.
    let section: [(f32, f32); 32] = std::array::from_fn(|i| {
        let phi = i as f32 * TAU / 32.;
        let (s, c) = (phi - 0.408 * (2. * phi).sin()).sin_cos();
        let w = 0.5 * (1. - c);
        (w, s * (1.55 - 0.881 * w))
    });
    let pos = |u: f32, j: usize| {
        let (w, h) = section[j];
        let r = mix(0.865, 1.666, u);
        let phase = a + u * (0.186 + u * 0.398);
        let y = 0.052 * h + w * mix(0.341, 0.52, u) - 0.165 * w * (1. - w);
        let z = mix(-1.152, -0.815, u * u) + w * (0.85 - 0.262 * u);
        radial(phase + y / r) * r + Z * z
    };
    let n = section.len();
    let width = n as u32;
    for i in 0..=13 {
        let u = i as f32 / 13.;
        for (j, &(chord, _)) in section.iter().enumerate() {
            let d = pos(u + 0.001, j) - pos(u - 0.001, j);
            let p = pos(u, j);
            let old = pos(u, (j + n - 1) % n);
            let new = pos(u, (j + 1) % n);
            let norm = ((p - old).norm() + (new - p).norm()).cross(d).norm();
            let tint = match j {
                0..=4 | 29..=31 => POLISHED.0,
                5..=11 => NICKEL.0,
                _ => TITANIUM.0,
            };
            // The hotter inboard blade footprints carry a straw-to-plum
            // oxide gradient. Offset it for the stagger of each casting.
            let temper = (1. - u).powi(3) * (0.69 + 0.22 * (5. * a).sin());
            let straw = v(0.718, 0.516, 0.345).lerp(v(0.376, 0.289, 0.375), chord);
            // Bluing along the cooler trailing face. The silver leading
            // edge stays uncoated, as does a narrow wear band at the tip.
            let blue = (1. - (u - 0.69).abs() * 3.6).max(0.) * (chord * 6.).min(1.);
            let tint = tint
                .lerp(straw, temper)
                .lerp(v(0.17, 0.276, 0.399), blue * 0.58);
            let k = m.vertex(p, norm, [u, j as f32 / n as f32], Finish(tint, 2.));
            if i > 0 {
                let b = if j + 1 == n { k + 1 - width } else { k + 1 };
                m.quad(k - width, b - width, b, k);
            }
        }
    }
}

fn impeller(m: &mut Mesh) {
    turn(
        m,
        &[
            (0.749, -1.204),
            (0.794, -1.248),
            (0.844, -1.248),
            (0.895, -1.167),
            (0.895, 0.332),
            (0.837, 0.373),
            (0.749, 0.373),
        ],
        [0., TAU],
        96,
        TITANIUM,
    );
    ring(m, [0.776, 0.838, -1.266, -1.24], COPPER);
    ring(m, [1.633, 1.728, -0.819, 0.313], FRAME);
    ring(m, [1.614, 1.704, -0.864, -0.734], NICKEL);
    ring(m, [1.695, 1.746, -0.815, -0.688], COPPER);
    for i in 0usize..23 {
        let a = TAU * i as f32 / 23.;
        vane(m, a);
        stud(m, at(a, 1.661, 0., -0.863), 0.022, -1.);
        // The second row stands back from the primary vanes, with opposite pitch.
        let p = at(a, 0.858, 0., 0.162);
        let q = at(a - 0.447, 1.65, 0., 0.132);
        let angle = (q.y - p.y).atan2(q.x - p.x);
        let s = v((q - p).len() + 0.044, 0.082, 0.218);
        m.block(
            (p + q) * 0.5,
            s,
            Quat::axis(Z, angle) * Quat::axis(X, 0.645),
            if i.is_multiple_of(3) {
                BRONZE
            } else {
                TITANIUM
            },
        );
    }
}

// Spaced induction shoes on a counter-rotating return ring.
fn armature(m: &mut Mesh) {
    ring(m, [1.787, 1.905, -0.652, 0.397], INK);
    ring(m, [2.472, 2.576, -0.464, 0.463], TITANIUM);
    ring(m, [1.798, 1.834, -0.686, -0.631], POLISHED);
    ring(m, [1.909, 2.489, 0.14, 0.31], FRAME);
    ring(m, [2.496, 2.568, -0.518, -0.392], COPPER);
    ring(m, [2.379, 2.532, 0.428, 0.479], BRONZE);
    for i in 0..9 {
        let a = TAU * i as f32 / 9.;
        commutator(m, a, i);
        segment(
            m,
            [1.871, 2.506, -0.477, 0.223],
            [a - 0.223, a + 0.253],
            TITANIUM,
        );
        segment(
            m,
            [1.872, 2.461, -0.584, -0.458],
            [a - 0.179, a + 0.219],
            INK,
        );
        for j in 0..7 {
            let b = a - 0.134 + j as f32 * 0.046;
            let p = at(b, 2.168, 0., -0.602);
            tab(
                m,
                b - 0.342,
                p,
                v(0.472, 0.062, 0.095),
                if j == 0 { GOLD } else { TITANIUM },
            );
            // Tiny brazed stripes in the exposed end of each lamination.
            for k in [-0.152, 0.152] {
                let face = p + at(b - 0.342, k, 0., -0.047);
                tab(m, b - 0.342, face, v(0.043, 0.05, 0.006), FRAME);
                tab(
                    m,
                    b - 0.342,
                    face - Z * 0.004,
                    v(0.012, 0.047, 0.004),
                    if j == 0 { NICKEL } else { COPPER },
                );
            }
        }
        let b = a + 0.364;
        pad(
            m,
            b,
            at(b, 2.174, 0., -0.117),
            v(0.633, 0.281, 0.991),
            BRONZE,
        );
        for j in 0..4 {
            let r = 1.974 + j as f32 * 0.128;
            pad(m, b, at(b, r, 0., -0.431), v(0.093, 0.386, 0.459), COPPER);
        }
        segment(
            m,
            [1.842, 1.974, -0.774, -0.54],
            [a - 0.188, a + 0.228],
            if i.is_multiple_of(3) { CLAY } else { TITANIUM },
        );
        for side in [-1., 1.] {
            stud(
                m,
                at(a + 0.02 + 0.147 * side, 1.909, 0., -0.772),
                0.036,
                -1.,
            );
            tab(
                m,
                a,
                at(a, 1.902, side * 0.049, -0.775),
                v(0.043, 0.066, 0.025),
                if i.is_multiple_of(3) { BLUE } else { RUBBER },
            );
        }
        pad(
            m,
            b,
            at(b, 2.226, 0., 0.275),
            v(0.716, 0.337, 0.322),
            TITANIUM,
        );
        segment(m, [1.865, 2.329, 0.29, 0.36], [a - 0.193, a + 0.192], INK);
        for j in 0..6 {
            let b = a - 0.137 + j as f32 * 0.054;
            tab(m, b, at(b, 2.134, 0., 0.401), v(0.343, 0.031, 0.13), NICKEL);
        }
    }
}

// The stator windings wrap over a rounded ceramic former, with exposed
// insulated busbars outside the coil pack. Keep these bundles recessed
// below the faces of the replaceable shield panels.
fn winding(m: &mut Mesh, lo: f32, hi: f32) {
    // A recessed sight glass tracks coolant along each winding. The
    // fixed manifold carries the lights, clear of the counter-rotor.
    let lip = [lo + 0.014, hi - 0.014];
    segment(m, [2.641, 2.772, -0.906, -0.776], lip, INK);
    segment(
        m,
        [2.657, 2.709, -0.919, -0.891],
        [lo + 0.039, hi - 0.039],
        ENAMEL,
    );
    segment(
        m,
        [2.668, 2.698, -0.926, -0.908],
        [lo + 0.058, hi - 0.102],
        COOLANT,
    );
    segment(
        m,
        [2.668, 2.698, -0.926, -0.908],
        [hi - 0.087, hi - 0.058],
        COOLANT,
    );
    segment(
        m,
        [2.732, 2.752, -0.913, -0.887],
        [lo + 0.038, hi - 0.038],
        COPPER,
    );
    for a in [lo + 0.029, hi - 0.029] {
        stud(m, at(a, 2.706, 0., -0.904), 0.026, -1.);
    }
    let span = [lo, hi];
    segment(m, [2.764, 3.396, -0.65, 0.631], span, INK);
    segment(m, [2.913, 3.34, -0.697, 0.66], span, BRONZE);
    let count = ((hi - lo - 0.041) * 2.82 / 0.145).floor() as usize;
    for i in 0..count {
        let a = mix(lo + 0.022, hi - 0.022, (i as f32 + 0.5) / count as f32);
        let mut path = [ZERO; 25];
        for (k, (r, z)) in [(3.29, -0.52), (3.29, 0.493), (2.969, 0.493), (2.969, -0.52)]
            .into_iter()
            .enumerate()
        {
            for j in 0..6 {
                let b = (k as f32 - 1. + j as f32 / 5.) * PI * 0.5;
                let (s, c) = b.sin_cos();
                path[k * 6 + j] = at(a, r + 0.203 * c, 0., z + 0.203 * s);
            }
        }
        path[24] = path[0];
        let axis = radial(a);
        for r in [2.993, 3.257] {
            let p = at(a, r, 0., -0.723);
            m.tube(
                p - axis * 0.017,
                p + axis * 0.017,
                0.07,
                0.07,
                10,
                true,
                if r < 3. { BRONZE } else { GOLD },
            );
        }
        pipe(
            m,
            &path,
            0.062,
            if i == 0 || i + 1 == count {
                GOLD
            } else {
                COPPER
            },
        );
    }
    for a in [lo + 0.009, hi - 0.009] {
        pad(
            m,
            a,
            at(a, 3.121, 0., -0.021),
            v(0.843, 0.096, 1.612),
            TITANIUM,
        );
        for r in [2.876, 3.364] {
            stud(m, at(a, r, 0., -0.826), 0.032, -1.);
        }
    }
    for (r, z, f) in [(3.48, -0.861, NICKEL), (3.368, -0.87, BRONZE)] {
        let mut path = [ZERO; 19];
        for (i, p) in path.iter_mut().enumerate() {
            let u = i as f32 / 18.;
            let h = (u * (1. - u) * 16.).min(1.);
            *p = at(mix(lo, hi, u), r, 0., z + 0.105 * (1. - h));
        }
        pipe(m, &path, 0.034, f);
        for a in [lo + 0.016, hi - 0.016] {
            pad(m, a, at(a, r, 0., z + 0.047), v(0.099, 0.111, 0.158), FRAME);
        }
    }
}

fn shield(m: &mut Mesh, lo: f32, hi: f32, id: usize) {
    let a = (lo + hi) * 0.5;
    if id == 2 {
        exchanger(m, lo, hi);
        return;
    }
    shell_details(m, lo, hi, id);
    let cover = [TILE, WHITE, CLAY, TILE][id];
    segment(m, [2.74, 3.482, -0.882, 0.781], [lo, hi], FRAME);
    segment(
        m,
        [2.879, 3.511, -0.961, -0.745],
        [lo + 0.006, hi - 0.006],
        RUBBER,
    );
    // Outer return lip, broad heat shield and inner edge.
    segment(
        m,
        [2.852, 3.49, -1.052, -0.871],
        [lo + 0.014, hi - 0.014],
        cover,
    );
    segment(
        m,
        [3.422, 3.565, -0.98, 0.51],
        [lo + 0.019, hi - 0.019],
        cover,
    );
    segment(
        m,
        [3.462, 3.578, 0.183, 0.346],
        [lo + 0.014, hi - 0.014],
        INK,
    );
    segment(
        m,
        [2.682, 2.822, -0.927, -0.67],
        [lo + 0.036, hi - 0.036],
        TITANIUM,
    );
    segment(m, [2.704, 2.744, -0.946, -0.911], [lo + 0.071, a], GOLD);
    let stripe = if id == 0 || id == 3 { RED } else { INK };
    segment(
        m,
        [3.34, 3.407, -1.056, -1.03],
        [lo + 0.062, hi - 0.062],
        stripe,
    );
    for angle in [lo + 0.043, hi - 0.043] {
        for r in [2.96, 3.37] {
            stud(m, at(angle, r, 0., -1.051), 0.037, -1.);
        }
        segment(
            m,
            [2.828, 3.413, 0.754, 0.856],
            [angle - 0.022, angle + 0.022],
            NICKEL,
        );
    }
    // One bank of louvers, with a ceramic lip protecting the exposed edge.
    let stop = hi - 0.113;
    let start = (stop - 0.123).max(lo + 0.123);
    for j in 0..6 {
        let b = mix(start, stop, j as f32 / 5.);
        let p = at(b, 3.116, 0., -1.058);
        tab(m, b - 0.217, p, v(0.285, 0.041, 0.021), RUBBER);
        tab(
            m,
            b - 0.217,
            p + at(b, 0., 0.018, -0.014),
            v(0.285, 0.013, 0.022),
            CLAY,
        );
    }
    let b = lo + 0.104;
    if id == 0 || id == 3 {
        // Flush inspection ports with safety wire spanning both locks.
        let d = b + 0.036;
        let p = at(d, 3.101, 0., -1.061);
        pad(m, d, p, v(0.351, 0.403, 0.047), FRAME);
        pad(m, d, p - Z * 0.024, v(0.259, 0.344, 0.022), TITANIUM);
        let lock = |t| p + at(d, 0., t, -0.032);
        for t in [-0.082, 0.082] {
            let cap = lock(t);
            m.tube(cap, cap - Z * 0.016, 0.071, 0.067, 12, true, RUBBER);
            m.tube(
                cap - Z * 0.016,
                cap - Z * 0.044,
                0.059,
                0.054,
                6,
                true,
                POLISHED,
            );
            tab(m, d + 0.37, cap - Z * 0.045, v(0.067, 0.012, 0.006), INK);
        }
        let start = lock(-0.082) + at(d, -0.036, 0., -0.038);
        let end = lock(0.082) + at(d, 0.036, 0., -0.038);
        line(
            m,
            [start, start - Z * 0.049, end - Z * 0.049, end],
            0.007,
            COPPER,
        );
        for j in 0..6 {
            ink(
                m,
                d,
                p + at(d, -0.151, -0.118 + 0.049 * j as f32, -0.029),
                0.018,
                0.021,
                if j == 0 { PILOT } else { NICKEL },
            );
        }
        serial(m, b + 0.136, at(b + 0.136, 3.096, 0., -1.057));
    } else {
        pad(
            m,
            b,
            at(b, 3.128, 0., -1.075),
            v(0.286, 0.178, 0.092),
            FRAME,
        );
        for r in [3.058, 3.124, 3.19] {
            tab(
                m,
                b,
                at(b, r, 0., -1.121),
                v(0.034, 0.117, 0.016),
                if id == 1 { PILOT } else { BLUE },
            );
        }
    }
    // A backside blanket, air gap and ribs break up the cross section.
    segment(
        m,
        [2.854, 3.368, 0.729, 0.842],
        [lo + 0.069, hi - 0.069],
        if id == 1 { RED } else { TITANIUM },
    );
    for j in 0..10 {
        let b = mix(lo + 0.091, hi - 0.091, j as f32 / 9.);
        tab(m, b, at(b, 3.127, 0., 0.868), v(0.387, 0.055, 0.116), FRAME);
    }
}

fn manifold(m: &mut Mesh) {
    turn(
        m,
        &[
            (2.647, -0.724),
            (2.694, -0.817),
            (2.816, -0.817),
            (2.928, -0.675),
            (2.928, 0.697),
            (2.795, 0.819),
            (2.643, 0.819),
        ],
        [0., TAU],
        148,
        FRAME,
    );
    ring(m, [2.631, 2.676, -0.752, -0.226], NICKEL);
    ring(m, [2.655, 2.771, -0.847, -0.702], INK);
    ring(m, [2.726, 2.774, -0.871, -0.84], POLISHED);
    ring(m, [2.645, 2.727, 0.756, 0.909], TITANIUM);
    for (lo, hi) in [
        (17., 39.),
        (81., 110.),
        (145., 163.),
        (197., 220.),
        (252., 279.),
        (322., 343.),
    ] {
        winding(m, lo * DEG, hi * DEG);
    }
    for (id, (lo, hi)) in [(39., 81.), (110., 145.), (220., 252.), (279., 322.)]
        .into_iter()
        .enumerate()
    {
        shield(m, lo * DEG, hi * DEG, id);
    }
    for i in 0..23 {
        let a = TAU * (i as f32 + 0.13) / 23.;
        segment(
            m,
            [2.663, 2.711, -0.865, -0.835],
            [a - 0.084, a + 0.084],
            if i % 4 == 0 { COPPER } else { TITANIUM },
        );
    }
}

// Forked load paths support the optical spindle from the dark side. A clear
// axial gap remains above the swept volume of the two rotor assemblies.
fn bridge(m: &mut Mesh) {
    for i in 0..3 {
        let a = (34. + 120. * i as f32) * DEG;
        return_lines(m, a);
        let heel = at(a, 0.782, 0., 1.014);
        pad(m, a, heel, v(0.595, 0.692, 0.483), FRAME);
        for side in [-1., 1.] {
            let b = a + side * 0.338;
            let p = heel + at(a, 0., side * 0.196, 0.056);
            let q = at(b, 2.746, 0., 0.948);
            m.tube(p, q, 0.173, 0.122, 8, true, TITANIUM);
            let dir = (q - p).norm();
            for u in [0.163, 0.826] {
                let c = p.lerp(q, u);
                let r = mix(0.215, 0.153, u);
                m.tube(c - dir * 0.048, c + dir * 0.048, r, r, 12, true, FRAME);
            }
            pad(m, b, q, v(0.448, 0.431, 0.394), INK);
            pad(m, b, q + Z * 0.205, v(0.347, 0.31, 0.101), CLAY);
            stud(m, q + Z * 0.254, 0.086, 1.);
            let high = at(b, 2.625, 0., 1.122);
            line(
                m,
                [
                    p + Z * 0.044,
                    p + at(a, 0.353, side * 0.314, 0.46),
                    high + at(b, -0.372, 0., 0.241),
                    high,
                ],
                0.057,
                GOLD,
            );
            m.rod(p.lerp(q, 0.293), at(a, 1.735, 0., 1.039), 0.047, 8, NICKEL);
        }
        let hub = at(a, 1.814, 0., 0.971);
        pad(m, a, hub, v(0.556, 0.323, 0.292), INK);
        m.rod(hub, heel, 0.132, 12, BRONZE);
        line(
            m,
            [hub, hub + Z * 0.483, at(a + 0.03, 0.827, 0., 1.438), heel],
            0.054,
            NICKEL,
        );
        pad(m, a, heel + Z * 0.241, v(0.387, 0.54, 0.098), RED);
        stud(m, heel + Z * 0.29, 0.086, 1.);
    }
}

// Enamel maker's mark. Each stroke is a trapezoid on the same flat
// face so adjacent colours meet without stacked, depth-fighting decals.
fn maker(m: &mut Mesh, a: f32, p: V3) {
    let point = |x: f32, y: f32| p + at(a, (21. - x) * 0.0042, (19.5 - y) * 0.0042, 0.);
    for (top, bottom, f) in [
        ([12., 42., 1.], [4.3, 34., 10.], WHITE),
        ([4.3, 15., 10.], [0.9, 11., 14.], WHITE),
        ([0.9, 30., 14.], [0., 22., 23.], WHITE),
        ([32., 42., 16.], [24., 41.1, 25.], SAFFRON),
        ([31., 41.1, 25.], [27., 37.7, 29.], SAFFRON),
        ([8., 37.7, 29.], [0., 30., 38.], SAFFRON),
    ] {
        let [l, r, y] = top;
        let [u, v, z] = bottom;
        m.panel([point(l, y), point(u, z), point(v, z), point(r, y)], f);
    }
}

// Two removable yoke covers. The calibration tags are indexed from
// the spindle end of each plug and face the star (-Z).
fn markings(m: &mut Mesh, a: f32) {
    let center = at(a, 3.156, 0.115, -1.167);
    pad(m, a, center + Z * 0.026, v(0.311, 0.522, 0.037), FRAME);
    pad(m, a, center + Z * 0.012, v(0.274, 0.473, 0.019), TILE);
    let print = |m: &mut Mesh, x: f32, y: f32, w: f32, h: f32, f: Finish| {
        ink(m, a, center + at(a, -x, y, 0.), w, h, f);
    };
    if a == 0. {
        for y in [-0.008, 0.139] {
            print(m, -0.058, y, 0.082, 0.019, INK);
        }
        for x in [-0.089, -0.027] {
            print(m, x, 0.0655, 0.02, 0.128, INK);
        }
        print(m, 0.059, 0.139, 0.088, 0.019, INK);
        let point = |x: f32, y: f32| center + at(a, -x, y, 0.);
        m.panel(
            [
                point(0.016, -0.0175),
                point(0.038, -0.0175),
                point(0.103, 0.1295),
                point(0.081, 0.1295),
            ],
            INK,
        );
    } else {
        for j in 0..5 {
            let h = if j == 2 { 0.142 } else { 0.083 };
            print(m, 0.037 * (j as f32 - 2.), 0.064, 0.017, h, INK);
        }
    }
    for (i, w) in [0.194, 0.131, 0.134, 0.173, 0.074].into_iter().enumerate() {
        print(m, w * 0.5 - 0.098, -0.056 - i as f32 * 0.022, w, 0.009, INK);
    }
    print(m, 0., -0.173, 0.193, 0.021, RED);
    for y in [-0.199, 0.191] {
        for r in [-0.096, 0.096] {
            let p = center + at(a, r, y, 0.);
            m.rod(p + Z * 0.007, p - Z * 0.005, 0.012, 6, NICKEL);
        }
    }
    // A pressure plate and paired instrument connectors. Two bowed
    // braided cables return from the sockets to strain reliefs below.
    let p = at(a, 3.478, 0.084, -1.154);
    pad(m, a, p, v(0.289, 0.563, 0.056), TITANIUM);
    pad(m, a, p - Z * 0.018, v(0.254, 0.525, 0.048), INK);
    maker(m, a, p + at(a, 0., 0.147, -0.047));
    ink(m, a, p + at(a, 0., 0.044, -0.047), 0.198, 0.011, COPPER);
    for (j, f) in [BRONZE, NICKEL].into_iter().enumerate() {
        let x = (j as f32 - 0.5) * 0.116;
        let socket = p + at(a, x, -0.025, -0.043);
        let plug = p + at(a, x, -0.186, -0.043);
        for c in [plug, socket] {
            m.tube(c + Z * 0.007, c - Z * 0.023, 0.055, 0.046, 8, true, f);
            m.rod(c - Z * 0.021, c - Z * 0.053, 0.031, 12, RUBBER);
            m.rod(c - Z * 0.04, c - Z * 0.057, 0.035, 12, POLISHED);
        }
        let depth = 0.185 + 0.092 * j as f32;
        line(
            m,
            [
                socket - Z * 0.05,
                socket - Z * depth,
                plug - Z * depth,
                plug - Z * 0.05,
            ],
            0.017,
            if j == 0 { COPPER } else { RUBBER },
        );
    }
    // Service hatch chevrons, clipped inside the flat part of the jaw.
    let sill = at(a, 3.32, -0.256, -1.138);
    ink(m, a, sill, 0.683, 0.088, INK);
    for j in 0..6 {
        let pos = |r: f32, t| sill + at(a, 0.105 * (j as f32 - 2.5) + r, t, -0.005);
        m.panel(
            [
                pos(0.046, -0.036),
                pos(-0.005, -0.036),
                pos(-0.046, 0.036),
                pos(0.005, 0.036),
            ],
            SAFFRON,
        );
    }
    for r in [2.926, 3.718] {
        ink(m, a, at(a, r, 0., -1.137), 0.056, 0.692, ENAMEL);
        ink(m, a, at(a, r, 0.278, -1.142), 0.031, 0.092, SAFFRON);
    }
}

fn yokes(m: &mut Mesh) {
    for a in [0., PI] {
        jaw_details(m, a);
        let at_yoke = |r, y, z| at(a, r, y, z);
        pad(m, a, at_yoke(3.372, 0., 0.), v(1.126, 1.411, 1.313), FRAME);
        pad(
            m,
            a,
            at_yoke(3.261, 0., -0.029),
            v(0.972, 1.833, 1.627),
            TITANIUM,
        );
        pad(
            m,
            a,
            at_yoke(3.343, 0., -0.849),
            v(1.099, 1.362, 0.341),
            INK,
        );
        pad(
            m,
            a,
            at_yoke(3.319, 0., -1.026),
            v(0.937, 1.199, 0.209),
            CLAY,
        );
        markings(m, a);
        for side in [-1., 1.] {
            for r in [2.989, 3.649] {
                stud(m, at_yoke(r, side * 0.455, -1.13), 0.046, -1.);
            }
            pad(
                m,
                a,
                at_yoke(3.375, side * 0.736, -0.565),
                v(0.961, 0.227, 0.717),
                INK,
            );
            pad(
                m,
                a,
                at_yoke(3.064, side * 0.754, -0.894),
                v(0.461, 0.243, 0.266),
                RED,
            );
            let d = radial(a);
            let p = at_yoke(3.424, side * 0.82, 0.209);
            m.tube(p - d * 0.508, p + d * 0.442, 0.134, 0.134, 12, true, NICKEL);
            for t in [-0.312, 0.332] {
                m.rod(p + d * (t - 0.028), p + d * (t + 0.028), 0.165, 12, INK);
            }
            let start = at_yoke(3.221, side * 0.765, -0.986);
            let end = at_yoke(3.733, side * 0.719, -0.871);
            line(
                m,
                [
                    start,
                    start + at_yoke(0.132, 0., -0.333),
                    end + at_yoke(-0.027, 0., -0.263),
                    end,
                ],
                0.044,
                GOLD,
            );
            m.rod(start + Z * 0.069, start - Z * 0.099, 0.069, 8, FRAME);
            m.rod(end + Z * 0.074, end - Z * 0.103, 0.062, 8, FRAME);
            pad(
                m,
                a,
                at_yoke(3.286, side * 0.527, 0.825),
                v(0.735, 0.361, 0.349),
                TITANIUM,
            );
            stud(m, at_yoke(3.493, side * 0.527, 0.996), 0.089, 1.);
        }
        pad(
            m,
            a,
            at_yoke(3.314, -0.401, -1.139),
            v(0.465, 0.122, 0.053),
            RUBBER,
        );
        for i in 0..3 {
            tab(
                m,
                a,
                at_yoke(3.176 + i as f32 * 0.138, -0.401, -1.168),
                v(0.058, 0.016, 0.023),
                if i == 0 { COOLANT } else { NICKEL },
            );
        }
        pad(m, a, at_yoke(3.325, 0., 0.847), v(0.98, 0.623, 0.361), CLAY);
        for j in 0..9 {
            tab(
                m,
                a,
                at_yoke(2.984 + j as f32 * 0.085, 0., 1.029),
                v(0.045, 0.384, 0.052),
                INK,
            );
        }
        for z in [-0.748, 0.741] {
            pad(
                m,
                a,
                at_yoke(3.791, 0., z),
                v(0.307, 1.249, 0.207),
                TITANIUM,
            );
        }
    }
}

// Radial expansion loops carry coolant over the insulated pockets. Round
// elbows terminate in two-piece crimp fittings instead of sharp mitres.
fn header(m: &mut Mesh, span: [f32; 2], dims: [f32; 3], w: f32, f: Finish) {
    let [angle, end] = span;
    let [r, base, z] = dims;
    let side = (z - base).signum();
    let bend = w * 2.52;
    let shift = bend / r;
    let mut path = [ZERO; 33];
    for i in 0..=6 {
        let (s, c) = (PI * i as f32 / 12.).sin_cos();
        let delta = shift * (1. - c);
        let y = z - side * (1. - s) * bend;
        path[i + 1] = at(angle + delta, r, 0., y);
        path[31 - i] = at(end - delta, r, 0., y);
    }
    for i in 1..18 {
        let a = mix(angle + shift, end - shift, i as f32 / 18.);
        path[7 + i] = at(a, r, 0., z);
    }
    path[0] = at(angle, r, 0., base);
    path[32] = at(end, r, 0., base);
    pipe(m, &path, w, f);
    for a in span {
        let p = at(a, r, 0., base);
        let dz = Z * (side * w);
        m.tube(
            p - dz * 0.31,
            p + dz * 0.97,
            1.66 * w,
            1.48 * w,
            8,
            true,
            FRAME,
        );
        m.rod(p + dz * 0.84, p + dz * 1.35, 1.32 * w, 12, NICKEL);
    }
}

// One shield is left open to expose the graphite radiator and its returns.
// The wide jacket to the left is the feed. Narrow pairs are the scavengers.
fn exchanger(m: &mut Mesh, lo: f32, hi: f32) {
    let span = [lo, hi];
    segment(m, [2.816, 3.376, -0.678, 0.649], span, FRAME);
    segment(
        m,
        [3.207, 3.477, -0.74, 0.604],
        [lo + 0.062, hi - 0.062],
        RUBBER,
    );
    for j in 0..19 {
        let a = mix(lo + 0.087, hi - 0.087, j as f32 / 18.);
        tab(
            m,
            a,
            at(a, 3.249, 0., -0.033),
            v(0.563, 0.034, 1.562),
            TITANIUM,
        );
    }
    for (a, f) in [(lo + 0.034, CLAY), (hi - 0.034, FRAME)] {
        pad(m, a, at(a, 3.162, 0., -0.076), v(0.779, 0.231, 1.81), f);
        stud(m, at(a, 3.447, 0., -0.98), 0.041, -1.);
    }
    let mid = (lo + hi) * 0.5;
    for (r, w, f) in [
        (2.971, 0.055, COPPER),
        (3.183, 0.034, NICKEL),
        (3.321, 0.034, GOLD),
    ] {
        header(m, [lo + 0.032, hi - 0.032], [r, -0.957, -1.266], w, f);
        for b in [mid - 0.115, mid + 0.115] {
            let d = Z.cross(radial(b)) * w;
            let p = at(b, r, 0., -1.266);
            m.rod(p - d, p + d, w * 1.36, 10, RUBBER);
            m.rod(p - d * 0.61, p + d * 0.61, w * 1.41, 12, NICKEL);
        }
    }
    pad(
        m,
        mid,
        at(mid, 3.13, 0., -1.014),
        v(0.615, 0.188, 0.579),
        INK,
    );
    pad(
        m,
        mid,
        at(mid, 3.13, 0., -1.307),
        v(0.568, 0.155, 0.085),
        RED,
    );
    for r in [2.912, 3.361] {
        stud(m, at(mid, r, 0., -1.347), 0.034, -1.);
    }
    let lip = [lo + 0.047, hi - 0.047];
    segment(m, [2.695, 2.788, -0.959, -0.718], lip, BRONZE);
    segment(m, [3.392, 3.506, 0.677, 0.811], lip, TITANIUM);
    header(
        m,
        [lo + 0.036, hi - 0.036],
        [3.109, 0.737, 1.082],
        0.058,
        NICKEL,
    );
}

// Short etched bars and inspection ticks break the plates up at close range.
// Facing -Z, the printed surface runs from the outer to the inner edge.
fn ink(m: &mut Mesh, a: f32, p: V3, w: f32, h: f32, f: Finish) {
    let x = radial(a) * (w * 0.5);
    let y = Z.cross(radial(a)) * (h * 0.5);
    m.panel([p + x - y, p - x - y, p - x + y, p + x + y], f);
}
fn serial(m: &mut Mesh, a: f32, p: V3) {
    for (j, h) in [
        0.062, 0.041, 0.064, 0.064, 0.041, 0.041, 0.064, 0.041, 0.062, 0.041, 0.041, 0.041, 0.064,
    ]
    .into_iter()
    .enumerate()
    {
        ink(
            m,
            a,
            p + at(a, (j as f32 - 6.) * 0.019, 0., 0.),
            if j % 3 == 0 { 0.012 } else { 0.007 },
            h,
            INK,
        );
    }
}

fn shell_details(m: &mut Mesh, lo: f32, hi: f32, id: usize) {
    let mid = (lo + hi) * 0.5;
    let cut = hi - 0.283;
    let stripe = if id == 1 { INK } else { RED };
    // Split lines for the replaceable louver and tiles, with raised saddles.
    for a in [cut, lo + 0.059] {
        ink(m, a, at(a, 3.089, 0., -1.058), 0.386, 0.011, FRAME);
    }
    serial(m, cut + 0.025, at(cut + 0.025, 3.112, 0., -1.058));
    for j in 0..8 {
        let a = mix(lo + 0.086, hi - 0.102, j as f32 / 7.);
        ink(m, a, at(a, 3.293, 0., -1.057), 0.038, 0.011, INK);
    }
    // Grounding latches and a return bus on the outer face.
    for a in [lo + 0.097, hi - 0.097] {
        pad(
            m,
            a,
            at(a, 3.507, 0., -0.569),
            v(0.158, 0.179, 0.606),
            TITANIUM,
        );
        let d = radial(a);
        for z in [-0.791, -0.368] {
            let p = at(a, 3.579, 0., z);
            m.tube(p, p + d * 0.018, 0.046, 0.041, 6, true, RUBBER);
        }
    }
    for z in [-0.146, -0.083] {
        segment(
            m,
            [3.548, 3.584, z, z + 0.029],
            [lo + 0.058, hi - 0.058],
            stripe,
        );
    }
    if id == 1 {
        let x = lo + 0.214;
        pad(m, x, at(x, 3.11, 0., -1.098), v(0.241, 0.354, 0.148), INK);
        for j in 0..4 {
            let p = at(x, 3.106, 0.065 * j as f32 - 0.0975, -1.171);
            tab(m, x, p, v(0.184, 0.024, 0.021), NICKEL);
        }
    } else {
        let c = mid - 0.04;
        pad(
            m,
            c,
            at(c, 3.112, 0., -1.087),
            v(0.391, 0.199, 0.114),
            if id == 0 { CLAY } else { FRAME },
        );
        let p = at(c, 3.112, 0., -1.143);
        m.tube(p + Z * 0.011, p - Z * 0.028, 0.087, 0.079, 12, true, RUBBER);
        m.rod(p - Z * 0.022, p - Z * 0.051, 0.055, 8, POLISHED);
        tab(m, c, p - Z * 0.052, v(0.073, 0.013, 0.012), RUBBER);
        for side in [-1., 1.] {
            stud(m, p + radial(c) * (0.136 * side), 0.024, -1.);
        }
    }
    for (j, r) in [2.963, 3.131, 3.286].into_iter().enumerate() {
        let left = lo + 0.091 + j as f32 * 0.026;
        let right = hi - 0.091;
        header(
            m,
            [left, right],
            [r, 0.879, 1.098],
            0.027,
            if j == 0 { GOLD } else { TITANIUM },
        );
        for a in [left, right] {
            pad(m, a, at(a, r, 0., 0.875), v(0.122, 0.131, 0.113), FRAME);
        }
    }
}

// Short spool fittings on the truss jaws and telemetry runners on the plugs.
fn jaw_details(m: &mut Mesh, a: f32) {
    let p = at(a, 3.319, 0., -1.138);
    serial(m, a, p + at(a, 0.136, 0.48, 0.));
    for j in 0..4 {
        ink(
            m,
            a,
            p + at(a, -0.096 - j as f32 * 0.056, 0.483, 0.),
            0.033,
            0.062,
            RED,
        );
    }
    for side in [-1., 1.] {
        let d = radial(a);
        let b = at(a, 3.723, 0.819 * side, 0.209);
        for (u, r, f) in [
            (-0.141, 0.171, FRAME),
            (-0.093, 0.177, GOLD),
            (-0.045, 0.171, FRAME),
            (0.107, 0.143, NICKEL),
        ] {
            m.rod(b + d * u, b + d * (u + 0.039), r, 16, f);
        }
        let p = at(a, 3.174, side * 0.754, -1.035);
        ink(m, a, p + at(a, -0.208, 0., 0.), 0.166, 0.134, INK);
        for j in 0..3 {
            ink(
                m,
                a + 0.31 * side,
                p + at(a, -0.155 - j as f32 * 0.052, 0., -0.005),
                0.025,
                0.119,
                SAFFRON,
            );
        }
        let key = at(a, 3.823, side * 0.357, -0.987);
        pad(m, a, key, v(0.113, 0.331, 0.146), FRAME);
        for j in 0..3 {
            pad(
                m,
                a,
                key + at(a, 0., 0.081 * j as f32 - 0.081, -0.083),
                v(0.086, 0.042, 0.052),
                NICKEL,
            );
        }
        let b = at(a, 2.994, side * 0.517, 0.998);
        m.tube(b - Z * 0.112, b + Z * 0.089, 0.108, 0.108, 12, true, FRAME);
        m.tube(b + Z * 0.068, b + Z * 0.098, 0.084, 0.068, 12, true, COPPER);
        let end = at(a, 2.99, side * 1.287, 0.723);
        line(
            m,
            [b + Z * 0.085, b + Z * 0.493, end + Z * 0.486, end],
            0.037,
            BRONZE,
        );
        m.rod(end - Z * 0.084, end + Z * 0.115, 0.074, 8, FRAME);
        m.rod(end + Z * 0.086, end + Z * 0.154, 0.055, 10, NICKEL);
    }
    // A row of bearing access plugs in the side of the equatorial mount.
    for j in 0..6 {
        let p = at(a, 3.921, -0.476 + 0.19 * j as f32, -0.758);
        let d = radial(a);
        m.tube(p, p + d * 0.032, 0.053, 0.046, 8, true, INK);
        m.tube(
            p + d * 0.029,
            p + d * 0.041,
            0.034,
            0.034,
            6,
            true,
            POLISHED,
        );
    }
}

fn return_lines(m: &mut Mesh, a: f32) {
    let r = at(a, 2.126, 0., 1.014);
    for side in [-1., 1.] {
        let end = at(a + 0.277 * side, 2.816, 0., 0.871);
        let start = at(a, 1.725, 0.082 * side, 0.947);
        for (offset, f) in [(0., TITANIUM), (0.112, COPPER)] {
            let d = at(a, 0., offset * side, 0.);
            let p = start + d;
            let q = end + d;
            let s = r + at(a, 0., 0.667 * side, 0.319) + d;
            line(
                m,
                [p, p + at(a, -0.029, 0.535 * side, 0.385), s, q],
                0.033,
                f,
            );
            m.rod(q - Z * 0.069, q + Z * 0.098, 0.057, 8, FRAME);
        }
    }
    let p = at(a, 1.914, 0., 1.119);
    pad(m, a, p, v(0.422, 0.395, 0.219), FRAME);
    let loop_end = at(a, 2.826, 0., 0.837);
    for (offset, f) in [(-0.065, NICKEL), (0.065, GOLD)] {
        let d = at(a, 0., offset, 0.);
        let q = loop_end + d;
        line(
            m,
            [p + d, p + d + at(a, 0.284, 0., 0.266), q + Z * 0.471, q],
            0.035,
            f,
        );
        m.tube(q - Z * 0.052, q + Z * 0.122, 0.057, 0.057, 10, true, INK);
    }
    tab(m, a, p + Z * 0.111, v(0.239, 0.159, 0.055), TITANIUM);
    tab(m, a, p + Z * 0.143, v(0.172, 0.04, 0.018), BLUE);
}

// Insulated straps over the induction shoes. A narrow, discontinuous copper
// return at the outside gives a second cue to their opposite rotation.
fn commutator(m: &mut Mesh, a: f32, i: usize) {
    let b = a + 0.364;
    for side in [-1., 1.] {
        let p = at(b, 2.166, 0.16 * side, -0.653);
        pad(m, b, p, v(0.574, 0.069, 0.082), INK);
        for r in [-0.198, 0.198] {
            stud(m, p + radial(b) * r - Z * 0.039, 0.026, -1.);
        }
    }
    for j in 0..4 {
        let r = 1.974 + j as f32 * 0.128;
        tab(
            m,
            b,
            at(b, r, 0., -0.661),
            v(0.027, 0.272, 0.021),
            if j == 0 { BRONZE } else { GOLD },
        );
    }
    let span = [a - 0.238, a + 0.273];
    segment(m, [2.391, 2.533, -0.674, -0.466], span, FRAME);
    segment(
        m,
        [2.461, 2.491, -0.683, -0.662],
        [a - 0.203, a + 0.237],
        COPPER,
    );
    let c = a + 0.105;
    for j in 0..3 {
        let d = c + j as f32 * 0.029;
        let p = at(d, 2.466, 0., -0.686);
        tab(
            m,
            d,
            p,
            v(0.133, 0.047, 0.051),
            if i.is_multiple_of(3) { CLAY } else { TITANIUM },
        );
    }
    for d in [a - 0.214, a + 0.24] {
        let p = at(d, 2.462, 0., -0.672);
        stud(m, p, 0.043, -1.);
    }
    for j in 0..5 {
        let d = a - 0.169 + j as f32 * 0.022;
        let p = at(d, 2.436, 0., -0.679);
        tab(
            m,
            d,
            p,
            v(0.039, 0.019, 0.02),
            if j == 0 && i.is_multiple_of(3) {
                BLUE
            } else {
                RUBBER
            },
        );
    }
    segment(m, [2.032, 2.363, 0.416, 0.468], [b - 0.069, b + 0.069], INK);
    for d in [b - 0.034, b + 0.034] {
        stud(m, at(d, 2.196, 0., 0.467), 0.047, 1.);
    }
}

fn optical_clamps(m: &mut Mesh, a: f32) {
    // Fixed reticle, thin annular seals and lock screws.
    segment(
        m,
        [0.52, 0.561, -1.454, -1.426],
        [a + 0.19, a + 0.85],
        BRONZE,
    );
    for side in [-1., 1.] {
        let b = a + side * 0.109;
        let p = at(b, 0.598, 0., -1.462);
        tab(m, b, p, v(0.104, 0.014, 0.013), NICKEL);
        m.tube(p + Z * 0.008, p - Z * 0.013, 0.018, 0.017, 6, true, RUBBER);
    }
    for j in 0..6 {
        let b = a + 0.222 + j as f32 * 0.115;
        let p = at(b, 0.468, 0., -1.456);
        ink(m, b, p, if j == 0 { 0.036 } else { 0.019 }, 0.009, NICKEL);
    }
    let p = at(a, 0.608, 0., -1.488);
    m.tube(p + Z * 0.009, p - Z * 0.005, 0.014, 0.014, 6, true, INK);
}

// A whole triangle must stay in its bearing slot, including at the worst
// angular alignment of the two rotors. Projecting each vertex onto a common
// radial axis gives a lower bound that applies to the chords as well.
#[cfg(test)]
#[test]
fn receiver_swept_clearance_and_winding() {
    let (fixed, fan, wheel) = receiver();
    for (part, mesh) in [fixed, fan, wheel].iter().enumerate() {
        assert!(!mesh.indices.is_empty() && mesh.indices.len().is_multiple_of(3));
        for q in &mesh.verts {
            assert!(q.p.finite() && q.p.z.abs() < 1.55 && (q.n.len() - 1.).abs() < 1e-4);
        }
        for indices in mesh.indices.as_chunks::<3>().0 {
            let face = indices.map(|i| mesh.verts[i as usize]);
            let [a, b, c] = face;
            let n = (b.p - a.p).cross(c.p - a.p).norm();
            assert!(face.iter().all(|v| v.style == a.style && v.n.dot(n) > 0.5));
            let flat = face.map(|v| v.p - Z * v.p.z);
            let outside = |radius| {
                let center = flat[0] + flat[1] + flat[2];
                flat.into_iter().chain([center]).any(|d| {
                    let axis = d.norm();
                    flat.iter().all(|p| axis.dot(*p) > radius)
                })
            };
            let outer = flat.map(V3::len).into_iter().fold(0., f32::max);
            assert!(outer <= 4.);
            let clear = match part {
                0 => outer < 0.73 || outside(2.613) || face.iter().all(|v| v.p.z > 0.505),
                1 => outside(0.74) && outer < 1.75 && face.iter().all(|v| v.p.z < 0.5),
                _ => outside(1.78) && outer < 2.6 && face.iter().all(|v| v.p.z < 0.5),
            };
            assert!(clear, "part {part} clips its bearing slot at {indices:?}");
        }
    }
}
