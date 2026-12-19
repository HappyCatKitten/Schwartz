//! Quays, navigable arches and civic landmarks.
use super::*;

pub struct Harbor {
    quay: u32,
    lamp: u32,
    crossing: u32,
    far: u32,
    dial: u32,
    dome: u32,
    boat: u32,
    chain: u32,
    beacon: u32,
}

fn quay() -> Mesh {
    let mut m = Mesh::default();
    for sign in [-1., 1.] {
        m.cuboid(
            X * (27. * sign) - Y * 2.7,
            v(10., 5.4, 64.),
            Finish(SAND.0, 0.),
        );
        for j in 0..16 {
            let z = j as f32 * 4. - 30.;
            m.cuboid(v(sign * 21.84, -1.7, z), v(0.52, 3.51, 0.53), STEEL);
            m.cuboid(v(sign * 21.86, -0.36, z), v(0.69, 0.36, 0.74), OCHRE);
            panel(&mut m, v(27. * sign, 0.013, z), X * 7.26, -Z * 0.04, SHADOW);
        }
        m.cuboid(X * (21.9 * sign) - Y * 0.19, v(0.7, 0.44, 64.), CREAM);
        m.cuboid(X * (21.95 * sign) - Y * 1.78, v(0.42, 0.27, 64.), STEEL);
        m.cuboid(X * (22.93 * sign) + Y * 0.017, v(0.23, 0.032, 64.), BRONZE);
        m.cuboid(X * (30.6 * sign) + Y * 0.018, v(0.17, 0.034, 64.), STEEL);
    }
    m
}

// The meridian marks and hands are geometry so the dial remains visible
// in the water and in oblique views of the crown.
fn observatory() -> Mesh {
    let mut m = Mesh::default();
    drum(&mut m, 0., 1.4, 5.83, 6.17, GOLD);
    drum(&mut m, 1.4, 1.25, 5.9, 5.9, ENAMEL);
    let p = Y * 11.05;
    for sign in [-1., 1.] {
        for j in 0..4 {
            let x = (5.18 - j as f32 * 0.8) * sign;
            let h = 8.5 + j as f32 * 1.37;
            m.cuboid(
                v(x, 2. + h * 0.5, 0.),
                v(0.66, h, 3.8),
                if j % 2 == 0 { ENAMEL } else { GOLD },
            );
        }
    }
    m.rod(p - Z * 2.01, p + Z * 2.01, 8.48, 48, ENAMEL);
    m.rod(p - Z * 2.19, p + Z * 2.19, 7.88, 48, GOLD);
    m.rod(p - Z * 2.23, p + Z * 2.23, 7.31, 48, DARK);
    ring(&mut m, p + Z * 2.25, 6.74, 0.16, 56, LAMP);
    ring(&mut m, p + Z * 2.27, 2.4, 0.2, 36, GOLD);
    for j in 0..48 {
        let q = Quat::axis(Z, TAU * j as f32 / 48.);
        let spoke = q.rotate(Y);
        let major = j % 4 == 0;
        m.block(
            p + spoke * 5.96 + Z * 2.42,
            v(
                if major { 0.29 } else { 0.1 },
                if major { 1.14 } else { 0.37 },
                0.21,
            ),
            q,
            if major { LAMP } else { GOLD },
        );
    }
    let center = p + Z * 2.7;
    beam(&mut m, center, center + v(3.55, 3.8, 0.), 0.24, 0.22, SUN);
    beam(
        &mut m,
        center,
        center + v(-3.13, 1.73, 0.),
        0.39,
        0.25,
        LAMP,
    );
    m.rod(center, center + Z * 0.45, 0.6, 12, GOLD);
    m.tube(Y * 18.98, Y * 24.6, 1.77, 0.27, 8, true, VERDIGRIS);
    m.rod(Y * 23., Y * 31., 0.17, 6, GOLD);
    m.sphere(Y * 26., ONE * 0.69, 5, 8, LAMP);
    m
}

fn dome() -> Mesh {
    let mut m = Mesh::default();
    drum(&mut m, 0., 1.6, 10.38, 10.62, WALL);
    let curve = |i| {
        let a = i as f32 * PI / 16.;
        v(9.4 * a.cos(), 6.04 + 10.3 * a.sin(), 0.)
    };
    m.rod(Y * 1.6, Y * 6., 8.15, 32, STEEL);
    m.rod(Y * 5.67, Y * 6.09, 9.52, 32, GOLD);
    for i in 0..8 {
        let a = curve(i);
        let b = curve(i + 1);
        m.tube(Y * a.y, Y * b.y, a.x, b.x.max(0.1), 32, false, VERDIGRIS);
    }
    for j in 0..16 {
        let n = Quat::axis(Y, TAU * j as f32 / 16.);
        let p = n.rotate(X) * 8.39;
        m.rod(p + Y * 1.61, p + Y * 5.88, 0.33, 7, CREAM);
        for i in 0..8 {
            let bump = n.rotate(X) * 0.035;
            m.tube(
                n.rotate(curve(i)) + bump,
                n.rotate(curve(i + 1)) + bump,
                0.082,
                0.082,
                4,
                false,
                GOLD,
            );
        }
    }
    m.rod(Y * 16.1, Y * 17.84, 1.3, 12, GOLD);
    m.tube(Y * 17.84, Y * 22., 1.56, 0.07, 8, true, ENAMEL);
    m.rod(Y * 21.9, Y * 25., 0.077, 6, GOLD);
    m
}

impl Harbor {
    pub fn new(level: &mut Level) -> Result<Self, String> {
        Ok(Self {
            quay: level.register(quay())?,
            lamp: level.register(street::lamp())?,
            crossing: level.register(street::viaduct(true, false))?,
            far: level.register(street::viaduct(true, true))?,
            dial: level.register(observatory())?,
            dome: level.register(dome())?,
            boat: level.register(waterfront::sloop())?,
            chain: level.register(waterfront::chain())?,
            beacon: level.register(waterfront::beacon())?,
        })
    }
    pub fn civic(&self, c: &mut Cell, p: V3, kind: usize) -> Result<(), String> {
        let id = if kind == towers::WATCH {
            self.dial
        } else {
            self.dome
        };
        paired(
            c,
            item(id, p + Y * towers::roof_height(kind), ONE, 0., ONE, 1.44),
            id,
        )?;
        Ok(())
    }
    pub fn place(
        &self,
        c: &mut Cell,
        p: V3,
        rail: bool,
        walk: &boulevard::Boulevard,
    ) -> Result<(), String> {
        if c.z == 1 {
            paired(
                c,
                item(self.boat, v(13.2, 0., p.z + 21.), ONE, 66., ONE, 0.),
                self.boat,
            )?;
            for sign in [-1., 1.] {
                paired(
                    c,
                    item(
                        self.beacon,
                        p + X * (26.54 * sign) + Z * 28.,
                        ONE,
                        0.,
                        ONE,
                        2.1,
                    ),
                    self.beacon,
                )?;
            }
        } else if c.z % 2 != 0 {
            let sign = if c.z % 4 == -1 { -1. } else { 1. };
            paired(
                c,
                item(
                    self.boat,
                    v(sign * 15.8, 0., p.z + 8.),
                    ONE * 0.86,
                    sign * 17.,
                    ONE,
                    0.,
                ),
                self.boat,
            )?;
        }
        let mut promenade = item(self.quay, p, ONE, 0., ONE, 0.);
        promenade.mat.texture = finish::LIMESTONE;
        paired(c, promenade, self.quay)?;
        if rail {
            paired(
                c,
                item(self.crossing, p + Z * 32., ONE, 0., ONE, 1.),
                self.far,
            )?;
        }
        for sign in [-1., 1.] {
            for j in -2..=2 {
                detail(
                    c,
                    item(
                        self.lamp,
                        p + X * (23. * sign) + Z * (j as f32 * 12.),
                        ONE,
                        0.,
                        ONE,
                        3.,
                    ),
                )?;
            }
            for j in 0..8 {
                let key = rand(j, c.z, 0x3780);
                let along = p + Z * (j as f32 * 8. - 28.);
                detail(
                    c,
                    item(self.chain, along + X * (21.98 * sign), ONE, 0., ONE, 0.),
                )?;
                if j == 7 && c.z == 1 {
                    continue;
                }
                let scale = 0.82 + (key % 24) as f32 * 0.018;
                detail(
                    c,
                    item(
                        walk.palm,
                        along + X * (29.69 * sign),
                        v(1., scale, 1.),
                        (key % 360) as f32,
                        ONE,
                        0.,
                    ),
                )?;
                if j % 3 == 1 {
                    detail(
                        c,
                        item(
                            walk.cafe,
                            along + X * (27.23 * sign),
                            ONE,
                            0.,
                            v(0.83, 0.31, 0.15),
                            0.,
                        ),
                    )?;
                } else {
                    detail(
                        c,
                        item(
                            walk.bench,
                            along + X * (28. * sign),
                            ONE,
                            -90. * sign,
                            ONE,
                            0.,
                        ),
                    )?;
                }
                walk.walker(
                    c,
                    along + X * (24.85 * sign) + Z * ((key % 7) as f32 - 3.),
                    if j % 3 == 0 { 182. } else { 9. },
                    key,
                )?;
            }
        }
        Ok(())
    }
}
