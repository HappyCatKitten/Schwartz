//! A repeating bay of bifacial collectors and its stationary receiver.
//! Coordinates along the spine are arc lengths measured from midspan.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const HAB: Finish = Finish(v(1., 0.739, 0.497), 3.);
const WORK: Finish = Finish(v(0.739, 0.877, 1.), 3.);
const MARK: Finish = Finish(v(1., 0.023, 0.006), 3.);
const HULL: Finish = Finish(v(0.172, 0.183, 0.193), 2.);
const SAIL: Finish = Finish(v(0.084, 0.101, 0.128), 12.);

const RADIUS: f32 = 120.;
const HALF: f32 = RADIUS * TAU / 96.;
const INSULATOR: Finish = Finish(v(0.46, 0.44, 0.398), 1.);
const PALE: Finish = Finish(v(0.552, 0.59, 0.61), 1.);
const NICKEL: Finish = Finish(v(0.431, 0.465, 0.49), 2.);
const STEEL: Finish = Finish(v(0.231, 0.266, 0.302), 2.);
const BLUE: Finish = Finish(v(0.338, 0.515, 0.608), 3.);
const PILOT: Finish = Finish(v(0.67, 0.806, 0.821), 3.);
const AMBER: Finish = Finish(v(1., 0.31, 0.062), 3.);
const BLACK: Finish = Finish(v(0.038, 0.046, 0.064), 5.);
const GOLD: Finish = Finish(v(0.49, 0.372, 0.228), 10.);
const COPPER: Finish = Finish(v(0.474, 0.247, 0.145), 10.);
const BRONZE: Finish = Finish(v(0.419, 0.231, 0.114), 10.);
const SILVER: Finish = Finish(v(0.782, 0.814, 0.839), 11.);
const TITANIUM: Finish = Finish(v(0.342, 0.405, 0.446), 11.);
const GRAPHITE: Finish = Finish(v(0.11, 0.138, 0.173), 13.);
const RED: Finish = Finish(v(0.461, 0.164, 0.078), 13.);
const ARC: Finish = Finish(v(1., 0.576, 0.133), 14.);
const OPTIC: Finish = Finish(v(0.134, 0.377, 0.527), 15.);

// Keep each piece of glass planar. The centre of each cassette follows
// the orbit, with the tilt about its hinge aimed at the stellar centre.
#[derive(Clone, Copy)]
struct Frame {
    p: V3,
    q: Quat,
}

impl Frame {
    fn new(x: f32, y: f32, z: f32) -> Self {
        let a = (x + HALF) / RADIUS;
        let (sin, cos) = a.sin_cos();
        Self {
            p: v((RADIUS + z) * sin, y, (RADIUS + z) * cos - RADIUS),
            q: Quat::axis(Y, a),
        }
    }

    fn at(self, x: f32, y: f32, z: f32) -> V3 {
        self.p + self.q.rotate(v(x, y, z))
    }

    fn block(self, m: &mut Mesh, offset: V3, size: V3, f: Finish) {
        m.block(self.p + self.q.rotate(offset), size, self.q, f);
    }

    fn strip(self, m: &mut Mesh, center: V3, width: f32, height: f32, f: Finish) {
        let p = self.p + self.q.rotate(center);
        let u = self.q.rotate(X) * (0.5 * width * center.z.signum());
        let v = self.q.rotate(Y) * (0.5 * height);
        m.panel([p - u - v, p + u - v, p + u + v, p - u + v], f);
    }
}

fn station(x: f32, y: f32, z: f32) -> V3 {
    Frame::new(x, y, z).p
}

fn joint(m: &mut Mesh, a: V3, b: V3, radius: f32, material: Finish) {
    m.tube(a, b, radius, radius, 6, false, material);
}

fn ram(m: &mut Mesh, a: V3, b: V3, r: f32, detail: u8) {
    let at = |t| a.lerp(b, t);
    joint(m, a, at(0.61), r, COPPER);
    joint(m, at(0.59), b, r * 0.59, SILVER);
    m.tube(at(0.54), at(0.64), r * 1.15, r * 0.78, 8, true, GOLD);
    if detail == 2 {
        for (t, material) in [(0.03, STEEL), (0.09, GOLD), (0.49, BRONZE), (0.93, NICKEL)] {
            m.rod(at(t), at(t + 0.022), r * 1.11, 10, material);
        }
        let offset = (b - a).cross(Z).norm() * (r * 1.16);
        joint(m, at(0.073) + offset, at(0.54) + offset, r * 0.18, GOLD);
    }
}

// Slack service umbilical with a pair of swaged end fittings.
fn cable(m: &mut Mesh, a: V3, b: V3, sag: V3, r: f32, material: Finish, detail: u8) {
    let count = if detail == 2 { 12 } else { 5 };
    let mut p = a;
    for i in 1..=count {
        let u = i as f32 / count as f32;
        let q = a.lerp(b, u) + sag * (4. * u * (1. - u));
        let d = (q - p).norm() * (r * 0.21);
        if i == 1 || i == count {
            m.tube(p - d, q + d, 1.62 * r, 1.62 * r, 6, true, NICKEL);
        } else {
            m.tube(p - d, q + d, r, r, 5, false, material);
        }
        p = q;
    }
}

// A flattened foil blanket under a retaining mesh. Alternating folds
// break up the reflection on the hot side of the converter cabinets.
fn blanket(m: &mut Mesh, f: Frame, size: V3, side: f32) {
    let at = |u: f32, t: f32, z: f32| {
        f.at(
            (u / 4. - 0.5) * size.x,
            (t / 7. - 0.5) * size.y,
            side * (size.z + z),
        )
    };
    for row in 0..7 {
        for col in 0..4 {
            let i = col as f32;
            let j = row as f32;
            let k = ((row * 19 + col * 37) % 11) as f32 * 0.1;
            let p = at(i + 0.35 + k * 0.3, j + 0.62 - k * 0.24, 0.007 + k * 0.018);
            let edge = [
                at(i, j, 0.),
                at(i + 1., j, 0.),
                at(i + 1., j + 1., 0.),
                at(i, j + 1., 0.),
            ];
            for h in 0..4 {
                let a = edge[h];
                let b = edge[(h + 1) % 4];
                let n = (a - p).cross(b - p).norm() * side;
                let start = m.vertex(p, n, [0.5, 0.5], GOLD);
                m.vertex(a, n, [0., 0.], GOLD);
                m.vertex(b, n, [1., 0.], GOLD);
                if side > 0. {
                    m.tri(start, start + 1, start + 2);
                } else {
                    m.tri(start, start + 2, start + 1);
                }
            }
        }
    }
}

// Offset die-cast lid with milled corners. The mounting face sits inside
// the backplane, so only the five exposed surfaces need closing.
fn cabinet(m: &mut Mesh, f: Frame, offset: V3, size: V3, finish: Finish) {
    let rim = |inset: f32, z: f32| {
        let w = size.x * 0.5 - inset;
        let h = size.y * 0.5 - inset;
        let c = w.min(h) * 0.34;
        [
            (-w + c, -h),
            (w - c, -h),
            (w, -h + c),
            (w, h - c),
            (w - c, h),
            (-w + c, h),
            (-w, h - c),
            (-w, -h + c),
        ]
        .map(|(x, y)| f.at(offset.x + x, offset.y + y, offset.z + z))
    };
    let bevel = (size.z * 0.34).min(size.x.min(size.y) * 0.092);
    let steps = [rim(0., 0.), rim(0., size.z - bevel), rim(bevel, size.z)];
    for pair in steps.windows(2) {
        for i in 0..8 {
            let j = (i + 1) % 8;
            m.panel([pair[0][i], pair[0][j], pair[1][j], pair[1][i]], finish);
        }
    }
    let first = m.verts.len() as u32;
    for p in steps[2] {
        m.vertex(p, f.q.rotate(Z), [0., 0.], finish);
    }
    for i in 1..7 {
        m.tri(first, first + i, first + i + 1);
    }
}

// A continuous metal pipe with formed elbows. Transport the normal plane
// through the bends so specular highlights run along the tube.
fn conduit(m: &mut Mesh, f: Frame, route: &[V3], radius: f32, coat: Finish) {
    let mut path = vec![route[0]];
    for corner in route.windows(3) {
        let first = corner[0] - corner[1];
        let last = corner[2] - corner[1];
        let r = (0.45 * first.len().min(last.len())).min(0.224);
        let a = first.norm() * r;
        let b = last.norm() * r;
        for j in 0..=4 {
            let t = j as f32 * 0.25;
            path.push(corner[1] + a * (1. - t).powi(2) + b * t * t);
        }
    }
    path.push(*route.last().unwrap());
    let mut up = Z;
    const SIDES: u32 = 8;
    for (j, &p) in path.iter().enumerate() {
        let tangent = (path[(j + 1).min(path.len() - 1)] - path[j.saturating_sub(1)]).norm();
        let side = tangent.cross(up).norm();
        up = side.cross(tangent);
        let base = m.verts.len() as u32;
        for i in 0..SIDES {
            let angle = i as f32 * TAU / SIDES as f32;
            let n = up * angle.cos() + side * angle.sin();
            let k = m.vertex(
                f.p + f.q.rotate(p + n * radius),
                f.q.rotate(n),
                [0., 0.],
                coat,
            );
            if j > 0 {
                let l = base + (i + 1) % SIDES;
                m.quad(k - SIDES, l - SIDES, l, k);
            }
        }
    }
}

struct Cassette {
    frame: Frame,
    half: V3,
    wing: f32,
    outer: f32,
    hinge: f32,
}

impl Cassette {
    fn service(&self, m: &mut Mesh, detail: u8) {
        let f = self.frame;
        let w = self.half.x;
        let h = self.half.y;
        let k = self.hinge;
        let x = -self.outer * 0.172;
        let y = k * h * 0.16;
        let pod = v(x, y, 0.115);
        let beacon = if k == self.wing { AMBER } else { BLUE };
        // The load paths run from all four anchors into the converter.
        // The bus and its trusses stand clear of the glass, catching light
        // on their reverse faces.
        for s in [-1., 1.] {
            for t in [-1., 1.] {
                let a = f.at(x + s * 0.243, y + t * 0.273, 0.267);
                let b = f.at(s * (w - 0.207), t * (h - 0.67), 0.157);
                let coat = if t == k { SILVER } else { GOLD };
                m.tube(a, b, 0.091, 0.053, 6, false, coat);
                if detail == 2 {
                    let anchor = v(s * (w - 0.207), t * (h - 0.67), 0.083);
                    cabinet(m, f, anchor, v(0.31, 0.433, 0.186), NICKEL);
                    m.rod(
                        b + f.q.rotate(Z) * 0.107,
                        b + f.q.rotate(Z) * 0.167,
                        0.082,
                        8,
                        GRAPHITE,
                    );
                    m.rod(
                        b + f.q.rotate(Z) * 0.156,
                        b + f.q.rotate(Z) * 0.191,
                        0.052,
                        6,
                        SILVER,
                    );
                    for j in [0.26, 0.76] {
                        m.tube(
                            a.lerp(b, j),
                            a.lerp(b, j + 0.078),
                            0.106,
                            0.098,
                            8,
                            true,
                            STEEL,
                        );
                    }
                }
            }
            if detail == 2 {
                let a = s * (w - 0.409);
                let b = s * (w - 0.556);
                let hand = v(x + s * 0.339, y - k * 0.106, 0.328);
                let edge = k * (h - 0.289);
                let elbow = y - k * 0.399;
                conduit(
                    m,
                    f,
                    &[
                        hand,
                        v(s * 0.818, elbow, 0.386),
                        v(a, elbow, 0.364),
                        v(a, edge, 0.332),
                        v(s * 0.848, edge, 0.31),
                        v(s * 0.489, edge, 0.166),
                    ],
                    0.064,
                    COPPER,
                );
                conduit(
                    m,
                    f,
                    &[
                        hand + Y * (k * 0.15),
                        v(s * 0.818, elbow + k * 0.149, 0.378),
                        v(b, elbow + k * 0.149, 0.364),
                        v(b, edge - k * 0.138, 0.295),
                        v(s * 0.491, edge - k * 0.138, 0.126),
                    ],
                    0.039,
                    SILVER,
                );
                for t in [0.25, 0.75] {
                    let y = mix(elbow, edge, t);
                    f.block(
                        m,
                        v((a + b) * 0.5, y, 0.238),
                        v(0.343, 0.121, 0.294),
                        GRAPHITE,
                    );
                    f.block(m, v((a + b) * 0.5, y, 0.411), v(0.338, 0.073, 0.058), GOLD);
                }
            } else {
                m.tube(
                    f.at(x + s * 0.194, y, 0.257),
                    f.at(s * 0.56, k * (h - 0.14), 0.194),
                    0.079,
                    0.057,
                    4,
                    false,
                    COPPER,
                );
            }
        }
        if detail == 2 {
            cabinet(m, f, pod - Z * 0.037, v(0.98, 1.135, 0.301), GRAPHITE);
            cabinet(m, f, pod + Z * 0.231, v(0.862, 1.049, 0.144), INSULATOR);
            f.block(m, pod + v(0., 0.122, 0.381), v(0.688, 0.384, 0.066), BLACK);
            for i in -2..=2 {
                f.block(
                    m,
                    pod + v(0., 0.122 + i as f32 * 0.069, 0.425),
                    v(0.617, 0.031, 0.057),
                    TITANIUM,
                );
            }
            for i in -1..=1 {
                f.block(
                    m,
                    pod + v(0.169 * i as f32, -0.196, 0.399),
                    v(0.11, 0.103, 0.066),
                    STEEL,
                );
                f.block(
                    m,
                    pod + v(0.169 * i as f32, -0.188, 0.443),
                    v(0.05, 0.055, 0.031),
                    if i == 1 { AMBER } else { RED },
                );
            }
            for s in [-1., 1.] {
                for t in [-1., 1.] {
                    let x = x + 0.372 * s;
                    let y = y + 0.337 * t;
                    m.rod(f.at(x, y, 0.46), f.at(x, y, 0.52), 0.042, 6, STEEL);
                }
            }
        } else {
            f.block(m, pod + Z * 0.166, v(0.925, 1.103, 0.406), INSULATOR);
            f.strip(m, pod + Z * 0.375, 0.718, 0.538, GRAPHITE);
        }
        f.strip(m, pod + v(0., -0.365, 0.381), 0.414, 0.059, beacon);
        let marker = v(self.outer * (w - 0.092), -k * 0.146, 0.);
        f.block(m, marker, v(0.175, 0.994, 0.321), GRAPHITE);
        for face in [-1., 1.] {
            f.strip(m, marker + Z * (face * 0.167), 0.084, 0.652, beacon);
        }
        if detail == 2 {
            for y in [-0.619, 0.619] {
                f.block(m, marker + Y * y, v(0.175, 0.221, 0.309), RED);
            }
        }
    }

    // Clip the two outboard corners more deeply to give the deployed
    // collector a stepped, swept outline and clearance for the actuators.
    fn outline(&self, margin: f32) -> [V3; 8] {
        let w = self.half.x - margin;
        let h = self.half.y - margin;
        let cut = |x: f32, y: f32| {
            let tip = if x == self.outer && y == self.wing {
                if self.hinge == self.wing {
                    0.40
                } else {
                    0.86
                }
            } else if x == self.outer {
                0.39
            } else {
                0.19
            };
            tip - margin * 0.53
        };
        let [a, b, c, d] = [cut(-1., -1.), cut(1., -1.), cut(1., 1.), cut(-1., 1.)];
        [
            v(-w + a, -h, 0.),
            v(w - b, -h, 0.),
            v(w, -h + b, 0.),
            v(w, h - c, 0.),
            v(w - c, h, 0.),
            v(-w + d, h, 0.),
            v(-w, h - d, 0.),
            v(-w, -h + a, 0.),
        ]
    }

    fn draw(&self, m: &mut Mesh, detail: u8) {
        let f = self.frame;
        let w = self.half.x;
        let h = self.half.y;
        let hinge = self.hinge;
        let cobalt = if hinge == self.wing {
            v(0.071, 0.098, 0.114)
        } else if self.outer == self.wing {
            v(0.103, 0.137, 0.161)
        } else {
            v(0.117, 0.136, 0.174)
        };
        for side in [-1., 1.] {
            let rim: &[(f32, f32, Finish)] = &[
                (0., 0.068, GRAPHITE),
                (0.023, 0.099, SILVER),
                (0.082, 0.099, NICKEL),
                (0.094, 0.082, STEEL),
                (0.114, 0.082, BLACK),
            ];
            let ring = |border, z: f32| self.outline(border).map(|p| f.at(p.x, p.y, z * side));
            let mut last = ring(0., 0.);
            for &(border, z, finish) in rim {
                let next = ring(border, z);
                for i in 0..8 {
                    let j = (i + 1) % 8;
                    if side > 0. {
                        m.panel([last[i], last[j], next[j], next[i]], finish);
                    } else {
                        m.panel([last[i], next[i], next[j], last[j]], finish);
                    }
                }
                last = next;
            }
            // Both sides are active. Each sealed plate owns its full UV
            // square, so the cell busbars follow its hinge through orbit.
            let normal = f.q.rotate(Z) * side;
            let base = m.verts.len() as u32;
            let color = Finish(cobalt * if side < 0. { 1. } else { 1.12 }, 12.);
            let border = rim.last().unwrap().0;
            let edge = self.outline(border);
            for (p, uv) in last.into_iter().zip(edge) {
                let u = 0.5 + 0.5 * uv.x / (w - border);
                let t = 0.5 + 0.5 * uv.y / (h - border);
                m.vertex(p, normal, [u, t], color);
            }
            for i in 1..7 {
                if side > 0. {
                    m.tri(base, base + i, base + i + 1);
                } else {
                    m.tri(base, base + i + 1, base + i);
                }
            }
            for sign in [-1., 1.] {
                let x = sign * (w - 0.064);
                f.block(
                    m,
                    v(x, 0., 0.103 * side),
                    v(0.023, 2. * h - 1.42, 0.013),
                    GOLD,
                );
                if detail == 2 {
                    for j in -2..=2 {
                        let y = j as f32 * (h - 0.94) * 0.5;
                        f.block(m, v(x, y, 0.113 * side), v(0.106, 0.116, 0.024), STEEL);
                        m.rod(
                            f.at(x, y, 0.124 * side),
                            f.at(x, y, 0.14 * side),
                            0.028,
                            6,
                            SILVER,
                        );
                    }
                }
            }
        }
        // Star-facing expansion joints. Offset the lips of the longitudinal
        // bus bars above the laminate so the ribs cast narrow raking shadows.
        let rib_x = (w - 0.114) * self.outer / 3.;
        let joint_y = (h - 0.114) * 0.5;
        for direction in [-1., 1.] {
            let x = rib_x * direction;
            let y = joint_y * direction;
            f.block(
                m,
                v(x, 0., -0.101),
                v(0.048, 2. * h - 0.088, 0.083),
                GRAPHITE,
            );
            f.strip(m, v(x, 0., -0.149), 0.018, 2. * h - 0.111, BRONZE);
            f.block(m, v(0., y, -0.092), v(2. * w - 0.278, 0.041, 0.031), STEEL);
            for crossbar in [-1., 1.] {
                let t = x * crossbar;
                f.block(m, v(t, y, -0.139), v(0.162, 0.078, 0.072), HULL);
                f.strip(m, v(t, y, -0.178), 0.096, 0.037, NICKEL);
            }
            // Segmented, non-emissive edge markers and copper service pads.
            let feed = (w - 0.266) * direction;
            f.block(
                m,
                v(feed, hinge * 0.326, -0.107),
                v(0.168, 1.112, 0.093),
                GRAPHITE,
            );
            for k in -2..=2 {
                f.strip(
                    m,
                    v(feed, hinge * 0.326 + 0.192 * k as f32, -0.162),
                    0.123,
                    0.104,
                    if k == 0 { COPPER } else { STEEL },
                );
            }
        }
        f.strip(m, v(0., 0., -0.092), 2. * w - 0.77, 0.032, BLACK);
        self.service(m, detail);
        // The sliding pivots meet a continuous transverse axle at y=±5.32.
        let y = (h + 0.11) * hinge;
        for sign in [-1., 1.] {
            let x = sign * 0.74;
            f.block(
                m,
                v(x, y - 0.085 * hinge, 0.),
                v(0.31, 0.31, 0.195),
                GRAPHITE,
            );
            m.rod(
                f.at(x - 0.21, y, 0.),
                f.at(x + 0.21, y, 0.),
                0.138,
                8,
                INSULATOR,
            );
            if detail == 2 {
                for dx in [-0.15, 0., 0.15] {
                    m.rod(
                        f.at(x + dx - 0.018, y, 0.),
                        f.at(x + dx + 0.018, y, 0.),
                        0.145,
                        10,
                        COPPER,
                    );
                }
                // Feedthrough and a flexible loop on the service side.
                let jack = v(x * 0.52, hinge * (h - 0.23), 0.139);
                f.block(m, jack, v(0.32, 0.36, 0.12), STEEL);
                f.block(m, jack + Z * 0.061, v(0.284, 0.27, 0.021), PALE);
                cable(
                    m,
                    f.at(jack.x, jack.y, 0.21),
                    f.at(x, y, 0.115),
                    v(0., -hinge * 0.175, 0.225),
                    0.025,
                    COPPER,
                    detail,
                );
                for dx in [-0.08, 0., 0.08] {
                    f.block(m, jack + v(dx, 0., 0.082), v(0.037, 0.152, 0.024), BLACK);
                }
            }
        }
        let tip = -hinge * (h - 0.053);
        f.block(m, v(0., tip, 0.), v(0.86, 0.11, 0.234), GRAPHITE);
        for side in [-1., 1.] {
            f.block(m, v(0., tip, 0.12 * side), v(0.55, 0.033, 0.015), BLUE);
        }
        if detail == 2 {
            // The return conductors are on the reverse face only.
            for sign in [-1., 1.] {
                let p = f.at(sign * (w - 0.23), -hinge * (h - 0.71), 0.109);
                let q = f.at(sign * (w - 0.23), hinge * (h - 0.23), 0.109);
                joint(m, p, q, 0.023, TITANIUM);
                joint(
                    m,
                    q,
                    f.at(sign * 0.49, hinge * (h - 0.23), 0.125),
                    0.021,
                    GOLD,
                );
            }
        }
    }
}

fn spine(m: &mut Mesh, detail: u8) {
    let mid = Frame::new(0., 0., 0.);
    // Four box chords with a Warren web. The ends insert into the
    // receiver yokes at 3.65 m on either side of the optical axis.
    for side in [-1., 1.] {
        for y in [-0.39, 0.39] {
            for i in 0..4 {
                let f = Frame::new((i as f32 - 1.5) * 2.1, y, side * 0.365);
                f.block(m, Z * -0.005, v(2.112, 0.184, 0.183), GRAPHITE);
                f.block(m, Z * (side * 0.093), v(2.10, 0.071, 0.021), NICKEL);
                if detail == 2 {
                    for j in -2..=2 {
                        let x = j as f32 * 0.42;
                        f.block(m, v(x, 0., side * 0.103), v(0.055, 0.159, 0.023), STEEL);
                        m.rod(
                            f.at(x, 0., side * 0.11),
                            f.at(x, 0., side * 0.135),
                            0.021,
                            6,
                            SILVER,
                        );
                    }
                }
            }
        }
        for i in 0..8 {
            let x = (i as f32 - 4.) * 1.05;
            let t = if i % 2 == 0 { 1. } else { -1. };
            joint(
                m,
                station(x, 0.38 * t, 0.36 * side),
                station(x + 1.05, -0.38 * t, 0.36 * side),
                0.081,
                STEEL,
            );
            joint(
                m,
                station(x, 0.37 * side, 0.36 * t),
                station(x + 1.05, 0.37 * side, -0.36 * t),
                0.058,
                NICKEL,
            );
        }
        for y in [-0.138, 0.138] {
            joint(
                m,
                mid.at(-4.20, y, side * 0.15),
                mid.at(4.20, y, side * 0.15),
                0.095,
                if y > 0. { COPPER } else { GOLD },
            );
        }
        for i in -3..=3 {
            let f = Frame::new(i as f32 * 1.05, 0., side * 0.46);
            f.block(m, Z * 0.01, v(0.19, 1.04, 0.14), STEEL);
            f.block(m, Z * (0.082 * side), v(0.094, 0.74, 0.038), INSULATOR);
            if detail == 2 {
                for y in [-0.395, 0.395] {
                    m.rod(
                        f.at(0., y, 0.02 * side),
                        f.at(0., y, 0.124 * side),
                        0.07,
                        8,
                        GRAPHITE,
                    );
                    m.rod(
                        f.at(0., y, 0.12 * side),
                        f.at(0., y, 0.16 * side),
                        0.041,
                        6,
                        SILVER,
                    );
                }
            }
        }
        // A segmented guide light is visible through the gaps between rings.
        for j in -1..=1 {
            let f = Frame::new(j as f32 * 2.08, -0.18, side * 0.57);
            f.block(m, ZERO, v(2.07, 0.156, 0.103), GRAPHITE);
            f.block(m, Z * (0.053 * side), v(1.89, 0.038, 0.024), BLUE);
        }
        let panel = Frame::new(side * 3.67, 0., 0.);
        panel.block(m, ZERO, v(0.38, 1.06, 1.06), STEEL);
        for x in [-0.096, 0.096] {
            panel.block(m, X * x, v(0.056, 1.082, 1.082), GOLD);
        }
    }
}

fn tower(m: &mut Mesh, wing: f32, detail: u8) {
    let f = Frame::new(0., 2.90 * wing, 0.08);
    f.block(m, ZERO, v(0.87, 4.87, 0.77), GRAPHITE);
    for side in [-1., 1.] {
        f.block(m, v(0.565 * side, 0., 0.), v(0.182, 5.04, 0.52), NICKEL);
    }
    for side in [-1., 1.] {
        f.block(
            m,
            v(0., -wing * 0.42, side * 0.387),
            v(0.745, 2.83, 0.08),
            BLACK,
        );
        // Interleaved cooling vanes extend beyond the heat pipe headers.
        let count = if detail == 2 { 24 } else { 10 };
        for i in 0..count {
            let y = wing * (-1.71 + 2.55 * i as f32 / (count - 1) as f32);
            let offset = if i % 2 == 0 { 0.064 } else { 0. };
            f.block(
                m,
                v(0., y, side * (0.49 + offset * 0.5)),
                v(0.84, 0.039, 0.19 + offset),
                STEEL,
            );
            if detail == 2 {
                f.block(
                    m,
                    v(0., y, side * (0.584 + offset)),
                    v(0.81, 0.012, 0.018),
                    TITANIUM,
                );
            }
        }
        let cabinet = v(0., 1.62 * wing, side * 0.455);
        f.block(m, cabinet, v(0.96, 1.21, 0.315), GRAPHITE);
        if detail == 2 {
            let cover = Frame {
                p: f.p + f.q.rotate(cabinet),
                q: f.q,
            };
            blanket(m, cover, v(0.843, 1.09, 0.163), side);
            for t in [-1., 1.] {
                cover.block(
                    m,
                    v(t * 0.37, 0., side * 0.186),
                    v(0.048, 1.156, 0.032),
                    NICKEL,
                );
            }
            for i in -2..=2 {
                cover.block(
                    m,
                    v(0., 0.207 * i as f32, side * 0.177),
                    v(0.8, 0.018, 0.021),
                    BRONZE,
                );
            }
        } else {
            f.block(m, cabinet + Z * (side * 0.16), v(0.843, 1.09, 0.016), GOLD);
        }
        let foot = v(0., -wing * 2.119, side * 0.418);
        f.block(m, foot, v(1.05, 0.42, 0.271), PALE);
        f.block(m, foot + Z * (side * 0.141), v(0.84, 0.113, 0.031), BLACK);
        f.block(m, foot + Z * (side * 0.156), v(0.60, 0.039, 0.018), PILOT);
        for t in [-1., 1.] {
            ram(
                m,
                f.at(t * 0.635, -wing * 2.27, side * 0.334),
                f.at(t * 0.635, wing * 1.188, side * 0.334),
                0.109,
                detail,
            );
            if detail == 2 {
                cable(
                    m,
                    f.at(t * 0.67, wing * 1.07, side * 0.37),
                    f.at(t * 0.23, wing * 2.26, side * 0.49),
                    v(t * 0.418, 0., side * 0.159),
                    0.042,
                    BLACK,
                    detail,
                );
                for i in -1..=1 {
                    let y = i as f32 * 0.785 - 0.34 * wing;
                    f.block(
                        m,
                        v(t * 0.554, y, side * 0.364),
                        v(0.475, 0.082, 0.195),
                        STEEL,
                    );
                }
            }
        }
    }
}

// Maintenance galleries bridge the tips of the near collectors. The bay
// doors open towards the incoming tenders. Their light wells and lamp
// bars are set back inside the lips of the shields.
fn gantry(m: &mut Mesh, wing: f32, side: f32, tip: f32, detail: u8) {
    let edge = tip - 0.16;
    let f = Frame::new(4.91 * side, wing * edge, -0.064 * (edge - 5.32));
    let offset = if side * wing > 0. { 0.64 } else { -0.77 };
    f.block(m, Z * 0.058, v(5.56, 0.449, 1.02), HULL);
    for sign in [-1., 1.] {
        f.block(
            m,
            v(0., 0.221 * wing, sign * 0.486),
            v(5.48, 0.187, 0.273),
            STEEL,
        );
        f.block(
            m,
            v(0., 0.261 * wing, sign * 0.638),
            v(5.41, 0.061, 0.046),
            NICKEL,
        );
        for col in [-1., 1.] {
            f.block(
                m,
                v(col * 2.35, 0., sign * 0.584),
                v(0.721, 0.418, 0.32),
                GRAPHITE,
            );
            f.strip(
                m,
                v(col * 2.35, -wing * 0.033, sign * 0.76),
                0.398,
                0.041,
                WORK,
            );
        }
    }
    let h = offset * 0.87;
    f.block(m, v(h, wing * 0.602, 0.056), v(3.21, 1.5, 1.53), GRAPHITE);
    f.block(m, v(h, wing * 1.194, 0.004), v(3.84, 0.26, 1.91), HULL);
    f.block(m, v(h, wing * 1.354, 0.009), v(3.51, 0.089, 1.636), NICKEL);
    f.block(m, v(h, wing * 1.479, 0.085), v(2.42, 0.22, 1.17), STEEL);
    for (facing, z) in [(1., 0.854), (-1., -0.733)] {
        let surface = |x, y, d| v(x + h, wing * y, z + facing * d);
        f.block(m, surface(0., 0.566, 0.), v(2.95, 0.693, 0.086), BLACK);
        for k in 0..3 {
            let (bits, tint) = match k {
                0 => (0b0110001100100111, WORK),
                1 => (0b1011101101001000, HAB),
                _ => (0b0101001110100001, WORK),
            };
            glazing(
                m,
                f,
                surface(0., 0.356 + 0.211 * k as f32, 0.052),
                0.146,
                u16::rotate_left(bits, if wing * side < 0. { 4 } else { 1 }),
                tint,
            );
        }
        f.block(m, surface(0., 0.98, 0.088), v(3.48, 0.18, 0.523), STEEL);
        for i in -2..=2 {
            let x = i as f32 * 0.627;
            f.block(m, surface(x, 1.004, 0.368), v(0.491, 0.176, 0.074), HULL);
            f.strip(
                m,
                surface(x, 1.006, 0.412),
                0.324,
                0.048,
                if i == 0 { AMBER } else { NICKEL },
            );
        }
        for rib in [-1., 1.] {
            f.block(
                m,
                surface(rib * 1.512, 0.504, 0.024),
                v(0.107, 0.852, 0.328),
                BRONZE,
            );
            f.block(
                m,
                surface(rib * 1.503, 0.71, 0.209),
                v(0.193, 0.122, 0.082),
                HULL,
            );
            if detail == 2 {
                let x = rib * 1.284;
                for i in 0..4 {
                    f.block(
                        m,
                        surface(x, 0.258 + i as f32 * 0.207, 0.072),
                        v(0.358, 0.03, 0.076),
                        STEEL,
                    );
                }
            }
        }
        // Exposed longitudinal rails on the celled surface.
        for j in [-1., 1.] {
            let foot = f.at(-1.158 * side, -wing * 0.137, facing * 0.515);
            let root = station(3.75 * side, 5.318 * wing, facing * 0.229);
            let shift = f.q.rotate(X) * (j * 0.147);
            m.tube(root + shift, foot + shift, 0.064, 0.064, 6, false, TITANIUM);
            if j < 0. {
                cable(
                    m,
                    foot,
                    station(6.76 * side, wing * 5.31, facing * 0.119),
                    v(side * 0.265, 0., facing * 0.761),
                    0.038,
                    STEEL,
                    detail,
                );
            }
        }
    }
    let peak = if wing * side < 0. { 2.89 } else { 3.51 };
    let axis = |x, t| f.at(h + x, wing * t, 0.21);
    for (x, r, height) in [
        (0.157, 0.056, peak),
        (-0.253, 0.111, peak * 0.79),
        (0.952, 0.035, peak * 0.72),
    ] {
        m.tube(axis(x, 1.484), axis(x, height), r, r * 0.49, 5, true, STEEL);
        if x > 0. && x < 0.5 {
            f.block(
                m,
                v(h + x, height * wing, 0.21),
                v(0.078, 0.076, 0.092),
                MARK,
            );
            for end in [-2.49, 2.49] {
                m.tube(
                    axis(x, height - 0.395),
                    f.at(end, wing * 0.241, 0.22),
                    0.018,
                    0.019,
                    4,
                    false,
                    NICKEL,
                );
            }
        }
    }
}

fn wing(m: &mut Mesh, sign: f32, detail: u8, layout: u8) {
    // Each bay uses two smaller inboard sails and four tip sails. A
    // cantilever at 5.32 m supports both tiers without closing the gaps
    // around the adjacent receivers.
    let hinge_y = 5.32 * sign;
    let height = [10.38, 8.49, 10.94][layout as usize];
    let centre = (height + 5.32) * 0.5;
    let mast = Frame::new(0., centre * sign, -0.064 * (centre - 5.32));
    let mast = Frame {
        q: mast.q * Quat::axis(X, -0.064 * sign),
        ..mast
    };
    mast.block(m, ZERO, v(0.276, height - 5.11, 0.307), GRAPHITE);
    mast.block(
        m,
        Y * ((height - centre + 0.025) * sign),
        v(0.134, 0.129, 0.186),
        PILOT,
    );
    tower(m, sign, detail);
    for side in [-1., 1.] {
        let chirality = side * sign;
        let (inner, outer) = match layout {
            1 => (8.36 + 0.13 * chirality, 10.25 - 0.59 * chirality),
            2 => (9.76 + 1.18 * chirality, 8.86 + 1.02 * chirality),
            _ => (10.10 + 0.28 * chirality, 8.62 - 0.37 * chirality),
        };
        let spar = inner.min(outer) + 0.23;
        gantry(m, sign, side, spar, detail);
        for (x, w, bottom, top) in [
            (2.63, 1.66, 1.70, 5.21),
            (1.98, 1.645, 5.43, inner),
            (5.53, 1.65, 5.43, outer),
        ] {
            let y = (top + bottom) * 0.5 * sign;
            let cant = if x > 4. {
                0.078
            } else if x < 2. {
                -0.039
            } else {
                0.048
            };
            let tilt = -y / RADIUS + cant * side;
            let mut frame = Frame::new(side * x, y, tilt * (y - hinge_y));
            frame.q = frame.q * Quat::axis(X, tilt);
            Cassette {
                frame,
                half: v(w, (top - bottom) * 0.5, 0.),
                wing: sign,
                outer: side,
                hinge: if top < 5.32 { sign } else { -sign },
            }
            .draw(m, detail);
        }
        let base = station(2.84 * side, 0.43 * sign, 0.33);
        let end = station(6.84 * side, hinge_y, 0.23);
        ram(m, base, end, 0.113, detail);
        let pivot = station(3.75 * side, hinge_y, 0.);
        joint(
            m,
            station(2.02 * side, 0.358 * sign, -0.23),
            pivot,
            0.092,
            BRONZE,
        );
        joint(
            m,
            pivot,
            station(3.75 * side, spar * sign, -0.064 * (spar - 5.32)),
            0.097,
            STEEL,
        );
        let axle_steps = 4;
        for i in 0..axle_steps {
            let dx = 7.14 * side / axle_steps as f32;
            let a = station(dx * i as f32, hinge_y, 0.);
            let b = station(dx * (i + 1) as f32, hinge_y, 0.);
            joint(m, a, b, 0.101, GOLD);
        }
        // Insulated deployment trunnion and the actuator hard points.
        for (x, y, z, material) in [
            (3.75, 5.32, 0., PALE),
            (6.84, 5.32, 0.105, INSULATOR),
            (2.84, 0.43, 0.272, STEEL),
        ] {
            let f = Frame::new(x * side, sign * y, z);
            f.block(m, ZERO, v(0.396, 0.31, 0.418), material);
            if detail == 2 {
                for face in [-1., 1.] {
                    m.rod(
                        f.at(0., 0., 0.19 * face),
                        f.at(0., 0., 0.255 * face),
                        0.122,
                        12,
                        GRAPHITE,
                    );
                    m.rod(
                        f.at(0., 0., 0.25 * face),
                        f.at(0., 0., 0.273 * face),
                        0.069,
                        8,
                        SILVER,
                    );
                }
            }
        }
        cable(
            m,
            station(side * 0.5, sign * 4.68, 0.32),
            end,
            v(0., -sign * 0.765, 0.46),
            0.045,
            BLACK,
            detail,
        );
        cable(
            m,
            station(side * 0.45, sign * 0.49, -0.32),
            pivot,
            v(0., -sign * 1.11, -0.49),
            0.036,
            GOLD,
            detail,
        );
        let root = Frame::new(2.63 * side, 1.552 * sign, 0.093);
        root.block(m, ZERO, v(2.87, 0.192, 0.208), STEEL);
        for x in [-0.96, 0.96] {
            root.block(m, X * x, v(0.245, 0.402, 0.256), PALE);
        }
        if detail == 2 {
            // Pairs of tension cables stay on the unlit side of the
            // plates. Bright metal lugs pick out their load paths.
            for i in 0..2 {
                let z = 0.235 + i as f32 * 0.076;
                let a = station(
                    0.,
                    (height - 0.09) * sign,
                    -0.064 * (height - 5.32) + 0.125 + i as f32 * 0.044,
                );
                let b = station(3.75 * side, hinge_y, z);
                joint(m, a, b, 0.019, TITANIUM);
                cable(
                    m,
                    base,
                    station(6.89 * side, hinge_y, z),
                    v(side * 0.19, 0., z + 0.052),
                    0.024,
                    if i == 0 { COPPER } else { BLACK },
                    detail,
                );
            }
            for x in [-1.14, -0.42, 0.42, 1.14] {
                root.block(m, v(x, 0., -0.138), v(0.211, 0.066, 0.064), RED);
            }
            for j in 0..8 {
                let f = Frame::new(side * (0.46 + j as f32 * 0.84), hinge_y, 0.);
                f.block(m, ZERO, v(0.074, 0.241, 0.248), STEEL);
            }
            let tip = Frame::new(3.749 * side, (spar - 0.03) * sign, -0.064 * (spar - 5.32));
            tip.block(m, ZERO, v(0.25, 0.196, 0.239), PALE);
            tip.block(m, Y * (0.118 * sign), v(0.096, 0.083, 0.181), AMBER);
        }
    }
}

/// Build one 7.5° bay, starting at the origin and extending along +X around
/// the star at local (0, 0, −120). Use detail 0 for distant rings, 1 for
/// nearby bays and 2 for close views of the service hardware.
pub(super) fn span(detail: u8) -> Mesh {
    variant(detail, 0)
}

/// Vary the wing silhouette while keeping the same mounts as [`span`].
/// Distant bays carry inhabited decks and a sealed transformer at the seam.
/// Layout indices wrap modulo three.
pub(super) fn variant(detail: u8, layout: u8) -> Mesh {
    let mut m = Mesh::default();
    if detail == 0 {
        district(&mut m, (layout % 3) as usize);
        return m;
    }
    spine(&mut m, detail);
    for sign in [-1., 1.] {
        wing(&mut m, sign, detail, layout % 3);
    }
    m
}

fn radial(a: f32) -> V3 {
    let (sin, cos) = a.sin_cos();
    v(cos, sin, 0.)
}

fn disc(m: &mut Mesh, radius: f32, z: f32, side: f32, count: u32, f: Finish) {
    let n = Z * side;
    let center = m.vertex(Z * z, n, [0.5, 0.5], f);
    for i in 0..count {
        let d = radial(side * TAU * i as f32 / count as f32);
        m.vertex(Z * z + d * radius, n, [0.5 + 0.5 * d.x, 0.5 + 0.5 * d.y], f);
        m.tri(center, center + 1 + i, center + 1 + (i + 1) % count);
    }
}

// An annular facet between two radius/depth stations. Changing the slope
// at the next station makes a sharp turned bevel in the reflected light.
fn flange(m: &mut Mesh, a: (f32, f32), b: (f32, f32), side: f32, count: u32, f: Finish) {
    let start = m.verts.len() as u32;
    for i in 0..count {
        let u = i as f32 / count as f32;
        let d = radial(TAU * u * side);
        let n = (d * (a.1 - b.1) + Z * (b.0 - a.0)).norm() * side;
        let k = m.vertex(d * a.0 + Z * a.1, n, [u, 0.], f);
        m.vertex(d * b.0 + Z * b.1, n, [u, 1.], f);
        let j = start + 2 * ((i + 1) % count);
        m.quad(k, k + 1, j + 1, j);
    }
}

// Habitation decks are modelled on the outer face, away from the star.
// A broken row of narrow panes gives distant hulls a scale cue. Group the
// lights instead of illuminating every single compartment on the deck.
fn glazing(m: &mut Mesh, f: Frame, p: V3, pitch: f32, lights: u16, lamp: Finish) {
    // Distant districts can put several windows inside one pixel. Merge
    // uninterrupted runs into light bars while retaining the dark gaps.
    // Approximate linear emission with squared tints, scaled by lit area.
    let height = (pitch * 0.73).max(0.124);
    let mut k = 0;
    while k < 16 {
        if lights & (1 << k) == 0 {
            k += 1;
            continue;
        }
        let start = k;
        let mut power = 0.;
        while k < 16 && lights & (1 << k) != 0 {
            let tint = [1., 0.43, 0.784, 0.876, 0.559][(k * 7 + lights as usize) % 5];
            power += tint * tint;
            k += 1;
        }
        let width = pitch * ((k - start) as f32 - 0.18);
        let x = ((start + k) as f32 * 0.5 - 8.) * pitch;
        let coverage = power * (pitch * 0.657) * (pitch * 0.447) / (width * height);
        f.strip(
            m,
            p + X * x,
            width,
            height,
            Finish(lamp.0 * coverage.sqrt(), lamp.1),
        );
    }
}

// Staggered segmented hull. Radius follows the centreline of each segment.
// The rails stay continuous through the different industrial districts.
fn district(m: &mut Mesh, layout: usize) {
    let handed = if layout == 2 { -1. } else { 1. };
    for k in 0..3 {
        let l = 2. * HALF / 3.;
        let f = Frame::new((k as f32 - 1.) * l, 0., 0.);
        f.block(m, Z * 0.076, v(l + 0.05, 4.52, 1.56), GRAPHITE);
        for wing in [-1., 1.] {
            f.block(
                m,
                v(0., 2.15 * wing, -0.27),
                v(l + 0.065, 0.56, 0.48),
                STEEL,
            );
            f.block(m, v(0., 2.12 * wing, 0.64), v(l + 0.075, 0.45, 0.36), HULL);
            f.strip(m, v(0., 1.97 * wing, -0.719), l, 0.128, BRONZE);
            if k == layout && wing == handed {
                // Outboard junctions pick up the receiver's ignition pulse.
                let feed = Finish(ARC.0 * 0.66, ARC.1);
                f.strip(m, v(-0.74, 2.17 * wing, 0.872), 1.78, 0.21, feed);
                f.strip(m, v(0.54, 2.17 * wing, 0.872), 0.37, 0.21, feed);
            }
            f.strip(m, v(0., 1.41 * wing, -0.722), l - 0.155, 0.784, SAIL);
        }
        let idx = (k + layout) % 3;
        let h = [0.35, 0.67, 0.505][idx];
        let y = handed * [-0.75, 0.416, -0.335][idx];
        f.block(m, v(0., y, 0.82 + h * 0.5), v(l - 0.28, 2.38, h), HULL);
        f.block(m, v(0., y, 0.84 + h), v(l - 0.47, 1.94, 0.124), BLACK);
        for (i, (x, w)) in [(-1.68, 1.12), (0., 2.01), (1.54, 0.88)]
            .into_iter()
            .enumerate()
        {
            let shade = [STEEL, GRAPHITE, NICKEL][(idx + i) % 3];
            f.block(m, v(x, y + 0.09, 0.94 + h), v(w, 1.27, 0.16), shade);
        }
        for (side, bits, coat) in [
            (1., 0b1110001110110011, HAB),
            (-1., 0b1100010000011100, WORK),
        ] {
            f.strip(m, v(0., y + 0.893 * side, 0.913 + h), 4.34, 0.095, BRONZE);
            glazing(
                m,
                f,
                v(0., y + 0.764 * side, 0.915 + h),
                0.284,
                u16::rotate_left(bits, idx as u32 * 3),
                coat,
            );
        }
        let edge = if y < 0. { 1. } else { -1. };
        f.block(
            m,
            v(0., edge * 1.564, 0.932),
            v(l - 0.08, 0.587, 0.225),
            BLACK,
        );
        for j in -2..=2 {
            let x = j as f32 * 0.93;
            f.block(
                m,
                v(x, edge * 1.564, 1.13),
                v(0.62, 0.421, 0.32),
                if j == 0 { BRONZE } else { HULL },
            );
        }
        // Exposed return pipes and inboard service galleries.
        for sign in [-1., 1.] {
            let y = sign * 0.853;
            f.block(m, v(0., y, -0.83), v(l + 0.042, 0.17, 0.28), STEEL);
            f.strip(m, v(0., y, -0.977), l, 0.065, COPPER);
        }
        f.block(m, v(0., 0., -0.79), v(l - 0.26, 1.21, 0.25), HULL);
        f.strip(m, v(0., 0., -0.923), l - 0.39, 0.55, BLACK);
        glazing(m, f, v(0., 0.105, -0.942), 0.257, 0b0001111011011100, HAB);
    }

    district_collectors(m, layout);
    observation_tower(m, layout, handed);
}

fn district_collectors(m: &mut Mesh, layout: usize) {
    // Cant the panel cassettes slightly about their long hinges to vary
    // reflections along the orbit. Outer rows are not all deployed.
    for sign in [-1., 1.] {
        let heights = match (layout, sign > 0.) {
            (0, true) => [7.06, 9.12, 8.73, 6.52],
            (0, false) => [6.15, 5.63, 7.88, 7.91],
            (1, true) => [5.98, 5.84, 5.48, 7.92],
            (1, false) => [7.41, 10.56, 8.58, 7.16],
            (_, true) => [6.72, 7.25, 8.44, 9.94],
            (_, false) => [5.98, 6.23, 5.19, 4.76],
        };
        let pitch = HALF * 0.5;
        for (j, top) in heights.into_iter().enumerate() {
            let x = (j as f32 - 1.5) * pitch;
            let y = (top - 2.37) * 0.5;
            let mut f = Frame::new(x, 2.37 * sign, 0.);
            let angle = [-0.133, 0.013, -0.044, 0.042][(j + layout) % 4];
            f.q = f.q * Quat::axis(X, sign * angle);
            let width = pitch - 0.294;
            f.block(m, v(0., y * sign, 0.), v(width, 2. * y, 0.23), HULL);
            for s in [-1., 1.] {
                f.strip(
                    m,
                    v(0., y * sign, 0.129 * s),
                    width - 0.17,
                    2. * y - 0.19,
                    SAIL,
                );
                f.strip(m, v(-0.49, y * sign, 0.148 * s), 0.097, 2. * y, BRONZE);
                f.strip(m, v(0., y * 1.29 * sign, 0.153 * s), width, 0.061, NICKEL);
                f.block(
                    m,
                    v((0.5 * width - 0.15) * s, y * sign, 0.191),
                    v(0.185, 2. * y, 0.22),
                    STEEL,
                );
            }
            f.block(
                m,
                v(0., 0.315 * sign, 0.29),
                v(width - 0.172, 0.638, 0.44),
                GRAPHITE,
            );
            f.strip(m, v(0., 0.42 * sign, 0.524), width - 0.311, 0.146, NICKEL);
            let end = 2. * y * sign;
            f.block(m, v(-0.496, end, 0.095), v(0.363, 0.811, 0.472), HULL);
            // The dark side of some blankets carries the shadowed
            // workshops and their inset observation decks.
            if (j + layout + usize::from(sign > 0.)).is_multiple_of(2) {
                let p = v(-0.366, end - sign * 0.391, 0.388);
                f.block(m, p, v(2.34, 1.094, 0.69), GRAPHITE);
                f.block(
                    m,
                    p + v(0.06, 0.495 * sign, 0.326),
                    v(2.54, 0.193, 0.28),
                    NICKEL,
                );
                f.block(m, p + v(-0.952, 0., 0.51), v(0.35, 1.236, 0.524), HULL);
                glazing(
                    m,
                    f,
                    p + v(0.242, 0.187 * sign, 0.362),
                    0.125,
                    0b0111001011001110,
                    WORK,
                );
                glazing(
                    m,
                    f,
                    p + v(0.242, -0.136 * sign, 0.362),
                    0.125,
                    0b0011001110100100,
                    HAB,
                );
                f.strip(
                    m,
                    p + v(-0.952, 0., 0.792),
                    0.133,
                    0.151,
                    if j < 2 { MARK } else { WORK },
                );
            }
            if j == layout {
                f.block(
                    m,
                    v(-0.496, end + 0.884 * sign, 0.182),
                    v(0.104, 1.32, 0.114),
                    STEEL,
                );
                f.block(
                    m,
                    v(-0.496, end + 1.56 * sign, 0.182),
                    v(0.141, 0.156, 0.143),
                    MARK,
                );
            }
        }
        // Clear of the outer array, an outrigger anchors the transit rail.
        let rail = Frame::new(0., sign * 3.23, 0.816);
        rail.block(m, Z * 0.071, v(15.91, 0.35, 0.273), HULL);
        rail.strip(m, Z * 0.221, 15.92, 0.042, NICKEL);
        for j in [-1., 1.] {
            let shade = if j * sign < 0. { WORK } else { HAB };
            glazing(
                m,
                rail,
                v(j * 3.93, 0., 0.236),
                0.353,
                0b0111100111010001u16.rotate_left(5 * layout as u32),
                shade,
            );
            let p = rail.at(j * 4.32, 0., 0.071);
            m.tube(
                p,
                station(j * 3.667, sign * 2.087, 0.764),
                0.124,
                0.165,
                4,
                false,
                STEEL,
            );
        }
    }
}

fn observation_tower(m: &mut Mesh, layout: usize, handed: f32) {
    // A few taller stacks silhouette against the disc at grazing angles.
    let f = Frame::new([2.62, -3.93, 0.27][layout], 0., 0.);
    let height = [2.95, 4.61, 2.31][layout];
    let foot = v(0., handed * 0.353, 1.04);
    f.block(
        m,
        foot + Z * (height * 0.5),
        v(1.38, 1.21, height),
        GRAPHITE,
    );
    for s in [-1., 1.] {
        f.block(
            m,
            foot + v(s * 0.79, 0., height * 0.388),
            v(0.42, 1.43, height * 0.76),
            STEEL,
        );
        f.block(
            m,
            foot + v(s * 0.737, 0., height * 0.86),
            v(0.32, 0.87, 0.184),
            NICKEL,
        );
    }
    // Tiered observation lounges wrapped around each tower.
    for sign in [-1., 1.] {
        let glass = Frame {
            p: f.at(foot.x, foot.y + sign * 0.624, 1.04 + height * 0.59),
            q: f.q * Quat::axis(X, -sign * PI * 0.5),
        };
        for j in 0..((height * 2.) as i32 - 1) {
            let y = (j as f32 - height * 0.75) * 0.324;
            glazing(
                m,
                glass,
                v(0., y, 0.015),
                0.109,
                [0x1968, 0x6432, 0x138e][(j as usize + layout) % 3],
                if j % 3 == 0 { HAB } else { WORK },
            );
        }
    }
    let top = foot + Z * height;
    f.block(m, top, v(2.07, 0.94, 0.42), HULL);
    f.block(m, top + Z * 0.23, v(2.14, 0.78, 0.129), BLACK);
    glazing(m, f, top + Z * 0.309, 0.13, 0b1101111101110111, HAB);
    m.tube(
        f.at(0., 0., 1.1 + height),
        f.at(0., 0., 1.1 + height * 1.63),
        0.127,
        0.041,
        4,
        false,
        TITANIUM,
    );
    f.block(
        m,
        v(0., 0., 1.1 + height * 1.63),
        v(0.136, 0.141, 0.135),
        if layout == 1 { MARK } else { WORK },
    );
}

fn distant_receiver(m: &mut Mesh) {
    // At the seam a recessed optical slit feeds a pair of angular
    // transformer stacks. Only the six nearest units expose their rotors.
    let f = Frame::new(-HALF, 0., 0.);
    m.cuboid(Z * 0.18, v(1.48, 5.08, 2.464), GRAPHITE);
    m.cuboid(-Z * 1.09, v(1.04, 4.94, 0.207), HULL);
    m.cuboid(-Z * 1.205, v(0.73, 4.72, 0.084), BLACK);
    f.strip(m, -Z * 1.259, 0.268, 2.76, Finish(ARC.0 * 0.61, ARC.1));
    for sign in [-1., 1.] {
        let y = sign * 1.196;
        m.cuboid(v(0., y, 1.46), v(1.806, 1.839, 0.566), STEEL);
        m.cuboid(v(0., y, 1.821), v(1.51, 1.677, 0.182), BLACK);
        for j in -2..=2 {
            m.cuboid(
                v(j as f32 * 0.255, y, 2.),
                v(0.131, 1.68, 0.247),
                if j == 0 { BRONZE } else { HULL },
            );
        }
        m.cuboid(v(0., sign * 2.31, 1.34), v(2.12, 0.43, 0.52), HULL);
        glazing(
            m,
            f,
            v(0., sign * 2.28, 1.623),
            0.124,
            0b1100111011001100,
            WORK,
        );
        for x in [-0.52, 0.52] {
            m.cuboid(v(x, sign * 1.688, -1.207), v(0.341, 1.386, 0.335), STEEL);
        }
    }
}

fn aperture(m: &mut Mesh, detail: u8) {
    let steps = if detail == 2 { 72 } else { 32 };
    m.tube(
        Z * -1.41,
        Z * 0.81,
        0.715,
        0.963,
        steps as usize,
        false,
        GRAPHITE,
    );
    let profile = [
        ((0.082, -1.553), (0.37, -1.543), OPTIC),
        ((0.37, -1.543), (0.59, -1.494), OPTIC),
        ((0.59, -1.494), (0.627, -1.494), BLUE),
        ((0.627, -1.494), (0.655, -1.518), BLACK),
        ((0.655, -1.518), (0.69, -1.518), SILVER),
        ((0.69, -1.518), (0.737, -1.44), GOLD),
        ((0.737, -1.44), (0.747, -1.24), STEEL),
    ];
    for (a, b, f) in profile {
        flange(m, a, b, -1., steps, f)
    }
    disc(m, 0.082, -1.553, -1., 24, ARC);
    disc(m, 0.958, 0.811, 1., steps, STEEL);
    flange(m, (0.29, 1.073), (0.64, 1.038), 1., steps, GRAPHITE);
    flange(m, (0.64, 1.038), (0.88, 0.824), 1., steps, COPPER);
    disc(m, 0.29, 1.073, 1., 24, BLUE);
    if detail == 2 {
        for i in 0..16 {
            let a = i as f32 * TAU / 16.;
            let d = radial(a);
            let p = d * 0.708;
            m.block(
                p - Z * 1.299,
                v(0.105, 0.18, 0.205),
                Quat::axis(Z, a),
                INSULATOR,
            );
            m.rod(p - Z * 1.432, p - Z * 1.388, 0.035, 6, STEEL);
            let q = d * 0.47;
            m.rod(q + Z * 1.05, q + Z * 1.088, 0.068, 8, TITANIUM);
        }
        for i in 0..4 {
            m.torus(Z * (0.78 - i as f32 * 0.126), 0.977, 0.053, 64, 7, COPPER);
        }
    }
}

fn rotors(m: &mut Mesh, detail: u8) {
    // The collector banks counter-sweep. A changing pitch across a vane
    // sends a narrow highlight along its leading edge as the eye passes.
    for (inner, outer, z0, z1, sweep, blades) in [
        (0.735, 1.74, -1.205, -0.592, 0.348, 20),
        (1.80, 2.597, -0.615, -0.941, -0.22, 28),
    ] {
        let pitch = TAU / blades as f32;
        let steps = if detail == 2 { 6 } else { 2 };
        for i in 0..blades {
            let a = i as f32 * pitch;
            let at = |u: f32, t: f32, d: f32| {
                let angle = a + pitch * 0.92 * t + sweep * (u * 0.7 + u * u * 0.3);
                let r = mix(inner, outer, u);
                let z = mix(z0, z1, u) + 0.112 * t - 0.207 * u * (1. - u) + d;
                radial(angle) * r + Z * z
            };
            let finish = if i % 7 == 0 {
                BRONZE
            } else if sweep > 0. {
                STEEL
            } else {
                COPPER
            };
            for j in 0..steps {
                let u = j as f32 / steps as f32;
                let w = (j + 1) as f32 / steps as f32;
                for (a, b, f) in [(0., 0.114, GOLD), (0.114, 1., finish)] {
                    m.panel([at(u, a, 0.), at(u, b, 0.), at(w, b, 0.), at(w, a, 0.)], f);
                }
                m.panel(
                    [
                        at(u, 0., 0.092),
                        at(w, 0., 0.092),
                        at(w, 1., 0.092),
                        at(u, 1., 0.092),
                    ],
                    GRAPHITE,
                );
                m.panel(
                    [
                        at(u, 0., 0.),
                        at(w, 0., 0.),
                        at(w, 0., 0.092),
                        at(u, 0., 0.092),
                    ],
                    BRONZE,
                );
                m.panel(
                    [
                        at(u, 1., 0.),
                        at(u, 1., 0.092),
                        at(w, 1., 0.092),
                        at(w, 1., 0.),
                    ],
                    GRAPHITE,
                );
                if detail == 2 {
                    for t in [0.26, 0.45, 0.64, 0.83] {
                        joint(
                            m,
                            at(u, t, -0.012),
                            at(w, t, -0.012),
                            0.014,
                            if sweep > 0. { TITANIUM } else { BRONZE },
                        );
                    }
                }
            }
        }
    }
    for (r, z, coat) in [
        (1.74, -0.593, NICKEL),
        (1.779, -0.601, BLUE),
        (2.61, -0.956, GOLD),
    ] {
        flange(m, (r - 0.018, z), (r + 0.018, z), -1., 64, coat);
    }
}

fn housing(m: &mut Mesh, detail: u8) {
    let steps = if detail == 2 { 96 } else { 48 };
    let case = [
        ((2.61, -0.96), (2.714, -0.96), TITANIUM),
        ((2.714, -0.96), (2.826, -0.818), STEEL),
        ((2.826, -0.818), (3.38, -0.818), GRAPHITE),
        ((3.38, -0.818), (3.54, -0.62), NICKEL),
        ((3.54, -0.62), (3.54, 0.495), GRAPHITE),
        ((3.54, 0.495), (3.31, 0.687), STEEL),
        ((3.31, 0.687), (2.78, 0.687), BLACK),
        ((2.78, 0.687), (2.61, 0.56), NICKEL),
        ((2.61, 0.56), (2.61, -0.96), GRAPHITE),
    ];
    for (a, b, f) in case {
        flange(m, a, b, -1., steps, f)
    }
    // Twelve replaceable shields are divided by recessed service seams.
    for i in 0..12 {
        let a = i as f32 * TAU / 12.;
        let at = |r, z| radial(a) * r + Z * z;
        let q = Quat::axis(Z, a);
        if i % 6 != 0 {
            m.arc(
                3.092,
                0.6,
                -0.84,
                0.219,
                a - 0.232,
                a + 0.232,
                if detail == 2 { 9 } else { 4 },
                INSULATOR,
            );
            m.arc(3.059, 0.33, 0.68, 0.106, a - 0.218, a + 0.218, 4, BRONZE);
            let d = radial(a + 0.248);
            m.rod(d * 3.11 - Z * 0.809, d * 3.11 - Z * 0.929, 0.049, 6, BLUE);
            if detail == 2 {
                m.arc(3.13, 0.085, -0.953, 0.03, a - 0.145, a + 0.145, 5, STEEL);
                for t in [-0.173, 0.173] {
                    for r in [2.91, 3.262] {
                        let p = radial(a + t) * r;
                        m.rod(p - Z * 0.923, p - Z * 0.968, 0.051, 8, GRAPHITE);
                        m.rod(p - Z * 0.965, p - Z * 0.99, 0.032, 6, SILVER);
                    }
                }
                // Insulated jumpers carry heat from the front shield
                // around the pressure vessel into the rear manifold.
                for t in [-0.139, 0.139] {
                    let d = radial(a + t);
                    cable(
                        m,
                        d * 3.362 - Z * 0.933,
                        d * 3.272 + Z * 0.649,
                        d * 0.245,
                        0.025,
                        COPPER,
                        detail,
                    );
                }
            }
        }
        // An open rear spider exposes the rotor backs and wound copper
        // returns. Every other rib carries a high-current bus.
        let r = if i % 2 == 0 { 0.142 } else { 0.078 };
        joint(
            m,
            at(0.86, 0.618),
            at(2.84, 0.54),
            r,
            if i % 2 == 0 { STEEL } else { COPPER },
        );
        if i % 2 == 0 {
            m.block(at(2.648, 0.544), v(0.423, 0.432, 0.323), q, PALE);
            if detail == 2 {
                let p = at(2.624, 0.753);
                m.rod(p - Z * 0.093, p, 0.115, 8, BLACK);
                m.rod(p, p + Z * 0.061, 0.073, 6, SILVER);
                for sign in [-1., 1.] {
                    let t = Z.cross(radial(a)) * sign;
                    cable(
                        m,
                        at(0.93, 0.68) + t * 0.11,
                        at(2.67, 0.69) + t * 0.128,
                        t * 0.21 + Z * 0.34,
                        0.045,
                        GOLD,
                        detail,
                    );
                }
            }
        }
    }
    if detail == 2 {
        for i in 0..4 {
            m.torus(
                Z * (0.215 - i as f32 * 0.147),
                3.536,
                0.046,
                108,
                6,
                if i % 2 == 0 { COPPER } else { BRONZE },
            );
        }
        m.torus(Z * 0.738, 2.888, 0.045, 108, 6, GOLD);
        m.torus(Z * 0.731, 3.31, 0.036, 108, 6, TITANIUM);
        for i in 0..48 {
            let a = i as f32 * TAU / 48.;
            let p = radial(a + 0.036) * 3.54;
            m.block(p, v(0.116, 0.072, 0.872), Quat::axis(Z, a + 0.036), STEEL);
        }
    }
}

fn yoke(m: &mut Mesh, s: f32, detail: u8) {
    m.cuboid(X * (s * 3.351), v(0.761, 1.381, 1.386), GRAPHITE);
    for face in [-1., 1.] {
        m.cuboid(
            v(s * 3.429, 0., face * 0.724),
            v(0.905, 0.993, 0.177),
            BLACK,
        );
        for sign in [-1., 1.] {
            m.cuboid(
                v(s * 3.582, sign * 0.564, face * 0.551),
                v(0.83, 0.218, 0.32),
                NICKEL,
            );
            if detail == 2 {
                let p = v(s * 3.736, sign * 0.544, face * 0.684);
                m.rod(p, p + Z * (face * 0.12), 0.091, 8, GRAPHITE);
                m.rod(
                    p + Z * (face * 0.115),
                    p + Z * (face * 0.142),
                    0.055,
                    6,
                    SILVER,
                );
            }
        }
        for i in -1..=1 {
            let y = i as f32 * 0.212;
            let a = v(3.044 * s, y, face * 0.798);
            let b = v(3.795 * s, y, face * 0.731);
            cable(
                m,
                a,
                b,
                Z * (face * 0.169),
                0.058,
                if i == 0 { GOLD } else { COPPER },
                detail,
            );
        }
    }
}

/// Build a stationary receiver at the origin with its aperture facing −Z
/// and truss attachments along ±X. Detail levels match [`span`].
pub(super) fn relay(detail: u8) -> Mesh {
    let mut m = Mesh::default();
    if detail == 0 {
        distant_receiver(&mut m);
    } else {
        aperture(&mut m, detail);
        rotors(&mut m, detail);
        housing(&mut m, detail);
        for s in [-1., 1.] {
            yoke(&mut m, s, detail)
        }
    }
    m
}

#[test]
fn distant_windows_merge_runs_but_keep_dark_compartments() {
    let pitch = 0.125;
    let f = Frame::new(-HALF, 0., 0.);
    for (lights, runs) in [(0, 0), (0xffff, 1), (0x8001, 2), (0x5555, 8), (0xf003, 2)] {
        let mut m = Mesh::default();
        glazing(&mut m, f, Z, pitch, lights, HAB);
        assert_eq!(m.verts.len(), runs * 4);
        for k in 0..16 {
            let x = (k as f32 - 7.5) * pitch;
            let lit = m
                .verts
                .chunks_exact(4)
                .any(|q| q[0].p.x < x && x < q[1].p.x);
            assert_eq!(lit, lights & (1 << k) != 0);
        }
    }
}
