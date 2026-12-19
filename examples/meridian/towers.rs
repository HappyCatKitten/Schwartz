//! An Art Deco building kit. Storeys instance shared stone, curtain wall,
//! balcony and hotel facades. Each parcel has one distant silhouette.
use super::*;

const GROUND: f32 = 5.5;
const FLOOR: f32 = 3.45;
const RADII: [f32; 3] = [1., 0.76, 0.535];
#[derive(Clone, Copy)]
struct Plan {
    tiers: [u8; 3],
    facade: u32,
    top: u32,
}
const fn plan(a: u8, b: u8, c: u8, facade: u32, top: u32) -> Plan {
    Plan {
        tiers: [a, b, c],
        facade,
        top,
    }
}
pub const WATCH: usize = 12;
pub const PALACE: usize = 13;
const PLANS: [Plan; 18] = [
    plan(2, 0, 0, 2, 0),
    plan(3, 1, 0, 3, 0),
    plan(4, 0, 0, 1, 0),
    plan(4, 2, 0, 0, 1),
    plan(5, 1, 1, 3, 0),
    plan(7, 0, 0, 1, 0),
    plan(7, 3, 0, 0, 2),
    plan(8, 3, 2, 2, 1),
    plan(10, 4, 0, 1, 0),
    plan(12, 4, 3, 0, 2),
    plan(14, 4, 3, 3, 2),
    plan(16, 6, 4, 1, 2),
    plan(17, 5, 4, 0, 3),
    plan(4, 0, 0, 0, 3),
    plan(8, 3, 1, 1, 0),
    plan(13, 2, 2, 2, 0),
    plan(16, 3, 0, 1, 1),
    plan(18, 6, 3, 3, 0),
];
const COLORS: [V3; 10] = [
    v(0.95, 0.80, 0.60),
    v(0.82, 0.70, 0.58),
    v(0.96, 0.74, 0.55),
    v(0.54, 0.67, 0.61),
    v(0.95, 0.88, 0.72),
    v(0.86, 0.51, 0.33),
    v(0.85, 0.65, 0.49),
    v(0.42, 0.56, 0.53),
    v(0.88, 0.81, 0.68),
    v(0.91, 0.61, 0.39),
];

fn window(seed: u32) -> Finish {
    let pick = seed % 29;
    match pick {
        0..=2 => SUN,
        3..=4 => dim(LAMP, 0.72),
        5..=9 => Finish(v(0.155, 0.245, 0.265), 2.),
        10..=18 => Finish(v(0.17, 0.315, 0.34), 2.),
        19..=25 => Finish(v(0.12, 0.19, 0.22), 1.),
        _ => Finish(v(0.26, 0.42, 0.40), 2.),
    }
}

// Most lintels and mullions are strips on a recessed opening. Reserve real
// thickness for the horizontal ledges and fins that cast visible shadows.
fn storey(style: u32, variant: i32) -> Mesh {
    let mut m = Mesh::default();
    let horizontal = style == 1 || style == 2;
    let ledge = match style {
        1 => 0.24,
        2 => 0.65,
        _ => 0.12,
    };
    drum(
        &mut m,
        0.,
        FLOOR - 0.18,
        10.,
        10.,
        if horizontal { STEEL } else { dim(WALL, 0.9) },
    );
    drum(
        &mut m,
        FLOOR - 0.18,
        0.18,
        10. + ledge,
        10. + ledge,
        if style == 1 { CREAM } else { WALL },
    );
    for side in 0..4 {
        let (u, n) = face(side);
        let front = n * 10.;
        let bays = if style == 3 { 7 } else { 6 };
        let pitch = 15.45 / bays as f32;
        let width = pitch
            * if horizontal {
                0.87
            } else if style == 3 {
                0.59
            } else {
                0.78
            };
        let height = match style {
            1 => 2.35,
            2 => 2.7,
            _ => 2.45,
        };
        for j in 0..bays {
            let x = (j as f32 + 0.5) * pitch - 7.725;
            let p = front + u * x;
            let paint = window(rand(j, side as i32, 0xcac0 + variant as u32 * 17));
            let glass = p + n * 0.044 + Y * (1.64 + if style == 2 { -0.21 } else { 0. });
            if !horizontal {
                panel(
                    &mut m,
                    p + n * 0.026 + Y * 1.65,
                    u * (width + 0.21),
                    Y * 3.23,
                    DARK,
                );
            }
            panel(&mut m, glass, u * width, Y * height, paint);
            panel(
                &mut m,
                glass + n * 0.019 + Y * 0.56,
                u * width,
                Y * 0.075,
                if style == 3 { GOLD } else { STEEL },
            );
            if style == 0 || style == 2 {
                panel(&mut m, glass + n * 0.023, u * 0.065, Y * height, STEEL);
            }
            if style == 3 {
                panel(
                    &mut m,
                    glass - Y * 1.17 + n * 0.04,
                    u * (width + 0.27),
                    Y * 0.21,
                    CREAM,
                );
            }
        }
        let rotation = Quat::axis(Y, side as f32 * PI * 0.5);
        for sign in [-1., 1.] {
            if style == 0 || style == 3 {
                m.block(
                    front + u * (8.04 * sign) + n * 0.09 + Y * (FLOOR * 0.5),
                    v(0.51, FLOOR, 0.47),
                    rotation,
                    WALL,
                );
                panel(
                    &mut m,
                    front + u * (8.04 * sign) + n * 0.342 + Y * (FLOOR * 0.5),
                    u * 0.115,
                    Y * FLOOR,
                    OCHRE,
                );
            }
        }
        if style == 0 {
            m.block(
                front + n * 0.12 + Y * (FLOOR * 0.5),
                v(0.36, FLOOR, 0.53),
                rotation,
                WALL,
            );
        }
        if horizontal {
            panel(
                &mut m,
                front + n * 0.065 + Y * 3.,
                u * 16.1,
                Y * 0.18,
                if style == 2 { ENAMEL } else { GOLD },
            );
        }
        if style == 2 {
            panel(
                &mut m,
                front + n * 0.59 + Y * 0.49,
                u * 15.78,
                Y * 0.83,
                ENAMEL,
            );
            panel(
                &mut m,
                front + n * 0.61 + Y * 0.94,
                u * 15.8,
                Y * 0.085,
                GOLD,
            );
        }
    }
    m
}

fn lobby(boutique: bool) -> Mesh {
    let mut m = Mesh::default();
    drum(&mut m, 0., GROUND, 10.32, 10.32, WALL);
    drum(&mut m, 0., 0.5, 10.5, 10.5, STEEL);
    drum(&mut m, 4.85, 0.39, 10.67, 10.67, CREAM);
    drum(&mut m, 5.25, 0.25, 10.51, 10.45, GOLD);
    for side in 0..4 {
        let (u, n) = face(side);
        let yaw = Quat::axis(Y, side as f32 * PI * 0.5);
        for j in -2..=2 {
            let mid = n * 10.36 + u * (j as f32 * 3.15);
            let entrance = j == 0;
            let lit = if entrance {
                dim(SUN, 0.82)
            } else {
                Finish(v(0.09, 0.2, 0.23), 2.)
            };
            panel(&mut m, mid + Y * 2.39, u * 2.92, Y * 4.68, DARK);
            panel(&mut m, mid + Y * 1.74 + n * 0.04, u * 2.59, Y * 3.09, lit);
            panel(&mut m, mid + Y * 1.78 + n * 0.06, u * 0.083, Y * 3.35, GOLD);
            panel(&mut m, mid + Y * 2.82 + n * 0.07, u * 2.73, Y * 0.1, GOLD);
            panel(
                &mut m,
                mid + Y * 0.44 + n * 0.19,
                u * 2.73,
                Y * 0.44,
                BRONZE,
            );
            if boutique {
                let cloth = if side % 2 == 0 { PEACH } else { ENAMEL };
                for k in -3..=3 {
                    let center = mid + u * (k as f32 * 0.428) + Y * 3.41 + n * 0.77;
                    let fabric = if k % 2 != 0 { cloth } else { CREAM };
                    panel(&mut m, center, u * 0.43, Y * 0.55 - n * 1.49, fabric);
                    panel(
                        &mut m,
                        center + n * 0.745 - Y * 0.43,
                        u * 0.43,
                        Y * 0.32,
                        fabric,
                    );
                }
            } else {
                for k in 0..9 {
                    let spoke = |i| {
                        let a = i as f32 * PI / 9.;
                        u * a.cos() + Y * a.sin()
                    };
                    let a = spoke(k);
                    let b = spoke(k + 1);
                    let p = mid + Y * 3.15 + n * 0.085;
                    m.panel(
                        [p + a * 1.16, p + a * 1.32, p + b * 1.32, p + b * 1.16],
                        SAND,
                    );
                    if k % 2 == 0 {
                        panel(
                            &mut m,
                            p + a * 0.58 + n * 0.018,
                            n.cross(a) * (-0.055),
                            a * 1.14,
                            GOLD,
                        );
                    }
                }
            }
        }
        for j in -3..=2 {
            let p = n * 10.42 + u * ((j as f32 + 0.5) * 3.15);
            m.block(p + Y * 2.42, v(0.27, 4.84, 0.54), yaw, CREAM);
            m.block(p + Y * 0.39, v(0.5, 0.78, 0.78), yaw, SAND);
            m.block(p + Y * 4.55, v(0.57, 0.57, 0.73), yaw, OCHRE);
        }
    }
    m
}

fn cap(kind: u32, coarse: bool) -> Mesh {
    let mut m = Mesh::default();
    drum(&mut m, 0., 1.16, 10.16, 10.16, WALL);
    drum(&mut m, 1.16, 0.23, 10.5, 10.36, GOLD);
    match kind {
        0 => {
            drum(&mut m, 1.39, 1.96, 6.45, 6.45, STEEL);
            drum(&mut m, 3.35, 0.34, 6.8, 6.66, SAND);
            if !coarse {
                for x in [-4., -1., 2.] {
                    m.cuboid(v(x, 4.25, 2.4), v(1.96, 1.1, 2.4), WALL);
                    m.cuboid(v(x, 4.86, 2.4), v(1.84, 0.16, 2.2), ENAMEL);
                }
                m.rod(v(-5., 3.4, -5.), v(-5., 8.42, -5.), 0.07, 5, STEEL);
            }
        }
        1 => {
            drum(&mut m, 1.39, 3.1, 8.35, 8.35, WALL);
            drum(&mut m, 4.49, 4.82, 8.76, 4.45, VERDIGRIS);
            drum(&mut m, 9.31, 0.48, 4.65, 4.61, GOLD);
            m.tube(Y * 9.79, Y * 13.72, 2.3, 1.15, 8, true, ENAMEL);
            m.rod(Y * 13.7, Y * 17.23, 0.15, 5, GOLD);
        }
        _ => {
            drum(&mut m, 1.39, 2.3, 8.01, 8.01, ENAMEL);
            drum(&mut m, 3.69, 6.9, 8.04, 3.58, VERDIGRIS);
            drum(&mut m, 10.59, 0.64, 4., 4., GOLD);
            drum(&mut m, 11.23, 3.24, 2.73, 2.07, dim(SUN, 0.92));
            m.tube(Y * 14.47, Y * 18.72, 2.56, 0.46, 8, true, ENAMEL);
            m.rod(Y * 18.72, Y * 25., 0.18, 6, GOLD);
            if !coarse {
                for side in 0..4 {
                    let (u, n) = face(side);
                    for i in -3..=3 {
                        let p = n + u * (i as f32 * 0.24);
                        m.rod(
                            p * 8.15 + Y * 3.7,
                            p * 3.63 + Y * 10.62,
                            0.104,
                            5,
                            if i % 2 == 0 { GOLD } else { ENAMEL },
                        );
                    }
                    for i in [-1., 1.] {
                        m.rod(
                            (n + u * (i * 0.71)) * 2.76 + Y * 11.24,
                            (n + u * (i * 0.71)) * 2.11 + Y * 14.44,
                            0.21,
                            5,
                            BRONZE,
                        );
                    }
                }
            }
        }
    }
    m
}
fn silhouette(p: Plan) -> Mesh {
    let mut m = Mesh::default();
    drum(&mut m, 0., GROUND, 10.43, 10.43, dim(WALL, 0.72));
    let mut y = GROUND;
    let mut last = 1.;
    for (&count, &scale) in p.tiers.iter().zip(&RADII) {
        if count == 0 {
            break;
        }
        let h = count as f32 * FLOOR;
        let r = 10. * scale;
        let glass = p.facade == 1 || p.facade == 2;
        drum(
            &mut m,
            y,
            h,
            r,
            r,
            if glass { STEEL } else { dim(WALL, 0.78) },
        );
        for side in 0..4 {
            let (u, n) = face(side);
            let q = n * (r + 0.11) + Y * (y + h * 0.5);
            let bays = if p.facade == 3 { 7 } else { 6 };
            let pitch = 1.54 * r / bays as f32;
            for k in 0..bays {
                let x = (k as f32 + 0.5) * pitch - 0.77 * r;
                let width = if glass { 0.075 * r } else { 0.205 * r };
                panel(
                    &mut m,
                    q + u * x,
                    u * width,
                    Y * (h - 0.25),
                    if glass { dim(ENAMEL, 0.63) } else { STEEL },
                );
            }
            for j in 0..count {
                let row = q + n * 0.105 + Y * ((j as f32 + 0.5) * FLOOR - h * 0.5);
                let paint = if glass { WALL } else { dim(WALL, 0.87) };
                panel(&mut m, row + Y * 1.35, u * (1.60 * r), Y * 0.47, paint);
                let key = rand(j as i32, side as i32, (count as u32) * 13 + 67);
                if !key.is_multiple_of(4) {
                    let x = ((key % bays) as f32 + 0.5) * pitch - 0.77 * r;
                    panel(
                        &mut m,
                        row + u * x,
                        u * (pitch * 0.75),
                        Y * 1.97,
                        dim(SUN, 0.69 + 0.1 * (key % 4) as f32),
                    );
                }
            }
        }
        drum(&mut m, y + h - 0.55, 0.60, r * 1.035, r * 1.035, WALL);
        y += h;
        last = scale;
    }
    if p.top != 3 {
        append(
            &mut m,
            &cap(p.top, true),
            Y * y,
            v(last, 1., last),
            Quat::IDENTITY,
        );
    }
    m
}

pub struct Towers {
    storeys: [[u32; 3]; 4],
    bases: [u32; 2],
    crowns: [u32; 3],
    proxies: [u32; PLANS.len()],
}
impl Towers {
    pub fn new(level: &mut Level) -> Result<Self, String> {
        let mut storeys = [[0; 3]; 4];
        for (style, slots) in storeys.iter_mut().enumerate() {
            for (variant, slot) in slots.iter_mut().enumerate() {
                *slot = level.register(storey(style as u32, variant as i32))?;
            }
        }
        let mut proxies = [0; PLANS.len()];
        for (i, p) in PLANS.iter().copied().enumerate() {
            proxies[i] = level.register(silhouette(p))?;
        }
        Ok(Self {
            storeys,
            bases: [level.register(lobby(false))?, level.register(lobby(true))?],
            crowns: [
                level.register(cap(0, false))?,
                level.register(cap(1, false))?,
                level.register(cap(2, false))?,
            ],
            proxies,
        })
    }

    pub fn place(&self, c: &mut Cell, p: V3, kind: usize, seed: u32) -> Result<(), String> {
        let plan = PLANS[kind];
        let hero = kind == WATCH || kind == PALACE;
        let tint = if hero {
            v(0.94, 0.815, 0.635)
        } else {
            COLORS[seed as usize % COLORS.len()]
        };
        let scale = if hero {
            ONE
        } else {
            v(
                0.93 + ((seed >> 4) % 19) as f32 * 0.01,
                0.94 + ((seed >> 12) % 13) as f32 * 0.01,
                0.96 + ((seed >> 21) % 13) as f32 * 0.01,
            )
        };
        let yaw = if hero { 0. } else { (seed % 4) as f32 * 90. };
        let mut roof = 1.;
        let mut floor = 0;
        let at = |mesh, y, scale_xz, glow| {
            item(
                mesh,
                p + Y * (y * scale.y),
                scale * v(scale_xz, 1., scale_xz),
                yaw,
                tint,
                glow,
            )
        };
        detail(c, at(self.bases[(seed >> 5) as usize % 2], 0., 1., 0.94))?;
        for (j, &count) in plan.tiers.iter().enumerate() {
            if count == 0 {
                break;
            }
            roof = RADII[j];
            for _ in 0..count {
                let key = rand(floor, kind as i32, seed);
                let slot = self.storeys[plan.facade as usize][key as usize % 3];
                detail(
                    c,
                    at(
                        slot,
                        GROUND + FLOOR * floor as f32,
                        roof,
                        0.39 + ((key >> 4) % 31) as f32 * 0.037,
                    ),
                )?;
                floor += 1;
            }
        }
        if !hero {
            detail(
                c,
                at(
                    self.crowns[plan.top as usize],
                    GROUND + FLOOR * floor as f32,
                    roof,
                    2.4,
                ),
            )?;
        }
        c.proxy(at(self.proxies[kind], 0., 1., 1.35))?;
        Ok(())
    }
}

pub fn roof_height(kind: usize) -> f32 {
    GROUND + FLOOR * PLANS[kind].tiers.iter().sum::<u8>() as f32
}
