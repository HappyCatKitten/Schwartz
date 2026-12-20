//! Segmented power buses mounted on the existing outboard transit rails.
//! Each strip stores the instant of wave arrival at both ends. One static
//! draw feeds all six rings, including the decaying light behind the pulse.
use super::{COUNT, HUB, ORBITS, WIDTHS};
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

pub(super) fn make() -> Mesh {
    let mut mesh = Mesh::default();
    let pitch = TAU / COUNT as f32;
    for (i, [scale, incline, node, roll]) in ORBITS.into_iter().enumerate() {
        let q = Quat::euler(v(incline, node, roll));
        // Branch into the two halves of each orbit at its closest point to
        // receiver 07. Power reaches the more remote planes a little later.
        let start = HUB.dot(q.rotate(X)).atan2(HUB.dot(q.rotate(Z)));
        let delay = 27.86 + [0., 0.63, 1.21, 0.91, 1.42, 0.26][i];
        let arrival = |a: f32| delay + (a - start).cos().clamp(-1., 1.).acos() * scale * 0.68;
        let tint = if i == 1 || i == 3 {
            v(0.407, 0.779, 1.)
        } else {
            v(1., 0.594, 0.202)
        };
        let rail = Finish(tint, 16.);
        let y = if i % 2 == 0 { 1. } else { -1. };
        let up = q.rotate(Y) * y;
        for j in 0..COUNT {
            // The close receiver bays have their own break in the bus.
            if i == 0 && j.min(COUNT - 1 - j) < 4 {
                continue;
            }
            let angle = (j as f32 + 0.5) * pitch;
            let turn = q * Quat::axis(Y, angle);
            let n = turn.rotate(Z);
            let axis = turn.rotate(X);
            let p = turn.rotate(v(0., 3.23 * y * WIDTHS[i], 121.13)) * scale;
            // Unequal breaks reveal the couplings between districts.
            for (a, b) in [(-7.54, -2.16), (-1.83, 5.04), (5.63, 7.23)] {
                let t = |x: f32| arrival(angle + x / 120.);
                let l = p + axis * (a * scale);
                let r = p + axis * (b * scale);
                let side = up * (0.206 * scale * WIDTHS[i]);
                let lip = n * (0.245 * scale);
                for (u, v) in [(side, -side), (side - lip, side), (-side, -side - lip)] {
                    let normal = axis.cross(v - u).norm() * -y;
                    let k = mesh.verts.len() as u32;
                    mesh.vertex(l + u, normal, [t(a), 0.], rail);
                    mesh.vertex(r + u, normal, [t(b), 0.], rail);
                    mesh.vertex(r + v, normal, [t(b), 1.], rail);
                    mesh.vertex(l + v, normal, [t(a), 1.], rail);
                    if y < 0. {
                        mesh.quad(k, k + 1, k + 2, k + 3)
                    } else {
                        mesh.quad(k, k + 3, k + 2, k + 1)
                    }
                }
            }
        }
    }
    mesh
}
