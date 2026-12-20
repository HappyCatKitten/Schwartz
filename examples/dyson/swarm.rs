//! Two loose streams of autonomous collectors. Each knot samples part of
//! an inclined ellipse with the star at its focus. Their slow precession
//! belongs to the film rig, so the complete fleet shares one mesh.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const FOIL: Finish = Finish(v(0.535, 0.428, 0.314), 10.);
const VANE: Finish = Finish(v(0.217, 0.222, 0.229), 2.);
const FRAME: Finish = Finish(v(0.138, 0.131, 0.118), 13.);
const EDGE: Finish = Finish(v(0.433, 0.297, 0.164), 13.);
const GLINT: Finish = Finish(v(0.482, 0.319, 0.153), 3.);
const PILOT: Finish = Finish(v(0.391, 0.491, 0.63), 3.);

fn foil(m: &mut Mesh, mut points: [V3; 4], finish: Finish) {
    m.panel(points, finish);
    points.reverse();
    m.panel(points, finish);
}

fn kite(m: &mut Mesh, p: V3, q: Quat, span: f32, id: usize) {
    let at = |x, y, z| p + q.rotate(v(x, y, z)) * span;
    m.block(p, v(0.136, 0.255, 0.203) * span, q, FRAME);
    let sweep = match id % 3 {
        0 => 0.118,
        1 => -0.058,
        _ => 0.,
    };
    let taper = if id % 3 == 1 { 0.219 } else { 0.086 };
    for side in [-1., 1.] {
        let bottom = at(0.062 * side, -0.084, 0.);
        let top = at(0.062 * side, 0.081, 0.);
        let tip = |y| at(0.5 * side, y, 0.056);
        let a = tip(sweep - taper);
        let b = tip(sweep + taper);
        let leading = top.lerp(bottom, 0.25);
        let end = b.lerp(a, 0.25);
        foil(
            m,
            [bottom, a, end, leading],
            if id % 5 < 2 { FOIL } else { VANE },
        );
        foil(
            m,
            [leading, end, b, top],
            if id % 7 == 1 { GLINT } else { EDGE },
        );
    }
    if span > 0.89 {
        // The large sails carry a vertical radiator and a slender
        // stabilising boom. Both remain legible edge-on to the camera.
        foil(
            m,
            [
                at(0., -0.093, 0.036),
                at(0., -0.367, 0.154),
                at(0., -0.314, 0.261),
                at(0., -0.094, 0.101),
            ],
            FOIL,
        );
        m.tube(
            at(0., 0.093, 0.),
            at(0., 0.39, -0.065),
            0.019 * span,
            0.008 * span,
            4,
            false,
            EDGE,
        );
    }
    if id % 11 == 3 {
        m.block(
            at(0., 0.098, 0.086),
            v(0.071, 0.057, 0.057) * span,
            q,
            PILOT,
        );
    }
}

pub(super) fn fleet() -> Mesh {
    let mut m = Mesh::empty(14_000, 20_000);
    let mut seed = 0x5ba5_146bu32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let mut id = 0;
    for (plane, semi, e, knots) in [
        (
            Quat::euler(v(6., 0., -17.)),
            76.,
            0.093,
            [
                (-1.59, 14),
                (-0.88, 12),
                (-0.498, 22),
                (0.164, 17),
                (0.803, 9),
                (1.803, 13),
                (2.796, 15),
            ],
        ),
        (
            Quat::euler(v(-22., 0., 29.)),
            93.,
            0.075,
            [
                (-2.436, 11),
                (-1.532, 10),
                (-0.91, 10),
                (-0.339, 13),
                (0.261, 16),
                (1.096, 8),
                (2.281, 11),
            ],
        ),
    ] {
        for (start, count) in knots {
            // Stagger the vehicles across the width of the stream and
            // leave a short wake of stragglers at the tail of each knot.
            for j in 0..count {
                let t = (j as f32 + random() * 0.32) / count as f32;
                let angle = start + count as f32 * 0.018 * t * (1. + 0.46 * t);
                let r = semi * (1. - e * e) / (1. + e * angle.cos()) + 3.45 * (random() - 0.5);
                let basis = plane * Quat::axis(Y, angle);
                let p = basis.rotate(v(0., (random() - 0.5) * (3.1 + t * 3.4), r));
                let roll = 0.36 * start + 0.93 * (random() - 0.5);
                let aim = basis * Quat::axis(Z, roll) * Quat::axis(X, 0.89 * (random() - 0.5));
                let span = if j == 1 {
                    1.342
                } else {
                    0.495 + 0.734 * random().powi(2)
                };
                kite(&mut m, p, aim, span, id);
                id += 1;
            }
        }
    }
    m
}
