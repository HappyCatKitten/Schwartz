//! Hand-drawn shop signs in local metres. The enamel and neon are shallow
//! plates on a common steel cabinet, so every installation takes one draw.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const CYAN: Finish = Finish(v(0.03, 0.864, 1.), 3.);
const PINK: Finish = Finish(v(1., 0.049, 0.515), 3.);
const ORANGE: Finish = Finish(v(1., 0.39, 0.025), 3.);
const RED: Finish = Finish(v(1., 0.06, 0.025), 3.);
const GOLD: Finish = Finish(v(1., 0.69, 0.13), 3.);
const IVORY: Finish = Finish(v(1., 0.89, 0.707), 3.);
const LILAC: Finish = Finish(v(0.485, 0.244, 1.), 3.);
const NAVY: Finish = Finish(v(0.034, 0.048, 0.095), 5.);
const OFF: Finish = Finish(v(0.105, 0.15, 0.19), 5.);
const METAL: Finish = Finish(v(0.174, 0.22, 0.286), 2.);
type Point = (f32, f32);

fn dim(f: Finish, intensity: f32) -> Finish {
    Finish(f.0 * intensity, f.1)
}

// All lettering is front-facing. Draw each ink on a separate physical plane
// to keep similar colours stable at long range and at grazing angles.
struct Plate(Mesh);
impl Plate {
    fn face(&mut self, z: f32, ink: Finish, p: &[Point]) {
        let start = self.0.verts.len() as u32;
        for &(x, y) in p {
            self.0.vertex(v(x, y, z), Z, [x, y], ink);
        }
        let (x, y) = p[0];
        for i in 1..p.len() - 1 {
            let (ax, ay) = p[i];
            let (bx, by) = p[i + 1];
            let j = start + i as u32;
            let turn = (ax - x) * (by - y) - (ay - y) * (bx - x);
            if turn > 0. {
                self.0.tri(start, j, j + 1)
            } else if turn < 0. {
                self.0.tri(start, j + 1, j)
            }
        }
    }

    fn rect(&mut self, z: f32, ink: Finish, center: Point, w: f32, h: f32) {
        let (x, y) = center;
        let (a, b) = (w * 0.5, h * 0.5);
        self.face(
            z,
            ink,
            &[
                (x - a, y - b),
                (x + a, y - b),
                (x + a, y + b),
                (x - a, y + b),
            ],
        );
    }

    // Shared, bevel-limited mitres. Intersections between strokes use one ink.
    fn stroke(&mut self, z: f32, ink: Finish, w: f32, p: &[Point]) {
        let mut prev = (ZERO, ZERO);
        let point = |i: usize| v(p[i].0, p[i].1, z);
        let last = p.len() - 1;
        let closed = p[0] == p[last];
        for i in 0..=last {
            let c = point(i);
            let before = if i == 0 && closed {
                last - 1
            } else {
                i.saturating_sub(1)
            };
            let after = if i == last && closed {
                1
            } else {
                (i + 1).min(last)
            };
            let a = Z.cross(c - point(before)).norm();
            let b = Z.cross(point(after) - c).norm();
            let m = (a + b).norm();
            let offset = m * (w * 0.5 / m.dot(a).max(m.dot(b)).max(0.62));
            let next = (c - offset, c + offset);
            if i > 0 {
                let (u, t) = prev;
                let (q, r) = next;
                self.face(z, ink, &[(u.x, u.y), (q.x, q.y), (r.x, r.y), (t.x, t.y)]);
            }
            prev = next;
        }
    }

    fn disc(&mut self, z: f32, ink: Finish, (x, y): Point, r: f32) {
        let n = if r < 0.14 { 10 } else { 32 };
        let perimeter: Vec<Point> = (0..n)
            .map(|i| {
                let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
                (x + c * r, y + s * r)
            })
            .collect();
        self.face(z, ink, &perimeter);
    }

    fn star(&mut self, ink: Finish, (x, y): Point, r: f32) {
        self.face(
            0.154,
            ink,
            &[(x - r, y), (x, y + r * 0.25), (x + r, y), (x, y - r * 0.25)],
        );
        self.face(
            0.154,
            ink,
            &[
                (x, y - r * 1.5),
                (x - r * 0.21, y),
                (x, y + r * 1.5),
                (x + r * 0.21, y),
            ],
        );
    }

    // Stencil coordinates span 0..6 in each dimension. Interrupt a stroke
    // with a pen lift to keep the cutout corners and diagonal crossbars crisp.
    fn glyph(&mut self, letter: char, (x, y): Point, size: Point, width: f32, ink: Finish) {
        let paths: &[(i8, i8)] = match letter {
            'A' => &[
                (0, 0),
                (0, 4),
                (2, 6),
                (4, 6),
                (6, 4),
                (6, 0),
                UP,
                (0, 2),
                (6, 2),
            ],
            'B' => &[
                (0, 3),
                (5, 3),
                (6, 4),
                (6, 5),
                (5, 6),
                (0, 6),
                (0, 0),
                (5, 0),
                (6, 1),
                (6, 2),
                (5, 3),
            ],
            'C' => &[(6, 6), (1, 6), (0, 5), (0, 1), (1, 0), (6, 0)],
            'D' => &[(0, 0), (0, 6), (4, 6), (6, 4), (6, 2), (4, 0), (0, 0)],
            'E' => &[(6, 6), (0, 6), (0, 0), (6, 0), UP, (0, 3), (5, 3)],
            'F' => &[(0, 0), (0, 6), (6, 6), UP, (0, 3), (5, 3)],
            'H' => &[(0, 6), (0, 0), UP, (6, 6), (6, 0), UP, (0, 3), (6, 3)],
            'I' => &[(3, 6), (3, 0), UP, (0, 6), (6, 6), UP, (0, 0), (6, 0)],
            'K' => &[(0, 6), (0, 0), UP, (6, 6), (0, 3), UP, (2, 4), (6, 0)],
            'L' => &[(0, 6), (0, 0), (6, 0)],
            'N' => &[(0, 0), (0, 6), (6, 0), (6, 6)],
            'O' | '0' => &[
                (0, 5),
                (1, 6),
                (5, 6),
                (6, 5),
                (6, 1),
                (5, 0),
                (1, 0),
                (0, 1),
                (0, 5),
            ],
            'P' => &[(0, 0), (0, 6), (5, 6), (6, 5), (6, 4), (5, 3), (0, 3)],
            'R' => &[
                (0, 0),
                (0, 6),
                (5, 6),
                (6, 5),
                (6, 4),
                (5, 3),
                (0, 3),
                UP,
                (3, 3),
                (6, 0),
            ],
            'S' => &[
                (6, 6),
                (1, 6),
                (0, 5),
                (0, 4),
                (1, 3),
                (5, 3),
                (6, 2),
                (6, 1),
                (5, 0),
                (0, 0),
            ],
            'T' => &[(0, 6), (6, 6), UP, (3, 6), (3, 0)],
            'U' => &[(0, 6), (0, 1), (1, 0), (5, 0), (6, 1), (6, 6)],
            'V' => &[(0, 6), (3, 0), (6, 6)],
            'X' => &[(0, 6), (6, 0), UP, (0, 0), (6, 6)],
            '7' => &[(0, 6), (6, 6), (2, 0)],
            'ネ' => &[
                (2, 6),
                (4, 5),
                UP,
                (0, 4),
                (5, 4),
                (3, 2),
                (0, 1),
                UP,
                (3, 2),
                (3, 0),
                UP,
                (4, 2),
                (6, 1),
            ],
            'オ' => &[
                (0, 4),
                (6, 4),
                UP,
                (4, 6),
                (4, 0),
                (3, 0),
                UP,
                (4, 4),
                (2, 2),
                (0, 1),
            ],
            'ン' => &[(0, 5), (2, 4), UP, (0, 0), (3, 1), (5, 3), (6, 5)],
            'ラ' => &[(1, 6), (5, 6), UP, (0, 4), (6, 4), (5, 2), (3, 0), (2, 0)],
            'ー' => &[(3, 6), (3, 0)],
            'メ' => &[(1, 5), (6, 1), UP, (5, 6), (4, 4), (2, 1), (0, 0)],
            _ => unreachable!(),
        };
        for part in paths.split(|&k| k == UP) {
            let points: Vec<Point> = part
                .iter()
                .map(|&(i, j)| {
                    (
                        x + (i as f32 - 3.) * size.0 / 6.,
                        y + (j as f32 - 3.) * size.1 / 6.,
                    )
                })
                .collect();
            self.stroke(0.15, ink, width, &points);
        }
    }

    fn word(&mut self, text: &str, y: f32, w: f32, h: f32, ink: Finish) {
        let pitch = w / text.len() as f32;
        for (i, c) in text.chars().enumerate() {
            self.glyph(
                c,
                (-w * 0.5 + (i as f32 + 0.5) * pitch, y),
                (pitch * 0.66, h),
                h.min(pitch) * 0.19,
                ink,
            );
        }
    }

    fn frame(&mut self, accent: Finish, variant: usize) {
        self.0.cuboid(v(0., 0., -0.061), v(2.4, 6., 0.228), NAVY);
        // Uneven dark ceramic tiles, with raised steel trim around the edges.
        for i in 0..20 {
            let tone = if (i + variant) % 3 == 1 {
                OFF
            } else {
                Finish(v(0.082, 0.122, 0.16), 5.)
            };
            self.rect(
                0.059,
                tone,
                ((i % 2) as f32 * 1.1 - 0.55, (i / 2) as f32 * 0.576 - 2.592),
                1.088,
                0.563,
            );
        }
        for d in [-1., 1.] {
            self.0
                .cuboid(v(1.151 * d, 0., 0.100), v(0.098, 6., 0.122), METAL);
            self.0
                .cuboid(v(0., 2.94 * d, 0.097), v(2.2, 0.12, 0.088), METAL);
            for j in 0..7 {
                let y = (j as f32 - 3.) * 0.8;
                let lamp = if (j + variant) % 5 == 3 {
                    NAVY
                } else {
                    dim(accent, 0.65)
                };
                self.rect(0.175, lamp, (1.18 * d, y), 0.027, 0.61);
                self.rect(0.165, OFF, (1.131 * d, y), 0.042, 0.76);
            }
            for i in 0..5 {
                let x = (i as f32 - 2.) * 0.182;
                self.rect(0.146, NAVY, (x, d * 2.94), 0.115, 0.046);
            }
            for y in [-2.93, 2.93] {
                self.rect(0.148, OFF, (0.974 * d, y), 0.228, 0.065);
                self.rect(0.159, IVORY, (0.89 * d, y), 0.041, 0.039);
            }
        }
    }
}

const UP: (i8, i8) = (-1, -1);

// A spotted carp rising through the sun. Cross-sections follow a curving
// spine, widening at the gills and tapering into two long tail fins.
fn koi(m: &mut Plate) {
    let center = (-0.09, 1.58);
    m.disc(0.08, RED, center, 0.944);
    for j in 0..7 {
        let y = 2.15 - 0.216 * j as f32;
        m.rect(0.088, NAVY, (0., y), 2., 0.018 + 0.016 * j as f32);
    }
    for (x, y, r) in [
        (-0.59, -0.76, 0.326),
        (0.64, 0.02, 0.254),
        (-0.84, 0.18, 0.104),
        (0.21, -1.37, 0.146),
    ] {
        m.disc(0.09, CYAN, (x, y), r);
        m.disc(0.099, NAVY, (x, y), r * 0.81);
    }
    let body = [
        ((0.40, 2.19), (0.62, 2.11)),
        ((0.05, 2.03), (0.608, 1.83)),
        ((-0.21, 1.707), (0.485, 1.52)),
        ((-0.438, 1.26), (0.27, 1.21)),
        ((-0.474, 0.91), (0.232, 0.922)),
        ((-0.35, 0.55), (0.326, 0.624)),
        ((-0.145, 0.28), (0.44, 0.384)),
        ((0.143, 0.007), (0.542, 0.144)),
        ((0.319, -0.27), (0.564, -0.245)),
        ((0.276, -0.54), (0.422, -0.576)),
        ((0.074, -0.79), (0.207, -0.906)),
    ];
    // Dark outline and split fins shield the ivory body against the red sky.
    for side in 0..2 {
        let edge: Vec<Point> = body
            .iter()
            .map(|&(l, r)| if side == 0 { l } else { r })
            .collect();
        m.stroke(0.102, NAVY, 0.13, &edge);
    }
    m.face(
        0.109,
        IVORY,
        &[
            (-0.21, 1.23),
            (-0.73, 0.91),
            (-0.876, 0.533),
            (-0.817, 0.412),
            (-0.44, 0.535),
            (-0.13, 0.77),
        ],
    );
    m.face(
        0.109,
        IVORY,
        &[
            (0.135, 1.148),
            (0.6, 0.993),
            (0.928, 0.62),
            (0.546, 0.61),
            (0.088, 0.811),
        ],
    );
    m.face(
        0.109,
        IVORY,
        &[
            (0.382, -0.53),
            (0.068, -0.733),
            (-0.32, -0.96),
            (-0.708, -1.545),
            (-0.225, -1.314),
            (0.133, -0.983),
        ],
    );
    m.face(
        0.109,
        IVORY,
        &[
            (0.187, -0.756),
            (0.099, -0.882),
            (0.101, -1.14),
            (0.316, -1.502),
            (0.394, -1.092),
        ],
    );
    for (i, pair) in body.windows(2).enumerate() {
        let ink = match i {
            3 | 4 | 7 => ORANGE,
            _ => IVORY,
        };
        m.face(0.115, ink, &[pair[0].0, pair[0].1, pair[1].1, pair[1].0]);
    }
    m.disc(0.13, RED, (0.335, 1.908), 0.133);
    m.disc(0.132, NAVY, (0.109, 1.819), 0.099);
    m.disc(0.144, CYAN, (0.127, 1.851), 0.034);
    m.face(
        0.138,
        RED,
        &[
            (-0.25, 1.067),
            (-0.14, 1.39),
            (0.072, 1.285),
            (0.139, 1.009),
            (-0.042, 0.907),
        ],
    );
    m.face(
        0.138,
        ORANGE,
        &[
            (-0.12, 0.675),
            (0.11, 0.869),
            (0.294, 0.524),
            (0.166, 0.365),
        ],
    );
    m.stroke(
        0.145,
        IVORY,
        0.041,
        &[(0.46, 2.16), (0.457, 2.408), (0.302, 2.57), (0.135, 2.576)],
    );
    m.stroke(
        0.145,
        IVORY,
        0.041,
        &[(0.531, 2.157), (0.75, 2.231), (0.934, 2.162), (0.97, 2.)],
    );
    m.stroke(
        0.144,
        NAVY,
        0.045,
        &[(-0.252, 1.04), (-0.54, 0.777), (-0.787, 0.51)],
    );
    m.stroke(
        0.144,
        NAVY,
        0.045,
        &[(0.235, 1.044), (0.545, 0.83), (0.78, 0.672)],
    );
    m.stroke(
        0.144,
        RED,
        0.06,
        &[(0.176, -0.83), (-0.258, -1.126), (-0.554, -1.388)],
    );
    m.star(CYAN, (-0.861, 2.451), 0.151);
    m.star(IVORY, (0.674, -1.111), 0.144);
    m.word("KOI", -2.107, 1.87, 0.537, CYAN);
    for d in [-1., 1.] {
        m.rect(0.11, RED, (d * 0.54, -2.62), 0.732, 0.064)
    }
    m.disc(0.11, IVORY, (0., -2.62), 0.078);
}

fn neon(m: &mut Plate) {
    for (i, letter) in "ネオン".chars().enumerate() {
        m.glyph(
            letter,
            (0., 1.61 - i as f32 * 1.516),
            (1.322, 1.064),
            0.205,
            PINK,
        );
    }
    for d in [-1., 1.] {
        m.stroke(
            0.099,
            CYAN,
            0.068,
            &[(d * 0.625, 2.574), (d * 0.94, 2.574), (d * 0.94, 1.747)],
        );
        m.stroke(
            0.099,
            CYAN,
            0.068,
            &[(d * 0.931, -1.478), (d * 0.931, -2.673), (d * 0.59, -2.673)],
        );
        for j in 0..6 {
            let ink = if j == 3 && d < 0. {
                OFF
            } else {
                dim(PINK, 0.73)
            };
            m.rect(
                0.113,
                ink,
                (d * 0.966, 1.199 - 0.401 * j as f32),
                0.041,
                0.235,
            );
        }
    }
    m.star(IVORY, (0., 2.55), 0.187);
    m.word("NEON", -2.386, 1.564, 0.247, IVORY);
}

fn pit(m: &mut Plate) {
    m.word("07", 1.745, 2.03, 1.285, CYAN);
    m.rect(0.115, ORANGE, (0., 0.73), 1.904, 0.118);
    for k in 0..3 {
        let y = 0.36 - 0.683 * k as f32;
        let ink = [dim(CYAN, 0.42), dim(CYAN, 0.73), IVORY][k];
        m.stroke(
            0.129,
            ink,
            0.285,
            &[(-0.872, y), (0., y - 0.482), (0.872, y)],
        );
    }
    m.word("PIT", -2.121, 1.952, 0.579, ORANGE);
    for i in 0..11 {
        let x = (i as f32 - 5.) * 0.171;
        let ink = if i == 2 || i == 10 { OFF } else { CYAN };
        for d in [-1., 1.] {
            m.rect(0.12, ink, (x, d * 2.666), 0.123, 0.094)
        }
    }
}

fn rush(m: &mut Plate) {
    for (j, letter) in "RUSH".chars().enumerate() {
        m.glyph(
            letter,
            (-0.03, 1.564 - j as f32 * 1.243),
            (0.964, 0.841),
            0.228,
            ORANGE,
        );
    }
    for d in [-1., 1.] {
        m.rect(0.094, dim(RED, 0.78), (d * 0.958, -0.071), 0.058, 5.08);
        for i in 0..5 {
            let y = 1.658 - 0.878 * i as f32;
            m.rect(
                0.094,
                if i == 1 && d > 0. { OFF } else { IVORY },
                (d * 0.802, y),
                0.033,
                0.531,
            );
        }
    }
    for i in 0..5 {
        let x = (i as f32 - 2.) * 0.307;
        m.stroke(
            0.139,
            if i == 2 { ORANGE } else { IVORY },
            0.178,
            &[(x - 0.13, 2.279), (x + 0.13, 2.685)],
        );
    }
}

fn fox(m: &mut Plate) {
    // Paper fox mask cut from two mirrored sheets, sitting in an arcade halo.
    m.disc(0.08, dim(PINK, 0.74), (0., 0.985), 1.004);
    m.disc(0.094, NAVY, (0., 0.985), 0.907);
    for d in [-1., 1.] {
        let mask = |m: &mut Plate, z, ink, outline: &[Point]| {
            let p: Vec<Point> = outline.iter().map(|&(x, y)| (d * x, y)).collect();
            m.face(z, ink, &p)
        };
        mask(
            m,
            0.107,
            CYAN,
            &[
                (0.391, 1.485),
                (0.886, 2.526),
                (0.925, 1.582),
                (0.805, 0.887),
            ],
        );
        mask(
            m,
            0.12,
            NAVY,
            &[(0.534, 1.499), (0.81, 2.226), (0.735, 1.124)],
        );
        mask(
            m,
            0.115,
            CYAN,
            &[
                (0., 1.414),
                (0.398, 1.554),
                (0.838, 1.187),
                (0.97, 0.364),
                (0.674, 0.185),
                (0.121, -0.46),
                (0., -0.45),
            ],
        );
        mask(
            m,
            0.128,
            NAVY,
            &[
                (0.124, 0.703),
                (0.82, 1.096),
                (0.733, 0.464),
                (0.227, 0.328),
            ],
        );
        mask(
            m,
            0.136,
            PINK,
            &[
                (0.214, 0.605),
                (0.689, 0.883),
                (0.546, 0.574),
                (0.327, 0.505),
            ],
        );
        mask(
            m,
            0.136,
            NAVY,
            &[(0.465, 0.246), (0.945, 0.472), (0.963, 0.316)],
        );
        mask(
            m,
            0.134,
            NAVY,
            &[(0.289, 0.166), (0.622, 0.086), (0.188, -0.245)],
        );
        mask(
            m,
            0.136,
            NAVY,
            &[(0., 0.081), (0.207, -0.026), (0., -0.236)],
        );
        m.stroke(
            0.102,
            PINK,
            0.065,
            &[
                (d * 0.972, -0.086),
                (d * 0.972, -0.44),
                (d * 0.714, -0.686),
                (d * 0.349, -0.686),
            ],
        );
    }
    m.face(
        0.137,
        NAVY,
        &[(0., 1.383), (0.169, 1.062), (0., 0.746), (-0.169, 1.062)],
    );
    m.star(IVORY, (0., 1.098), 0.121);
    m.star(PINK, (0., 2.363), 0.201);
    m.word("FOX", -1.336, 2., 0.689, PINK);
    m.word("ARCADE", -2.093, 1.888, 0.237, IVORY);
    for i in 0..7 {
        let ink = if i == 3 { PINK } else { CYAN };
        m.rect(0.142, ink, ((i as f32 - 3.) * 0.258, -2.576), 0.192, 0.076);
    }
}

fn ramen(m: &mut Plate) {
    m.rect(0.083, dim(RED, 0.39), (0., -0.615), 1.886, 4.295);
    for d in [-1., 1.] {
        m.rect(0.125, RED, (d * 0.9, -0.606), 0.084, 4.271);
        for j in 0..10 {
            let ink = if j == 3 && d > 0. { OFF } else { GOLD };
            m.rect(
                0.128,
                ink,
                (d * 0.737, 1.282 - j as f32 * 0.418),
                0.038,
                0.148,
            );
        }
    }
    for (j, c) in "ラーメン".chars().enumerate() {
        m.glyph(
            c,
            (0., 0.84 - 0.976 * j as f32),
            (0.964, 0.636),
            0.156,
            IVORY,
        );
    }
    m.face(
        0.104,
        RED,
        &[
            (-0.817, 2.047),
            (0.817, 2.047),
            (0.55, 1.789),
            (0.303, 1.669),
            (-0.303, 1.669),
            (-0.55, 1.789),
        ],
    );
    m.rect(0.12, IVORY, (0., 2.09), 1.694, 0.074);
    m.stroke(0.111, GOLD, 0.062, &[(0.182, 2.098), (0.806, 2.733)]);
    m.stroke(0.111, GOLD, 0.062, &[(0.344, 2.098), (0.96, 2.68)]);
    for j in 0..3 {
        let x = -0.465 + j as f32 * 0.216;
        m.stroke(
            0.122,
            IVORY,
            0.059,
            &[(x, 2.205), (x + 0.074, 2.357), (x, 2.51), (x + 0.057, 2.68)],
        );
    }
}

fn orbit(m: &mut Plate) {
    for (x, y, r) in [
        (-0.738, 2.32, 0.128),
        (0.453, 2.561, 0.065),
        (0.861, -0.124, 0.082),
        (-0.773, -0.591, 0.09),
        (0.31, -0.597, 0.146),
    ] {
        m.star(IVORY, (x, y), r);
    }
    let ring = |m: &mut Plate, z, ink: Finish, w, offset: f32, trim: f32| {
        let p: Vec<Point> = (0..=17)
            .map(|i| {
                let (s, c) = ((PI - 2. * trim) * i as f32 / 17. + offset + trim).sin_cos();
                (c * 0.996 - s * 0.105, 0.983 + c * 0.562 + s * 0.235)
            })
            .collect();
        m.stroke(z, ink, w, &p);
    };
    ring(m, 0.082, ORANGE, 0.123, 0., 0.);
    m.disc(0.091, LILAC, (0., 0.983), 0.811);
    for j in 0..7 {
        let y = 1.092 - j as f32 * 0.129;
        m.rect(0.107, NAVY, (0., y), 1.636, 0.017 + j as f32 * 0.012);
    }
    ring(m, 0.115, NAVY, 0.227, PI, 0.56);
    ring(m, 0.131, ORANGE, 0.109, PI, 0.);
    m.disc(0.138, CYAN, (-0.911, 0.271), 0.136);
    m.word("ORBIT", -1.291, 2.006, 0.563, CYAN);
    for d in [-1., 1.] {
        m.stroke(
            0.121,
            LILAC,
            0.056,
            &[(d * 0.94, -1.877), (d * 0.638, -1.877), (d * 0.104, -2.637)],
        );
        m.stroke(
            0.121,
            LILAC,
            0.056,
            &[(d * 0.94, -2.105), (d * 0.757, -2.105), (d * 0.37, -2.637)],
        );
        m.disc(0.127, ORANGE, (d * 0.896, -2.551), 0.1);
    }
    m.disc(0.116, IVORY, (0., -2.026), 0.164);
}

fn volt(m: &mut Plate) {
    for y in [-2.594, 2.594] {
        for j in 0..6 {
            let x = (j as f32 - 2.5) * 0.313;
            m.stroke(
                0.113,
                GOLD,
                0.159,
                &[(x - 0.111, y - 0.14), (x + 0.111, y + 0.14)],
            );
        }
    }
    m.disc(0.08, dim(CYAN, 0.76), (0., 0.611), 0.948);
    m.disc(0.091, NAVY, (0., 0.611), 0.814);
    m.stroke(
        0.104,
        NAVY,
        0.324,
        &[
            (0.292, 2.112),
            (-0.55, 0.508),
            (0.502, 0.68),
            (-0.479, -1.01),
        ],
    );
    m.face(
        0.127,
        GOLD,
        &[
            (0.018, 2.189),
            (0.677, 2.189),
            (-0.189, 0.509),
            (-0.831, 0.232),
        ],
    );
    m.face(
        0.127,
        GOLD,
        &[
            (-0.831, 0.232),
            (-0.582, 0.803),
            (0.858, 1.04),
            (0.444, 0.397),
        ],
    );
    m.face(
        0.127,
        GOLD,
        &[(0.858, 1.04), (0.047, 0.568), (-0.561, -1.167)],
    );
    m.word("VOLT", -1.805, 1.968, 0.541, CYAN);
}

/// Eight 2.4 by 6 metre cabinets. Mount the lit face toward local +Z.
pub fn sign(variant: usize) -> Mesh {
    let i = variant % 8;
    let mut m = Plate(Mesh::empty(688, 1296));
    m.frame([RED, PINK, CYAN, ORANGE, PINK, RED, LILAC, GOLD][i], i);
    [koi, neon, pit, rush, fox, ramen, orbit, volt][i](&mut m);
    m.0
}

#[test]
fn cabinet_bounds_and_light_direction() {
    for variant in 0..8 {
        let mesh = sign(variant);
        assert_eq!(mesh.bounds(), (ZERO, v(1.2, 3., 0.175)));
        let mut area = 0.;
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [u, v, w] = [a, b, c].map(|i| mesh.verts[i as usize]);
            if u.style == 3. {
                let twice = (v.p - u.p).cross(w.p - u.p);
                assert!(twice.z > 0. && u.n == Z, "variant {variant}");
                area += twice.z * 0.5;
            }
        }
        assert!(area > 1., "missing lit artwork on variant {variant}");
    }
}
