//! A repeating bay of bifacial collectors and its stationary receiver.
//! Coordinates along the spine are arc lengths measured from midspan.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const RADIUS: f32 = 120.;
const HALF: f32 = RADIUS * TAU / 96.;
const INSULATOR: Finish = Finish(v(0.843, 0.804, 0.672), 1.);
const PALE: Finish = Finish(v(0.552, 0.59, 0.61), 1.);
const NICKEL: Finish = Finish(v(0.431, 0.465, 0.49), 2.);
const STEEL: Finish = Finish(v(0.231, 0.266, 0.302), 2.);
const BLUE: Finish = Finish(v(0.126, 0.746, 1.), 3.);
const PILOT: Finish = Finish(v(0.63, 0.93, 1.), 3.);
const AMBER: Finish = Finish(v(1., 0.31, 0.062), 3.);
const BLACK: Finish = Finish(v(0.038, 0.046, 0.064), 5.);
const GOLD: Finish = Finish(v(0.877, 0.588, 0.224), 10.);
const COPPER: Finish = Finish(v(0.764, 0.344, 0.145), 10.);
const BRONZE: Finish = Finish(v(0.419, 0.231, 0.114), 10.);
const SILVER: Finish = Finish(v(0.782, 0.814, 0.839), 11.);
const TITANIUM: Finish = Finish(v(0.342, 0.405, 0.446), 11.);
const GRAPHITE: Finish = Finish(v(0.11, 0.138, 0.173), 13.);
const RED: Finish = Finish(v(0.784, 0.219, 0.071), 13.);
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
    if detail == 0 {
        m.tube(a, b, r, r * 0.72, 4, false, GOLD);
        return;
    }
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
        // Even in the distant mesh the bus and its two trusses stand
        // clear of the glass, catching light on their reverse faces.
        for s in [-1., 1.] {
            for t in [-1., 1.] {
                let a = f.at(x + s * 0.243, y + t * 0.273, 0.267);
                let b = f.at(s * (w - 0.207), t * (h - 0.67), 0.157);
                let coat = if t == k { SILVER } else { GOLD };
                m.tube(
                    a,
                    b,
                    0.091,
                    0.053,
                    if detail == 0 { 4 } else { 6 },
                    false,
                    coat,
                );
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
        if detail > 0 {
            f.block(m, marker, v(0.175, 0.994, 0.321), GRAPHITE);
        }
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
            v(0.084, 0.197, 0.391)
        } else if self.outer == self.wing {
            v(0.101, 0.238, 0.451)
        } else {
            v(0.112, 0.206, 0.406)
        };
        for side in [-1., 1.] {
            let rim: &[(f32, f32, Finish)] = if detail == 0 {
                &[(0.144, 0.124, SILVER)]
            } else {
                &[
                    (0., 0.068, GRAPHITE),
                    (0.023, 0.099, SILVER),
                    (0.082, 0.099, NICKEL),
                    (0.094, 0.082, STEEL),
                    (0.114, 0.082, BLACK),
                ]
            };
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
            if detail == 0 {
                continue;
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
        self.service(m, detail);
        if detail == 0 {
            return;
        }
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
    if detail == 0 {
        mid.block(m, Z * -0.035, v(8.42, 0.84, 0.78), GRAPHITE);
        for side in [-1., 1.] {
            mid.block(m, Z * (0.39 * side - 0.035), v(6.7, 0.067, 0.034), BLUE);
        }
        return;
    }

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
    if detail == 0 {
        return;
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
        v(0.362, 0.191, 0.379),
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
        let axle_steps = if detail == 0 { 2 } else { 4 };
        for i in 0..axle_steps {
            let dx = 7.14 * side / axle_steps as f32;
            let a = station(dx * i as f32, hinge_y, 0.);
            let b = station(dx * (i + 1) as f32, hinge_y, 0.);
            joint(m, a, b, 0.101, GOLD);
        }
        if detail == 0 {
            continue;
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

/// Vary the wing silhouette while keeping the same truss and mounts as [`span`].
/// Layout 0 has stepped tips, 1 extends the outer wings and 2 staggers their
/// lengths diagonally. Layout indices wrap modulo three.
pub(super) fn variant(detail: u8, layout: u8) -> Mesh {
    let mut m = Mesh::default();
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

fn distant_receiver(m: &mut Mesh) {
    // Keep the bright aperture, dark vanes and ceramic outer band resolvable
    // even when an entire transfer station occupies a handful of pixels.
    m.rod(Z * -0.43, Z * 0.52, 3.54, 16, GRAPHITE);
    flange(m, (0.68, -1.11), (1.72, -0.65), -1., 16, NICKEL);
    flange(m, (1.8, -0.63), (2.58, -0.84), -1., 16, COPPER);
    flange(m, (1.14, 0.65), (2.96, 0.53), 1., 16, COPPER);
    flange(m, (0.28, 0.986), (1.2, 0.68), 1., 12, NICKEL);
    for i in 0..12 {
        let a = i as f32 * TAU / 12.;
        let d = radial(a);
        let t = Z.cross(d);
        let inner = d * 0.68 + Z * 0.927;
        let outer = d * 3.12 + Z * 0.702;
        m.panel(
            [
                inner - t * 0.092,
                outer - t * 0.154,
                outer + t * 0.154,
                inner + t * 0.092,
            ],
            if i % 2 == 0 { INSULATOR } else { GOLD },
        );
        for side in [-1., 1.] {
            let p = radial(a - 0.225 * side);
            let q = radial(a + 0.225 * side);
            let rim = |r, z| Z * (z * side) + r;
            m.panel(
                [
                    rim(p * 2.85, 0.872),
                    rim(p * 3.41, 0.68),
                    rim(q * 3.41, 0.68),
                    rim(q * 2.85, 0.872),
                ],
                if side < 0. { INSULATOR } else { NICKEL },
            );
        }
        if i % 2 == 0 {
            let p = d * 2.971 + Z * 0.89;
            m.panel(
                [
                    p - d * 0.08 - t * 0.193,
                    p + d * 0.08 - t * 0.193,
                    p + d * 0.08 + t * 0.193,
                    p - d * 0.08 + t * 0.193,
                ],
                BLUE,
            );
        }
    }
    disc(m, 0.7, -1.43, -1., 12, OPTIC);
    disc(m, 0.135, -1.45, -1., 8, ARC);
    disc(m, 0.31, 1., 1., 8, BLUE);
    for s in [-1., 1.] {
        m.cuboid(X * (s * 3.55), v(0.79, 1.15, 1.13), STEEL);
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
