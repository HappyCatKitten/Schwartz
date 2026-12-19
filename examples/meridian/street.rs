//! Pavement, street furniture and the viaduct that crosses the city.
use super::*;

pub struct Street {
    base: u32,
    far: u32,
    light: u32,
    rail: u32,
    rail_far: u32,
    train: u32,
}

fn block(far: bool) -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(-Y * 2.15, v(64., 4., 64.), DARK);
    m.cuboid(-Y * 0.17, v(56., 0.34, 56.), SAND);
    if !far {
        for side in 0..4 {
            let (u, n) = face(side);
            panel(&mut m, n * 27.86 + Y * 0.012, u * 55.85, -n * 0.26, CREAM);
            panel(&mut m, n * 27.4 + Y * 0.012, u * 54.5, -n * 0.16, BRONZE);
            panel(&mut m, n * 28.44 - Y * 0.134, u * 55., -n * 0.09, OCHRE);
            for j in -5..=5 {
                panel(
                    &mut m,
                    n * 31.84 + u * (j as f32 * 4.8) - Y * 0.13,
                    u * 2.3,
                    -n * 0.102,
                    CREAM,
                );
            }
            for j in -4..4 {
                panel(
                    &mut m,
                    n * (29. + (j + 4) as f32 * 0.75) + u * 26.25 - Y * 0.14,
                    u * 2.74,
                    -n * 0.4,
                    CREAM,
                );
            }
            for j in -14..14 {
                panel(
                    &mut m,
                    n * 25.8 + u * (j as f32 * 1.94) + Y * 0.014,
                    u * 0.028,
                    -n * 3.48,
                    dim(SAND, 0.6),
                );
            }
        }
    }
    m
}
pub fn lamp() -> Mesh {
    let mut m = Mesh::default();
    m.tube(ZERO, Y * 0.62, 0.23, 0.143, 8, true, STEEL);
    m.tube(Y * 0.62, Y * 3.55, 0.093, 0.049, 8, true, ENAMEL);
    for y in [0.61, 2.31, 3.54] {
        m.rod(Y * y, Y * (y + 0.07), 0.127, 8, GOLD);
    }
    m.rod(Y * 3.06 - X * 0.59, Y * 3.06 + X * 0.59, 0.055, 7, GOLD);
    for sign in [-1., 1.] {
        let p = Y * 3.1 + X * (0.5 * sign);
        m.tube(p, p + Y * 0.54, 0.13, 0.156, 8, true, LAMP);
        m.tube(p + Y * 0.54, p + Y * 0.68, 0.192, 0.03, 8, true, STEEL);
    }
    m.sphere(Y * 3.79, v(0.17, 0.21, 0.17), 4, 9, LAMP);
    m
}

pub fn viaduct(main: bool, far: bool) -> Mesh {
    let mut m = Mesh::default();
    for (y, h, w, coat) in [
        (9.55, 1.12, 4.1, STEEL),
        (10.14, 0.15, 4.24, GOLD),
        (10.47, 0.51, 4.58, CREAM),
    ] {
        m.cuboid(Y * y, v(64., h, w), coat);
    }
    let arches = if main { 1 } else { 4 };
    let pitch = 64. / arches as f32;
    let r = if main { 22. } else { pitch * 0.5 };
    let count = if main { 32 } else { 12 };
    for k in 0..arches {
        let x = (k as f32 + 0.5) * pitch - 32.;
        for sign in [-1., 1.] {
            let end = x + r * sign;
            let block = if main { 2.6 } else { 0.65 };
            m.cuboid(v(end, 4.7, 0.), v(block, 10.4, 3.45), ENAMEL);
            m.cuboid(v(end, 1.05, 0.), v(block * 1.4, 2.5, 4.14), SAND);
            for side in [-1., 1.] {
                let z = side * 1.79;
                for i in 0..count / 2 {
                    let at = |j| {
                        let a = j as f32 * PI / count as f32;
                        v(x + r * sign * a.sin(), 8.8 - 4.1 * (1. - a.cos()), z)
                    };
                    let a = at(i);
                    let b = at(i + 1);
                    beam(&mut m, a, b, 0.86, 0.42, ENAMEL);
                    if !far {
                        beam(
                            &mut m,
                            a + Z * (side * 0.24),
                            b + Z * (side * 0.24),
                            0.12,
                            0.075,
                            GOLD,
                        );
                        m.cuboid(
                            v(b.x, (b.y + 9.84) * 0.5, z),
                            v(0.18, 9.84 - b.y, 0.25),
                            STEEL,
                        );
                    }
                }
            }
        }
    }
    if !far {
        for sign in [-1., 1.] {
            m.cuboid(v(0., 10.79, sign * 0.81), v(64., 0.16, 0.18), BRONZE);
            m.cuboid(v(0., 11.18, sign * 2.07), v(64., 0.09, 0.13), GOLD);
            for j in -15..=15 {
                m.cuboid(
                    v(j as f32 * 2., 10.95, 2.08 * sign),
                    v(0.088, 0.55, 0.11),
                    ENAMEL,
                );
            }
        }
    }
    m
}

fn train() -> Mesh {
    let mut m = Mesh::default();
    let red = Finish(v(0.83, 0.178, 0.081), 1.);
    for car in [-1., 0., 1.] {
        let p = X * (car * 13.4);
        m.cuboid(p + Y * 0.44, v(12.54, 0.5, 2.5), STEEL);
        m.cuboid(p + Y * 1.91, v(13.1, 2.74, 2.9), red);
        m.cuboid(p + Y * 2.23, v(13.17, 1.42, 2.93), CREAM);
        m.cuboid(p + Y * 3.3, v(13.12, 0.29, 3.08), BRONZE);
        m.cuboid(p + Y * 3.54, v(12.71, 0.23, 2.76), SAND);
        for sign in [-1., 1.] {
            for i in -4..=4 {
                let mid = p + v(i as f32 * 1.38, 2.24, sign * 1.49);
                panel(
                    &mut m,
                    mid,
                    X * (sign * 1.14),
                    Y * 1.02,
                    if i % 3 == 0 { dim(SUN, 0.89) } else { DARK },
                );
            }
            for i in [-4.7, -3.3, 3.3, 4.7] {
                m.rod(
                    p + v(i, 0.34, sign),
                    p + v(i, 0.34, sign * 1.34),
                    0.34,
                    8,
                    DARK,
                );
            }
            m.cuboid(p + v(0., 1.14, sign * 1.49), v(13.07, 0.088, 0.056), GOLD);
        }
    }
    m
}

impl Street {
    pub fn new(level: &mut Level) -> Result<Self, String> {
        Ok(Self {
            base: level.register(block(false))?,
            far: level.register(block(true))?,
            light: level.register(lamp())?,
            rail: level.register(viaduct(false, false))?,
            rail_far: level.register(viaduct(false, true))?,
            train: level.register(train())?,
        })
    }
    pub fn train(&self, c: &mut Cell, p: V3) -> Result<(), String> {
        paired(
            c,
            item(self.train, p + Y * 10.88, ONE, 0., ONE, 1.94),
            self.train,
        )?;
        Ok(())
    }
    pub fn place(&self, c: &mut Cell, p: V3, rail: bool) -> Result<(), String> {
        paired(c, item(self.base, p, ONE, 0., ONE, 0.), self.far)?;
        if rail {
            paired(
                c,
                item(self.rail, p + Z * 32., ONE, 0., ONE, 0.),
                self.rail_far,
            )?;
        }
        for side in 0..4 {
            let (u, n) = face(side);
            for j in -2..=2 {
                detail(
                    c,
                    item(
                        self.light,
                        p + n * 27. + u * (j as f32 * 10.8),
                        ONE,
                        90. * side as f32,
                        ONE,
                        2.7,
                    ),
                )?;
            }
        }
        Ok(())
    }
}
