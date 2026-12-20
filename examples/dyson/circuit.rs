//! Segmented power buses mounted on the existing outboard transit rails.
//! Each strip stores the instant of wave arrival at both ends. One static
//! draw feeds all six rings, including the decaying light behind the pulse.
use super::{COUNT, HUB, ORBITS, WIDTHS};
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh},
    scene::{kind::POINT, Actor},
};

pub(super) fn make(level: &mut Level) -> Result<Mesh, String> {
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
        // Carry the same timing and plane into the runtime as the two
        // counter-propagating light fronts. The cut can seek in either
        // direction without stepping a simulation to reach this instant.
        for j in 0..2 {
            let mut a = Actor::new(POINT, ZERO);
            a.id = 240 + 2 * i as u32 + j;
            a.phase = start;
            a.amplitude = delay;
            a.speed = if j == 0 { 1. } else { -1. } / (scale * 0.68);
            a.range = 24. * scale;
            a.mat.color = tint;
            a.mat.glow = 0.;
            level.scene.spawn(a)?;
        }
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
                let side = up * (0.255 * scale * WIDTHS[i]);
                let lip = n * (0.54 * scale);
                for (u, v) in [
                    (side, -side),
                    (side - lip, side),
                    (-side, -side - lip),
                    (-side - lip, side - lip),
                ] {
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
    Ok(mesh)
}
