//! Quayside joinery and coastal craft.
use super::*;

pub fn chain() -> Mesh {
    let mut m = Mesh::default();
    for x in [-4., 0.] {
        let at = Z * x;
        m.rod(at, at + Y * 0.19, 0.154, 6, BRONZE);
        m.tube(at + Y * 0.12, at + Y * 0.94, 0.097, 0.06, 6, true, STEEL);
        m.sphere(at + Y * 0.986, ONE * 0.098, 4, 7, GOLD);
        let sag = |i| {
            let t = i as f32 / 6.;
            at + Z * (4. * t) + Y * (0.78 - 1.11 * t * (1. - t))
        };
        for j in 0..6 {
            m.tube(sag(j), sag(j + 1), 0.024, 0.024, 4, false, BRONZE);
        }
    }
    m
}

pub fn beacon() -> Mesh {
    let mut m = Mesh::default();
    m.tube(ZERO, Y * 1.35, 2.4, 1.93, 8, true, SAND);
    m.rod(Y * 1.35, Y * 1.67, 2.1, 8, CREAM);
    m.tube(Y * 1.67, Y * 7.58, 1.86, 1.1, 8, true, WALL);
    for j in 0..8 {
        let q = Quat::axis(Y, (j as f32 + 0.5) * TAU / 8.);
        let n = q.rotate(Z);
        let p = n * 1.51 + Y * 3.86;
        m.block(p, v(0.58, 2.92, 0.15), q * Quat::axis(X, -0.117), ENAMEL);
        m.block(
            p + n * 0.092,
            v(0.11, 2.25, 0.06),
            q * Quat::axis(X, -0.117),
            GOLD,
        );
        m.rod(n * 1.29 + Y * 8.15, n * 1.29 + Y * 10.4, 0.105, 6, BRONZE);
    }
    m.tube(Y * 7.3, Y * 7.92, 1.25, 1.95, 8, true, ENAMEL);
    m.rod(Y * 7.92, Y * 8.12, 2.09, 8, GOLD);
    m.rod(Y * 8.12, Y * 8.45, 1.63, 8, DARK);
    m.rod(Y * 8.45, Y * 10.36, 1.09, 12, LAMP);
    m.rod(Y * 10.36, Y * 10.69, 1.67, 8, GOLD);
    m.tube(Y * 10.69, Y * 12.98, 1.81, 0.23, 8, true, ENAMEL);
    m.rod(Y * 12.94, Y * 15.42, 0.079, 6, GOLD);
    m.sphere(Y * 13.23, ONE * 0.29, 5, 8, GOLD);
    m
}

pub fn sloop() -> Mesh {
    let mut m = Mesh::default();
    let at = |s: f32, sign: f32, height: f32| {
        let width = (1. - s * s).max(0.).powf(0.67) * (1.77 - 0.31 * s);
        v(
            width * sign * (0.86 + height * 0.14),
            height + 0.42 * s * s,
            -6.98 * s,
        )
    };
    for sign in [-1., 1.] {
        for j in 0..16 {
            let lo = -0.96 + j as f32 * 0.122;
            let hi = lo + 0.122;
            for (bottom, top, f) in [
                (-0.88, 0.13, PEACH),
                (0.13, 0.83, ENAMEL),
                (0.83, 0.94, GOLD),
                (0.94, 1.14, CREAM),
            ] {
                let mut row = [
                    at(lo, sign, bottom),
                    at(hi, sign, bottom),
                    at(hi, sign, top),
                    at(lo, sign, top),
                ];
                if sign < 0. {
                    row.reverse();
                }
                m.panel(row, f);
            }
            if sign > 0. {
                m.panel(
                    [
                        at(lo, -1., 1.14),
                        at(lo, 1., 1.14),
                        at(hi, 1., 1.14),
                        at(hi, -1., 1.14),
                    ],
                    SAND,
                );
            }
        }
        let p = v(sign * 0.973, 1.57, 2.64);
        for j in -2..=2 {
            m.rod(
                p + Z * (j as f32 * 0.62),
                p + Z * (j as f32 * 0.62) + X * (sign * 0.096),
                0.17,
                8,
                STEEL,
            );
        }
    }
    m.cuboid(v(0., 1.49, 2.6), v(1.99, 0.73, 3.98), CREAM);
    m.cuboid(v(0., 1.91, 2.6), v(2.16, 0.15, 4.14), ENAMEL);
    m.rod(Y * 1.02, Y * 16.26, 0.083, 8, GOLD);
    m.rod(Y * 2.25, Y * 2.25 + Z * 5.61, 0.056, 6, OCHRE);
    for sign in [-1., 1.] {
        let mast = if sign > 0. { 15.6 } else { 13.87 };
        let chord = if sign > 0. { 5.69 } else { 6.62 };
        let pt = |s: f32, t: f32| {
            v(
                (s * PI).sin() * 0.79 * (1. - t),
                2.47 + t * (mast - 2.47),
                sign * (s * chord * (1. - t) + 0.098),
            )
        };
        for i in 0..6 {
            for j in 0..6 {
                let u = i as f32 / 6.;
                let t = j as f32 * 0.163;
                let mut pts = [
                    pt(u, t),
                    pt(u + 1. / 6., t),
                    pt(u + 1. / 6., t + 0.163),
                    pt(u, t + 0.163),
                ];
                let paint = if j == 1 && sign > 0. { PEACH } else { CREAM };
                // Split the two fabric faces so their opposing normals never z-fight.
                m.panel(pts.map(|p| p - X * (0.014 * sign)), paint);
                pts.reverse();
                m.panel(pts.map(|p| p + X * (0.014 * sign)), paint);
            }
        }
        m.rod(Z * (sign * 6.37) + Y * 1.1, Y * 15.99, 0.029, 4, BRONZE);
        m.rod(X * (sign * 1.72) + Y * 1.06, Y * 15.99, 0.024, 4, BRONZE);
    }
    let mut pennant = [
        Y * 15.51,
        Y * 16.22,
        Y * 16.03 + Z * 1.89,
        Y * 15.96 + Z * 1.89,
    ];
    m.panel(pennant.map(|p| p + X * 0.014), PEACH);
    pennant.reverse();
    m.panel(pennant.map(|p| p - X * 0.014), PEACH);
    m
}
