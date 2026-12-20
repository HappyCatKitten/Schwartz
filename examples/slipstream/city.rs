//! Night circuit. Geometry is modelled in metres. Shared tower, track,
//! storefront and transit meshes are instanced around a continuous loop.
use super::*;
use schwartz::scene::{kind::POINT, NO_SHADOW};

const BLACK: Finish = Finish(v(0.048, 0.058, 0.085), 5.);
const NAVY: Finish = Finish(v(0.115, 0.149, 0.202), 5.);
const TIN: Finish = Finish(v(0.208, 0.252, 0.294), 2.);
const PANEL: Finish = Finish(v(0.157, 0.175, 0.222), 5.);
const CYAN: Finish = Finish(v(0.021, 0.756, 1.), 3.);
const SKYBLUE: Finish = Finish(v(0.078, 0.42, 1.), 3.);
const PINK: Finish = Finish(v(1., 0.028, 0.378), 3.);
const MANGO: Finish = Finish(v(1., 0.428, 0.041), 3.);
const RED: Finish = Finish(v(1., 0.036, 0.023), 3.);
const WHITE: Finish = Finish(v(0.763, 0.904, 1.), 3.);
const GLOW: [Finish; 8] = [CYAN, PINK, MANGO, SKYBLUE, CYAN, RED, CYAN, PINK];

fn emit(c: Finish, f: f32) -> Finish {
    Finish(c.0 * f, 3.)
}
fn beam(m: &mut Mesh, from: V3, to: V3, r: f32, c: Finish) {
    m.rod(from, to, r, 5, c);
}

fn tower(i: usize) -> Mesh {
    // One facade faces the road in local +Z, side windows extend up
    // both short edges. Upper floors are cheaper, flat lit quads.
    let mut m = Mesh::default();
    let mut rng = Rng(0x74719 + i as u32 * 837);
    let primary = GLOW[i % GLOW.len()];
    let floors = 15 + 3 * (i % 4);
    let w = 4.08;
    let h = floors as f32 * 2.83;
    m.cuboid(v(0., h * 0.5, -4.), v(2. * w, h, 8.), NAVY);
    for side in [-1., 1.] {
        m.cuboid(v(side * 3.97, h * 0.5, 0.06), v(0.203, h, 0.37), TIN);
        if i.is_multiple_of(2) {
            m.cuboid(
                v(side * 3.919, h * 0.5, 0.264),
                v(0.067, h, 0.033),
                emit(primary, 0.7),
            );
        }
    }
    for j in 0..floors {
        let y = 1.36 + 2.83 * j as f32;
        let tint = if j % 3 == 1 {
            WHITE
        } else if i.is_multiple_of(3) {
            MANGO
        } else {
            CYAN
        };
        for k in 0..6 {
            for side in 0..3 {
                let center = -3.207 + 1.285 * k as f32;
                let at = |x, y, d| match side {
                    0 => v(center + x, y, d),
                    1 => v(w + d, y, -4. - x - center),
                    _ => v(-w - d, y, -4. + x + center),
                };
                let z = rng.unit();
                let color = if z > 0.61 {
                    emit(tint, 0.116 + z * z * 0.311)
                } else if z < 0.124 {
                    emit(primary, 0.37)
                } else {
                    BLACK
                };
                let pane = if k == 3 && side == 0 { 0.405 } else { 0.551 };
                let top = y + 0.889;
                let low = y - rng.range(0.138, 0.885);
                if z > 0.61 {
                    let a = at(-pane, low, 0.021);
                    let b = at(pane, low, 0.021);
                    m.panel([a, b, at(pane, top, 0.021), at(-pane, top, 0.021)], color);
                    m.panel(
                        [
                            at(-pane, top - 0.13, 0.033),
                            at(pane, top - 0.13, 0.033),
                            at(pane, top, 0.033),
                            at(-pane, top, 0.033),
                        ],
                        emit(tint, 0.737),
                    );
                } else {
                    m.panel(
                        [
                            at(-pane, low, 0.011),
                            at(pane, low, 0.011),
                            at(pane, top, 0.011),
                            at(-pane, top, 0.011),
                        ],
                        color,
                    );
                }
            }
        }
        m.cuboid(
            v(0., y - 1.159, 0.113),
            v(8., 0.135, 0.293),
            if j % 6 == 0 { PANEL } else { TIN },
        );
        if j % 6 == 1 {
            m.cuboid(
                v(0., y - 1.065, 0.217),
                v(7.5, 0.046, 0.066),
                emit(primary, 0.672),
            );
        }
    }
    if i % 3 == 1 {
        let x = if i.is_multiple_of(2) { -2.4 } else { 2.4 };
        m.cuboid(v(x, h * 0.601, 0.34), v(1.38, h * 0.785, 0.52), BLACK);
        for j in 0..5 {
            let height = h * (0.62 + j as f32 * 0.038);
            m.cuboid(
                v(x - 0.52 + j as f32 * 0.26, h * 0.2 + height * 0.5, 0.634),
                v(0.116, height, 0.112),
                emit(primary, 0.61),
            );
        }
    }
    m.cuboid(v(0., h, -4.), v(8.42, 0.51, 8.35), PANEL);
    m.cuboid(v(-1.3, h + 1.668, -4.), v(4.1, 3.54, 5.17), TIN);
    for x in [-2.7, 1.3] {
        let p = v(x, h + 6.6, -4.21);
        beam(&mut m, p - Y * 7.2, p, 0.106, TIN);
        beam(&mut m, p, p + Y * 0.206, 0.14, RED);
    }
    m
}
fn asphalt() -> Mesh {
    let mut m = Mesh::default();
    let len = TAU / SECTORS as f32;
    let at = |x, h, u| arc_point(R + x, u * len, h);
    for j in 0..12 {
        let a = j as f32 / 12.;
        let b = (j + 1) as f32 / 12.;
        let mut band =
            |x, z, y, f| m.panel([at(x, y, a), at(z, y, a), at(z, y, b), at(x, y, b)], f);
        band(-11.82, 11.82, -0.008, Finish(v(0.215, 0.25, 0.319), 0.));
        for s in [-1., 1.] {
            for x in [s * 6.92, s * 6.72] {
                band(
                    x - 0.047,
                    x + 0.047,
                    -0.002,
                    Finish(v(0.879, 0.507, 0.071), 0.),
                );
            }
            if j < 5 {
                let x = s * 2.451;
                band(x - 0.068, x + 0.068, -0.001, SNOW);
            }
            if j == 0 || j == 1 {
                let x = s * 5.48;
                band(x - 0.274, x + 0.274, 0., SNOW);
            }
            let x = s * 9.161;
            band(x - 1.93, x + 1.93, 0.139, PANEL);
        }
        for s in [-1., 1.] {
            let x = 7.231 * s;
            let f = if (j / 3) % 2 == 0 { PANEL } else { BLACK };
            let points = [
                at(x, -0.16, a),
                at(x, 0.14, a),
                at(x, 0.14, b),
                at(x, -0.16, b),
            ];
            m.panel(
                if s > 0. {
                    points
                } else {
                    [points[3], points[2], points[1], points[0]]
                },
                f,
            );
        }
    }
    m
}
fn wires(variant: usize) -> Mesh {
    let mut m = Mesh::default();
    let accent = GLOW[variant];
    let len = TAU / SECTORS as f32;
    let at = |x, h, u| arc_point(R + x, u * len, h);
    for s in [-1., 1.] {
        let x = 7.15 * s;
        for i in 0..6 {
            let u = i as f32 / 6.;
            let d = u + 0.166667;
            let col = if s > 0. { CYAN } else { PINK };
            beam(
                &mut m,
                at(x, 0.1, u),
                at(x, 0.1, d),
                0.012,
                emit(col, 0.675),
            );
            for j in 0..3 {
                let p = |k: f32| {
                    at(
                        s * (8.4 + j as f32 * 0.268),
                        6.17 + j as f32 * 0.28 - (PI * (k + 0.527).fract()).sin() * 0.49,
                        k,
                    )
                };
                beam(&mut m, p(u), p(d), 0.018, BLACK);
            }
            let rail = |y| (at(6.52, y, u), at(6.52, y, d));
            for (height, r, col) in [
                (7.21, 0.411, NAVY),
                (7.668, 0.096, TIN),
                (6.824, 0.052, emit(WHITE, 0.683)),
            ] {
                let (p, q) = rail(height);
                beam(&mut m, p, q, r, col);
            }
        }
        let foot = at(s * 7.77, 0.136, 0.473);
        let top = foot + Y * 6.29;
        beam(&mut m, foot, top, 0.113, TIN);
        beam(&mut m, foot, foot + Y * 0.81, 0.181, BLACK);
        let point = top - s * X * 3.59 + Y * 0.826;
        beam(&mut m, top - Y * 0.713, point, 0.092, BLACK);
        beam(&mut m, top, point, 0.128, TIN);
        beam(
            &mut m,
            point - X * (s * -0.21),
            point - X * (s * 1.396),
            0.125,
            STEEL,
        );
        beam(
            &mut m,
            point - Y * 0.098,
            point - Y * 0.098 - X * (s * 1.327),
            0.084,
            if s < 0. { accent } else { WHITE },
        );
        beam(
            &mut m,
            foot + Y * 0.831,
            foot + Y * 2.52,
            0.119,
            emit(accent, 0.337),
        );
    }
    let post = v(6.624, 0., 0.);
    m.cuboid(post + Y * 3.592, v(0.61, 7.23, 0.69), NAVY);
    for offset in [-1., 1.] {
        m.cuboid(
            post + Y * 7.25 + X * offset * 1.11,
            v(0.076, 0.11, 8.48),
            TIN,
        );
        m.cuboid(
            post + Y * 7.349 + X * offset * 1.135,
            v(0.045, 0.034, 8.48),
            emit(CYAN, 0.806),
        );
    }
    m.cuboid(post + Y * 7.04, v(2.28, 0.516, 8.59), NAVY);
    m
}
fn carriage() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(ZERO, v(2.48, 2.426, 8.499), NAVY);
    m.cuboid(Y * 1.188, v(2.121, 0.29, 8.52), STEEL);
    m.cuboid(-Y * 1.188, v(1.776, 0.41, 8.26), BLACK);
    for s in [-1., 1.] {
        m.cuboid(v(s * 1.24, 0.102, 0.), v(0.075, 1.35, 8.502), BLACK);
        for k in -3..=3 {
            let z = 1.173 * k as f32;
            m.cuboid(
                v(s * 1.289, 0.113, z),
                v(0.047, 0.934, 1.024),
                emit(MANGO, 0.652),
            );
            m.cuboid(v(s * 1.319, 0.197, z), v(0.041, 0.045, 1.087), TIN);
            m.cuboid(v(s * 1.309, 0.123, z + 0.279), v(0.036, 1.084, 0.039), TIN);
        }
        for y in [0.914, -0.746] {
            m.cuboid(
                v(s * 1.246, y, 0.),
                v(0.054, 0.064, 8.48),
                emit(CYAN, 0.717),
            );
        }
        m.cuboid(v(0., 0.079, s * 4.25), v(2.24, 0.931, 0.025), BLACK);
        for x in [-0.85, 0.85] {
            m.cuboid(
                v(x, -0.714, s * 4.26),
                v(0.33, 0.061, 0.07),
                if s > 0. { STOP_LIGHT } else { WHITE },
            );
        }
    }
    m
}
const STOP_LIGHT: Finish = RED;
fn add(l: &mut Level, kind: u32, p: V3, yaw: f32, size: V3, glow: f32) -> Result<(), String> {
    let mut a = Actor::new(kind, p);
    a.body = GHOST;
    a.rot = Y * yaw;
    a.size = size;
    a.mat = Surface {
        glow,
        ..mat(ONE, 0.43, 0.17)
    };
    a.range = 0.05;
    a.flags = NO_SHADOW;
    l.scene.spawn(a)?;
    Ok(())
}
fn lamp(l: &mut Level, p: V3, c: V3, energy: f32, range: f32) -> Result<(), String> {
    let mut a = Actor::new(POINT, p);
    a.mat = Surface {
        glow: energy,
        ..mat(c, 0.5, 0.)
    };
    a.body = GHOST;
    a.range = range;
    l.scene.spawn(a)?;
    Ok(())
}
pub(super) fn district(l: &mut Level) -> Result<(), String> {
    let mut rng = Rng(88174);
    l.scene.actors[0].mat = mat(v(1.04, 1.08, 1.14), 0.208, 0.61);
    l.scene.actors[1].mat = mat(v(0.071, 0.127, 0.173), 0.087, 0.23);
    l.scene.actors[2].mat.glow = 7.15;
    let load = |l: &mut Level, builder: fn(usize) -> Mesh| -> Result<Vec<u32>, String> {
        (0..8).map(|i| l.register(builder(i))).collect()
    };
    let signs = load(l, signs::sign)?;
    let blocks = load(l, tower)?;
    let shops = load(l, storefront::shop)?;
    let curbs = load(l, curb::detail)?;
    let fixtures = load(l, wires)?;
    let bus = l.register(carriage())?;
    let road = l.register(asphalt())?;
    // Headlamp spill moves with the four independent wheels and bodywork.
    for (i, (p, c, e, r)) in [
        (v(0., 0.081, -0.18), CYAN.0, 0.79, 1.69),
        (v(0.73, 0.41, -2.61), LED_COLOR, 3.8, 5.5),
        (v(-0.73, 0.41, -2.61), LED_COLOR, 3.8, 5.5),
        (v(0., 0.35, 2.732), RED.0, 2.3, 3.9),
    ]
    .into_iter()
    .enumerate()
    {
        lamp(l, p, c, 2. * e, r)?;
        let light = l.scene.actors.last_mut().unwrap();
        light.id = 49101 + i as u32;
        light.flags |= schwartz::scene::PRIORITY_LIGHT;
        if i > 0 {
            light.flags |= schwartz::scene::SPOT_LIGHT;
            light.rot = v(-9., if i == 3 { 180. } else { 0. }, 0.);
            light.size.x = if i == 3 { 80. } else { 58. };
        }
    }
    for i in 0..SECTORS {
        let deg = 360. * i as f32 / SECTORS as f32;
        let a = deg.to_radians();
        let k = (i * 3 + 2) % 8;
        let mut deck = Actor::new(road, arc_point(R, a, 0.));
        deck.body = GHOST;
        deck.rot = Y * deg;
        deck.mat = Surface {
            texture: LIMESTONE,
            ..mat(ONE, 0.462, 0.141)
        };
        l.scene.spawn(deck)?;
        add(l, fixtures[k], deck.pos, deg, ONE, 4.2)?;
        for (j, s) in [-1., 1.].into_iter().enumerate() {
            let bank = deg - 90. * s;
            let x = (5 * i + 5 * j) % 8;
            let offset = if s < 0. { 0.885 } else { 1.188 };
            let at = |r, y| arc_point(R + s * r, a, y);
            let density = v(offset, 1., 1.);
            let lane = i % 11 == 7;
            if !lane {
                add(l, shops[x], at(9.78, 0.), bank, density, 3.17)?;
                add(l, curbs[x], at(9.78, 0.), bank, density, 1.9)?;
                // Light the interior independently of the street. Tight
                // radii keep the soffit lamps from illuminating the road.
                let inside = [
                    v(1., 0.776, 0.457),
                    v(0.336, 0.576, 1.),
                    v(1., 0.67, 0.32),
                    v(1., 0.592, 0.261),
                    v(1., 0.81, 0.547),
                    v(0.902, 0.207, 1.),
                    v(0.361, 0.79, 1.),
                    v(1., 0.594, 0.697),
                ][x];
                lamp(l, at(10.47, 2.52), inside, 22., 4.7)?;
                lamp(l, at(8.67, 2.24), inside, 12., 3.91)?;
                let high = rng.range(0.3, 1.5);
                add(
                    l,
                    blocks[(x + 3) % 8],
                    at(10.43, 8.37),
                    bank,
                    v(offset * 1.028, high, 1.),
                    2.18,
                )?;
                let tag = (i * 7 + j * 3 + 4) % 8;
                let scale = if i % 3 == 0 { 1.154 } else { 0.725 };
                add(
                    l,
                    signs[tag],
                    at(8.50, 3.80 + 3. * scale + rng.range(0., 1.07)),
                    bank - 23. * s,
                    ONE * scale,
                    3.846,
                )?;
                if i.is_multiple_of(2) {
                    add(
                        l,
                        signs[(tag + 5) % 8],
                        at(9.407, 14.4),
                        bank,
                        ONE * 1.834,
                        3.31,
                    )?;
                }
            }
            let glow = if s > 0. {
                v(0.201, 0.621, 1.)
            } else if i >= SECTORS / 2 {
                v(0.06, 0.53, 1.)
            } else {
                GLOW[(i * 3 + j * 5) % 8].0
            };
            lamp(l, at(5.75, 2.75), glow, 66., 10.)?;
            lamp(
                l,
                at(2.706, 6.169),
                if s < 0. {
                    GLOW[k].0
                } else {
                    v(0.783, 0.904, 1.)
                },
                164.,
                14.,
            )?;
        }
        if i % 16 < 5 {
            add(l, bus, arc_point(R + 6.622, a, 8.991), deg, ONE, 2.06)?;
            let train = l.scene.actors.last_mut().unwrap();
            train.id = 49201 + i as u32;
            train.action = HOVER;
            train.speed = 0.;
            train.amplitude = 0.;
        }
    }
    for (count, r, scale) in [
        (70, 105., 1.28),
        (95, 155., 2.3),
        (23, 33., 1.134),
        (9, 14., 1.32),
    ] {
        for j in 0..count {
            let angle = (j as f32 + rng.unit() * 0.412) * TAU / count as f32;
            let yaw = angle.to_degrees() + if r > R { -90. } else { 90. };
            let p = arc_point(r + rng.range(-4., 4.), angle, -2.);
            add(
                l,
                blocks[(j * 19 + 3) % 8],
                p,
                yaw,
                v(scale, rng.range(0.77, 2.91), scale),
                rng.range(1.23, 2.14),
            )?;
        }
    }
    for (i, k) in [
        (SUN_AZ, 134.),
        (SUN_EL, -21.),
        (SUN_POWER, 0.),
        (SUN_WARMTH, 0.08),
        (AMBIENT, 1.55),
        (WATER, 0.006),
        (WATER_ON, 2.),
        (WAVES, 0.91),
        (MOTES, 1.65),
        (WIND, 1.89),
        (FOG, 0.035),
        (HAZE, 1.09),
        (FOG_HEIGHT, 33.),
        (AO, 1.26),
        (BOUNCE, 0.571),
        (MIST, 0.02),
        (BLOOM, 0.38),
        (EXPOSURE, 0.12),
        (CONTRAST, 1.13),
        (SATURATION, 1.10),
        (SHARPEN, 0.34),
        (VIGNETTE, 0.32),
        (FLY, 1.),
    ] {
        l.scene.settings[i] = k;
    }
    l.scene.camera = Camera::new(v(3.62, 0.75, -5.43), v(-0.475, 0.67, -0.39), 36.);
    Ok(())
}
const LED_COLOR: V3 = v(0.606, 0.881, 1.);
