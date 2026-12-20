//! Split-rim wheels. The tread, rotor and centre lock share the axle pose.
//! The brake yokes fasten to the car so they stay still when the rotors spin.
use super::*;

const TREAD: Finish = Finish(v(0.115, 0.118, 0.121), 5.);
const SHOULDER: Finish = Finish(v(0.092, 0.096, 0.101), 5.);
const FORGED: Finish = Finish(v(0.114, 0.129, 0.146), 2.);
const IRON: Finish = Finish(v(0.241, 0.246, 0.253), 2.);
const BRASS: Finish = Finish(v(0.724, 0.515, 0.279), 2.);
const BRONZE: Finish = Finish(v(0.427, 0.321, 0.198), 2.);
const POLISH: Finish = Finish(v(0.868, 0.829, 0.732), 6.);
const NICKEL: Finish = Finish(v(0.568, 0.558, 0.496), 6.);
const HONEY: Finish = Finish(v(0.771, 0.615, 0.397), 6.);

// Circumferential angles increase around the outward axle on either side.
fn ray(s: f32, a: f32) -> V3 {
    let (sin, cos) = a.sin_cos();
    v(0., cos, s * sin)
}

// Turn an ordered axial/radial profile. Share the vertices at the angular
// seam and bisect the slope of adjacent cuts for smooth machined highlights.
fn turn(m: &mut Mesh, s: f32, count: u32, profile: &[(f32, f32, Finish)]) {
    let axis = X * s;
    for (j, &(x, r, finish)) in profile.iter().enumerate() {
        let slope = |i: usize| {
            let (u, t, _) = profile[i];
            v(u - x, t - r, 0.).norm()
        };
        let d = (slope((j + 1).min(profile.len() - 1)) - slope(j.saturating_sub(1))).norm();
        let first = m.verts.len() as u32;
        for i in 0..count {
            let u = i as f32 / count as f32;
            let radial = ray(s, u * TAU);
            m.vertex(
                axis * x + radial * r,
                radial * d.x - axis * d.y,
                [u, r],
                finish,
            );
            if j > 0 {
                let a = first + i;
                let b = first + (i + 1) % count;
                m.quad(a - count, b - count, b, a);
            }
        }
    }
}

// A continuous carcass under the four rows of tread. The shoulder turns
// down into two moulded ridges and the dark bead behind the rolled lip.
fn casing(m: &mut Mesh, s: f32) {
    turn(
        m,
        s,
        96,
        &[
            (0., TYRE, TREAD),
            (0.005, TYRE, TREAD),
            (0.007, 0.342, RUBBER),
            (0.008, 0.335, INK),
            (0.082, 0.334, INK),
            (0.115, 0.332, INK),
            (0.131, 0.329, INK),
            (0.143, 0.324, RUBBER),
            (0.154, 318. / 1000., SHOULDER),
            (0.159, 0.310, RUBBER),
            (0.161, 0.301, SHOULDER),
            (0.160, 0.299, INK),
            (0.1615, 0.297, SHOULDER),
            (0.160, 0.285, RUBBER),
            (0.157, 0.280, INK),
            (0.158, 0.276, RUBBER),
            (0.152, 0.268, INK),
        ],
    );

    // Alternating channels carry water out to the shoulders. Each block
    // has a bent, six-sided footprint, a dark root and a chamfered crown.
    let pitch = TAU / 48.;
    for i in 0..48 {
        for (lo, hi, stagger) in [(0.013, 0.066, 0.), (0.073, 0.143, 0.44)] {
            let phase = pitch * (i as f32 + stagger);
            let contour = |inset: f32, depth: f32| {
                let vertex = |u: f32, end: f32| {
                    let x = mix(lo + inset, hi - inset, u);
                    let sweep = 0.48 * u + 0.072 * (4. * u * (1. - u));
                    let a = phase + pitch * (s * sweep + end * (0.43 - inset / 0.045));
                    let r = TYRE - 0.2 * x * x - 8. * (x - 0.114).max(0.).powi(2);
                    X * (s * x) + ray(s, a) * (r - depth)
                };
                [
                    vertex(0., -1.),
                    vertex(0., 1.),
                    vertex(0.5, 1.),
                    vertex(1., 1.),
                    vertex(1., -1.),
                    vertex(0.5, -1.),
                ]
            };
            let base = contour(0., 0.011);
            let edge = contour(0., 0.002);
            let top = contour(0.0022, 0.);
            for k in 0..6 {
                let j = (k + 1) % 6;
                m.panel([base[k], base[j], edge[j], edge[k]], RUBBER);
                m.panel([edge[k], edge[j], top[j], top[k]], SHOULDER);
            }
            m.panel([top[0], top[1], top[2], top[5]], TREAD);
            m.panel([top[5], top[2], top[3], top[4]], TREAD);
        }
    }
}

fn barrel(m: &mut Mesh, s: f32) {
    let n = X * s;
    // Warm plating on the return catches a different reflection from
    // the polished outer radius. The concave well drops back 91 mm.
    turn(
        m,
        s,
        96,
        &[
            (0.151, 0.274, NICKEL),
            (0.163, 0.274, HONEY),
            (0.169, 0.272, NICKEL),
            (0.172, 0.269, POLISH),
            (0.172, 0.265, POLISH),
            (0.169, 0.262, HONEY),
            (0.164, 0.260, NICKEL),
            (0.158, 0.259, HONEY),
        ],
    );
    turn(
        m,
        s,
        96,
        &[
            (0.158, 0.259, BRONZE),
            (0.149, 0.256, ALLOY),
            (0.110, 0.246, STEEL),
            (0.092, 0.238, FORGED),
            (0.082, 0.229, TRIM),
            (0.081, 0.215, FORGED),
            (0.085, 0.211, BRONZE),
            (0.092, 0.207, STEEL),
            (0.104, 0.188, FORGED),
            (0.106, 0.179, TRIM),
            (0.108, 0.175, ALLOY),
            (0.108, 0.171, STEEL),
            (0.105, 0.168, FORGED),
            (0.092, 0.165, TRIM),
            (0., 0.165, TRIM),
        ],
    );
    for i in 0..20 {
        let p = ray(s, TAU * (i as f32 + 0.5) / 20.) * 0.222;
        m.tube(
            p + n * 0.080,
            p + n * 0.085,
            0.0048,
            0.0038,
            6,
            true,
            BRONZE,
        );
    }
}

fn spokes(m: &mut Mesh, s: f32) {
    // Radial station, dish depth, angular sweep and half width. Each blade
    // widens at both joints and has a narrow machined leading bevel.
    let stations = [
        (0.051, 0.119, 0., 0.027),
        (0.076, 0.111, 0.023, 0.025),
        (0.098, 0.100, 0.060, 0.019),
        (0.123, 0.092, 0.119, 0.017),
        (0.147, 0.088, 0.168, 0.022),
        (0.169, 0.087, 0.201, 0.035),
    ];
    let section = [
        (-1., -0.015, TRIM),
        (-1., -0.006, FORGED),
        (-0.87, -0.001, IRON),
        (-0.71, 0.001, STEEL),
        (-0.47, 0.002, FORGED),
        (0.50, -0.001, FORGED),
        (0.84, -0.005, STEEL),
        (1., -0.011, TRIM),
        (1., -0.015, TRIM),
    ];
    let n = X * s;
    for i in 0..5 {
        let phase = i as f32 * TAU / 5.;
        sheet(m, section.len(), stations.len(), n, |u, j| {
            let (r, x, angle, width) = stations[j];
            let (t, depth, finish) = section[u];
            let radial = ray(s, phase + angle);
            (
                n * (x + depth) + radial * r + n.cross(radial) * (width * t),
                finish,
            )
        });
    }
}

fn centre(m: &mut Mesh, s: f32) {
    let n = X * s;
    turn(
        m,
        s,
        50,
        &[
            (0.033, 0.070, TRIM),
            (0.109, 0.070, TRIM),
            (0.118, 0.068, FORGED),
            (0.124, 0.063, STEEL),
            (0.126, 0.059, FORGED),
            (0.126, 0.041, TRIM),
            (0.130, 0.038, ALLOY),
            (0.130, 0.031, BRONZE),
        ],
    );
    for i in 0..5 {
        let p = ray(s, i as f32 * TAU / 5.) * 0.051;
        m.rod(p + n * 0.123, p + n * 0.127, 0.0092, 10, VOID);
        m.tube(p + n * 0.126, p + n * 0.135, 0.0071, 0.006, 6, true, NICKEL);
        m.rod(p + n * 0.135, p + n * 0.1358, 0.0034, 6, TRIM);
    }
    m.rod(n * 0.122, n * 0.135, 0.034, 40, BRASS);
    m.tube(n * 0.135, n * 0.149, 0.032, 0.029, 6, true, HONEY);
    m.rod(n * 0.149, n * 0.151, 0.022, 24, TRIM);
    m.tube(n * 0.151, n * 0.154, 0.014, 0.012, 12, true, BRONZE);
}

fn rotor(m: &mut Mesh, s: f32) {
    let n = X * s;
    m.rod(n * 0.023, n * 0.038, 0.152, 72, IRON);
    m.rod(n * 0.038, n * 0.046, 0.090, 48, TRIM);
    // Recesses in two staggered tracks on the rotor's friction surface.
    for i in 0..20 {
        let a = i as f32 * TAU / 20.;
        for (r, shift) in [(0.118, 0.), (0.139, 0.087)] {
            let p = ray(s, a + shift) * r + n * 0.0386;
            let center = m.vertex(p, n, [0., 0.], VOID);
            for j in 0..6 {
                let end = p + ray(s, j as f32 * TAU / 6.) * 0.0041;
                m.vertex(end, n, [0., 0.], VOID);
                m.tri(center, center + 1 + j, center + 1 + (j + 1) % 6);
            }
        }
    }
}

pub(super) fn turbine() -> Mesh {
    let mut m = Mesh::default();
    for s in [-1., 1.] {
        casing(&mut m, s);
        barrel(&mut m, s);
        rotor(&mut m, s);
        spokes(&mut m, s);
        centre(&mut m, s);
    }
    m
}

pub(super) fn brake(m: &mut Mesh, hub: f32, s: f32) {
    // Mount the front calipers behind the axle and the rears ahead of it.
    // The outer shoe leaves room for the front disc to yaw with steering.
    let angle = if hub < 0. { 78. } else { -78. };
    let q = Quat::euler(X * angle);
    let [_, radial, along] = q.axes();
    let axis = X * s;
    let p = v(if hub < 0. { 0.856 } else { 0.899 } * s, TYRE, hub);
    let at = |x, r, t| p + axis * x + radial * r + along * t;
    let paint = Finish(v(0.637, 0.177, 0.068), 1.);
    billet(
        m,
        at(0.054, 0.132, 0.),
        v(0.012, 0.050, 0.081),
        q,
        0.005,
        paint,
    );
    m.block(at(0.032, 0.158, 0.), v(0.046, 0.004, 0.041), q, FORGED);
    m.block(at(0.009, 0.133, 0.), v(0.008, 0.048, 0.071), q, FORGED);
    for t in [-0.029, 0.029] {
        m.rod(at(0.059, 0.127, t), at(0.062, 0.127, t), 0.009, 10, BRONZE);
        m.rod(at(0.062, 0.127, t), at(0.063, 0.127, t), 0.005, 6, TRIM);
    }
    m.block(at(0.060, 0.127, 0.), v(0.002, 0.005, 0.029), q, NICKEL);
}
