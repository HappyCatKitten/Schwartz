//! Sunken Relay's gulls. Three wing cycles drive two loose groups of birds.
use super::*;
use crate::mesh::Finish;

const HEAD: u16 = 1;
const TAIL: u16 = 2;
const LEFT: u16 = 3;
const RIGHT: u16 = 7;

const WHITE: V3 = v(0.94, 0.936, 0.91);
const GREY: V3 = v(0.53, 0.595, 0.66);
const INK: V3 = v(0.105, 0.126, 0.17);

// Join successive closed sections, including both ends. Mirroring a wing
// reverses its winding. Shared rings give the primaries a continuous camber.
fn loft(mesh: &mut Mesh, start: u32, width: u32, reverse: bool) {
    let end = mesh.verts.len() as u32 - width;
    let first = mesh.indices.len();
    for row in (start..end).step_by(width as usize) {
        for i in 0..width {
            let a = row + i;
            let b = row + (i + 1) % width;
            mesh.quad(a, b, b + width, a + width);
        }
    }
    for i in 1..width - 1 {
        mesh.tri(start, start + i + 1, start + i);
        mesh.tri(end, end + i, end + i + 1);
    }
    if reverse {
        for tri in mesh.indices[first..].as_chunks_mut::<3>().0 {
            tri.swap(1, 2);
        }
    }
}

fn wing(mesh: &mut Mesh, weights: &mut Vec<Weights>, shoulder: u16, side: f32) {
    let start = mesh.verts.len() as u32;
    // Span, leading and trailing edges, and half-thickness in metres.
    let sections = [
        (0.025, -0.090, 0.124, 0.029),
        (0.078, -0.090, 0.143, 0.026),
        (0.154, -0.082, 0.149, 0.024),
        (0.221, -0.090, 0.142, 0.023),
        (0.30, -0.116, 0.119, 0.021),
        (0.395, -0.140, 0.078, 0.018),
        (0.445, -0.131, 0.052, 0.016),
        (0.492, -0.110, 0.048, 0.015),
        (0.523, -0.091, 0.045, 0.014),
        (0.558, -0.071, 0.051, 0.013),
        (0.587, -0.052, 0.061, 0.012),
        (0.616, -0.032, 0.071, 0.011),
        (0.645, -0.010, 0.082, 0.010),
        (0.674, 0.014, 0.095, 0.009),
        (0.701, 0.039, 0.108, 0.008),
        (0.726, 0.064, 0.120, 0.007),
        (0.752, 0.093, 0.132, 0.006),
        (0.778, 0.125, 0.146, 0.004),
        (0.797, 0.153, 0.163, 0.002),
    ];
    let section = [
        (0., 0.),
        (0.18, 0.95),
        (0.52, 0.69),
        (0.89, 0.14),
        (1., -0.09),
        (0.54, -0.21),
        (0.17, -0.54),
    ];
    for (i, (x, lead, back, depth)) in sections.into_iter().enumerate() {
        let w = match x {
            x if x < 0.1 => Weights::pair(0, shoulder, smooth(0.022, 0.079, x)),
            x if x < 0.3 => Weights::pair(shoulder, shoulder + 1, smooth(0.134, 0.309, x)),
            x if x < 0.5 => Weights::pair(shoulder + 1, shoulder + 2, smooth(0.317, 0.481, x)),
            _ => Weights::pair(shoulder + 2, shoulder + 3, smooth(0.50, 0.68, x)),
        };
        for (u, height) in section {
            let z = mix(lead, back, u);
            // The aft edge is scalloped. Only the tips extend beyond the
            // common airfoil so the leading edge remains smooth.
            let tip = u == 1. && i % 2 == 1;
            let f = if tip {
                smooth(0.36, 0.64, x) * (1. - smooth(0.72, 0.80, x))
            } else {
                0.
            };
            let p = v(
                side * (x + 0.016 * f),
                0.021 + depth * height - 0.002 * f,
                z + 0.030 * f,
            );
            let base = if height > 0. {
                GREY * (1. - 0.19 * u)
            } else {
                WHITE * 0.91
            };
            // White secondary fringe and a black primary wedge with pale tips.
            let fringe = smooth(0.84, 0.99, u);
            let black = smooth(0.55, 0.61, x + 0.048 * u);
            let mirror = if tip {
                smooth(0.58, 0.67, x) * 0.77
            } else {
                smooth(0.773, 0.797, x)
            };
            let color = base
                .lerp(WHITE, fringe)
                .lerp(INK, black)
                .lerp(WHITE, mirror);
            mesh.vertex(p, ZERO, [x, u], Finish(color, 5.));
            weights.push(w);
        }
    }
    loft(mesh, start, section.len() as u32, side < 0.);
}

fn gull(rig: &Skeleton) -> Skin {
    let mut mesh = Mesh::empty(550, 3300);
    let mut weights = Vec::with_capacity(550);
    // Head, neck, breast, mantle and rump form one shell along local -Z.
    let body = [
        (-0.282, 0.040, 0.016, 0.017),
        (-0.265, 0.046, 0.038, 0.039),
        (-0.234, 0.043, 0.050, 0.052),
        (-0.194, 0.032, 0.047, 0.053),
        (-0.152, 0.009, 0.051, 0.053),
        (-0.101, -0.004, 0.062, 0.063),
        (-0.031, -0.009, 0.074, 0.070),
        (0.035, -0.009, 0.068, 0.061),
        (0.109, -0.004, 0.050, 0.043),
        (0.182, -0.003, 0.033, 0.025),
        (0.231, -0.007, 0.015, 0.009),
    ];
    let bill = [
        (-0.353, 0.027, 0.002, 0.004),
        (-0.346, 0.033, 0.008, 0.010),
        (-0.327, 0.036, 0.012, 0.015),
        (-0.310, 0.038, 0.011, 0.013),
        (-0.268, 0.040, 0.020, 0.018),
    ];
    let fan = [
        (0.115, 0., 0.039, 0.013),
        (0.186, -0.004, 0.060, 0.013),
        (0.244, -0.009, 0.086, 0.009),
        (0.301, -0.016, 0.098, 0.003),
    ];
    for (part, rings, steps) in [
        (0, body.as_slice(), 12),
        (HEAD, bill.as_slice(), 7),
        (TAIL, fan.as_slice(), 16),
    ] {
        let start = mesh.verts.len() as u32;
        for &(z, y, rx, ry) in rings {
            for i in 0..steps {
                let u = i as f32 / steps as f32;
                let (s, c) = (TAU * u).sin_cos();
                let mut p = v(rx * c, y + ry * s, z);
                let (color, w) = match part {
                    HEAD => {
                        let spot = if z < -0.32 && s < -0.5 {
                            v(0.91, 0.28, 0.07)
                        } else {
                            v(1., 0.69, 0.145)
                        };
                        (spot, Weights::rigid(HEAD))
                    }
                    TAIL => {
                        let split = (i % 2) as f32 * smooth(0.19, 0.30, z);
                        p.z -= 0.019 * c * c * smooth(0.22, 0.30, z) + 0.007 * split;
                        (
                            WHITE * (0.97 - 0.1 * split),
                            Weights::pair(0, TAIL, smooth(0.10, 0.19, z)),
                        )
                    }
                    _ => {
                        let saddle = smooth(0.08, 0.77, s)
                            * smooth(-0.15, -0.05, z)
                            * (1. - smooth(0.10, 0.19, z));
                        (
                            WHITE.lerp(GREY, saddle),
                            Weights::pair(0, HEAD, smooth(0.10, 0.197, -z)),
                        )
                    }
                };
                mesh.vertex(p, ZERO, [u, z], Finish(color, 5.));
                weights.push(w);
            }
        }
        loft(&mut mesh, start, steps, false);
    }
    wing(&mut mesh, &mut weights, LEFT, -1.);
    wing(&mut mesh, &mut weights, RIGHT, 1.);
    mesh.normals();
    for side in [-1., 1.] {
        let n = v(side, 0.29, -0.36).norm();
        let tangent = Y.cross(n).norm();
        let eye = v(side * 0.047, 0.052, -0.242);
        let pupil = Finish(INK * 0.32, 5.);
        let center = mesh.vertex(eye + n * 0.003, n, [0.; 2], pupil);
        for i in 0..8 {
            let (s, c) = (TAU * i as f32 / 8.).sin_cos();
            let d = tangent * c + n.cross(tangent) * s;
            let a = mesh.vertex(eye + d * 0.0048 + n * 0.002, n, [0.; 2], pupil);
            mesh.vertex(
                eye + d * 0.0085,
                (n + d * 0.6).norm(),
                [0.; 2],
                Finish(v(0.66, 0.48, 0.20), 5.),
            );
            let b = center + 1 + (i + 1) % 8 * 2;
            mesh.tri(center, a, b);
            mesh.quad(a, a + 1, b + 1, b);
        }
    }
    weights.resize(mesh.verts.len(), Weights::rigid(HEAD));
    rig.bind(mesh, weights).expect("gull skin")
}

fn anatomy() -> Skeleton {
    let mut joints = vec![
        (None, Transform::default()),
        (Some(0), Transform::at(v(0., 0.021, -0.152))),
        (Some(0), Transform::at(v(0., 0., 0.139))),
    ];
    for side in [-1., 1.] {
        // Shoulder, elbow, wrist, and the spring of the outer primaries.
        let mut parent = 0;
        for (dx, dz) in [
            (0.052, -0.018),
            (0.169, -0.018),
            (0.174, -0.038),
            (0.204, 0.074),
        ] {
            let dy = if parent == 0 { 0.021 } else { 0. };
            joints.push((Some(parent), Transform::at(v(side * dx, dy, dz))));
            parent = joints.len() - 1;
        }
    }
    Skeleton::new(joints).expect("gull skeleton")
}

fn cycle(rig: &Skeleton, flap: bool) -> Clip {
    // Flight feathers lag the bones on the recovery stroke. The body moves
    // slightly in opposition to the wings and the neck steadies the head.
    let keys = if flap { 24 } else { 12 };
    let tracks = rig.0.iter().enumerate().map(|(i, joint)| {
        let channel = (0..keys)
            .map(|k| {
                let t = k as f32 / keys as f32;
                let (s, c) = (TAU * t).sin_cos();
                let mut tr = joint.bind;
                let stroke = if flap { s } else { 0. };
                let angles = match i {
                    0 => {
                        tr.translation.y -= 0.012 * stroke;
                        v(-1.6 * stroke, 0., 0.)
                    }
                    1 => v(1.6 * stroke, if flap { 0. } else { 8. * s }, 0.),
                    2 => v(2. * s + 4. * stroke, 0., 0.),
                    _ => {
                        let side = if i < RIGHT as usize { -1. } else { 1. };
                        let (pitch, sweep, lift) = match ((i - 3) % 4, flap) {
                            (0, true) => (-3. * c, 3., 10. + 32. * s),
                            (1, true) => (-5. * c, -10. - 6. * c, -7. - 15. * c - 5. * s),
                            (2, true) => (-8. * c, 11. + 10. * c, -6. - 16. * c - 9. * s),
                            (_, true) => (-3. * c, 2., -2. - 10. * c - 7. * s),
                            (0, false) => (0., 0., 11. + 2. * s),
                            (1, false) => (0., -2., -8. + 2. * s),
                            (2, false) => (0., 4., -13. + 3. * c),
                            (_, false) => (0., 1., 5. + 3. * c),
                        };
                        v(pitch, side * sweep, side * lift)
                    }
                };
                tr.rotation = Quat::euler(angles);
                (t, tr)
            })
            .collect();
        (i, channel)
    });
    rig.clip(1., Playback::Loop, tracks).expect("flight clip")
}

struct Flight {
    skin: Skin,
    instances: [M4; 2],
    count: usize,
}

/// Five gulls share three poses. Each slot has a stable mesh and index buffer.
pub struct Flock {
    glide: Clip,
    flap: Clip,
    pose: Pose,
    flights: [Flight; 3],
}
impl Default for Flock {
    fn default() -> Self {
        Self::new()
    }
}
impl Flock {
    pub fn new() -> Self {
        let rig = anatomy();
        let skin = gull(&rig);
        Self {
            glide: cycle(&rig, false),
            flap: cycle(&rig, true),
            pose: rig.pose(),
            flights: [skin.clone(), skin.clone(), skin].map(|skin| Flight {
                skin,
                instances: [M4::IDENTITY; 2],
                count: 0,
            }),
        }
    }

    /// Time in seconds and camera position in metres. Upload each returned
    /// mesh once per frame, then draw all its model matrices by instancing.
    pub fn sample(&mut self, time: f32, eye: V3) -> impl Iterator<Item = (u32, &Mesh, &[M4])> {
        for (i, flight) in self.flights.iter_mut().enumerate() {
            flight.count = 0;
            if !(time * 3.).is_finite() || !eye.finite() {
                continue;
            }
            for bird in (i..5).step_by(3) {
                let m = path(bird, time);
                if (m.column(3) - eye).len2() < 185. * 185. {
                    flight.instances[flight.count] = m;
                    flight.count += 1;
                }
            }
            if flight.count == 0 {
                continue;
            }
            let shift = i as f32;
            let stroke = time * (2.45 + shift * 0.14) + shift * 0.37;
            let drift = time * (0.39 - shift * 0.03) + shift * 0.51;
            let power = smooth(
                0.21,
                0.78,
                (time * (1.09 + 0.11 * shift) + 2.25 * shift).sin()
                    + 0.22 * (0.79 * time + 1.6 * shift).sin(),
            );
            self.pose
                .blend((&self.glide, drift), (&self.flap, stroke), power)
                .expect("flight pose");
            flight
                .skin
                .deform(&mut self.pose)
                .expect("gull deformation");
        }
        self.flights
            .iter()
            .enumerate()
            .filter(|(_, f)| f.count != 0)
            .map(|(i, f)| (i as u32, f.skin.mesh(), &f.instances[..f.count]))
    }
}

fn path(i: usize, time: f32) -> M4 {
    // Two circuits over the cove. Derive pitch from the path tangent and
    // roll from the horizontal acceleration towards the inside of a turn.
    let (a, rx, rz, h, size) = [
        (0.655, 12.55, 13., 0.12, 1.02),
        (0.996, 14.4, 11., 1.94, 0.91),
        (0.345, 11.4, 15.4, 0.04, 0.96),
        (2.1, 14.5, 9., 0., 0.98),
        (2.45, 12., 10.4, 1.3, 1.04),
    ][i];
    let near = i < 3;
    let omega = if near { -0.505 } else { 0.47 };
    let (s, c) = (a + time * omega).sin_cos();
    let (mut p, dy) = if near {
        let y = 16.6 - 3.9 * c - 2.8 * s + 1.68 * s * c;
        (
            v(2.2 + rx * s, y + h, -17. + rz * c),
            3.9 * s - 2.8 * c + 1.68 * (c * c - s * s),
        )
    } else {
        (v(-1. + rx * s, 11. + h - 2.3 * c, -41. + rz * c), 2.3 * s)
    };
    // Slow undulations keep the flight paths from repeating every lap.
    let rate = 0.68 + 0.041 * i as f32;
    let (lift, slope) = (rate * time + 2.35 * i as f32).sin_cos();
    p.y += 0.36 * lift;
    let forward = (v(rx * c, dy, -rz * s) * omega + Y * (0.36 * rate * slope)).norm();
    let right = forward.cross(Y).norm();
    let up = right.cross(forward);
    let acceleration = v(-rx * s, 0., -rz * c) * (omega * omega);
    let (sin, cos) = (acceleration.dot(right) / 9.81).atan().sin_cos();
    M4::basis(
        (right * cos - up * sin) * size,
        (right * sin + up * cos) * size,
        -forward * size,
        p,
    )
}
