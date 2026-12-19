//! Human-scale kit, instanced without duplicating any mesh in the cell file.
use super::*;

const OAK: Finish = Finish(v(0.55, 0.28, 0.12), 5.);
const LEAF: Finish = Finish(v(0.22, 0.48, 0.23), 6.);

fn palm() -> Mesh {
    let mut m = Mesh::default();
    let stem = |s: f32| v(0.31 * s * s, 0.59 + 5.25 * s, 0.12 * s);
    m.tube(ZERO, Y * 0.68, 0.83, 0.67, 10, true, ENAMEL);
    m.rod(Y * 0.62, Y * 0.72, 0.84, 10, GOLD);
    m.rod(Y * 0.72, Y * 0.75, 0.74, 10, SHADOW);
    for j in 0..10 {
        let t = j as f32 * 0.1;
        m.tube(
            stem(t),
            stem(t + 0.1),
            0.19 - t * 0.054,
            0.162 - t * 0.064,
            7,
            false,
            if j % 3 == 0 { dim(OAK, 0.88) } else { OAK },
        );
    }
    let p = stem(1.);
    for i in 0..16 {
        let turn = i as f32 * 2.399963;
        let dir = v(turn.cos(), 0., turn.sin());
        let side = Y.cross(dir);
        let extension = 0.56 + 0.44 * (i as f32 / 15.).sin();
        let lift = 2.78 - (i % 6) as f32 * 0.59;
        let stem = |t: f32| {
            p + dir * (2.92 * t * extension) + Y * (lift * t + 0.86 * (PI * t).sin() - 1.36 * t * t)
        };
        let leaf = dim(LEAF, 0.79 + 0.11 * (i % 5) as f32);
        for k in 0..7 {
            let t = k as f32 / 7.;
            let a = stem(t);
            let b = stem(t + 1. / 7.);
            let width = 0.046 + 0.46 * (PI * (t + 0.0714)).sin();
            let outer = side * width;
            let down = dir * 0.24 - Y * (width * 0.64);
            for s in [-1., 1.] {
                let c = a + outer * s * 0.86 + down * 0.72;
                let d = b + outer * s + down;
                let tint = dim(leaf, if s == 1. { 1. } else { 0.87 });
                m.panel([a, b, d, c], tint);
                m.panel([a, c, d, b], dim(tint, 0.89));
            }
        }
    }
    m
}

fn bench() -> Mesh {
    let mut m = Mesh::default();
    for x in [-0.69, 0.69] {
        let p = X * x;
        m.cuboid(p + Y * 0.06, v(0.18, 0.12, 0.61), BRONZE);
        m.cuboid(p + Y * 0.23, v(0.1, 0.39, 0.42), STEEL);
        m.cuboid(p + Y * 0.415, v(0.13, 0.079, 0.61), GOLD);
        m.cuboid(p + Y * 0.67 - Z * 0.238, v(0.089, 0.59, 0.069), STEEL);
    }
    for i in -1..=1 {
        m.cuboid(
            Y * 0.487 + Z * (i as f32 * 0.171),
            v(1.86, 0.077, 0.16),
            dim(OAK, 1.24),
        );
        m.cuboid(
            Y * (0.78 + i as f32 * 0.139) - Z * 0.18,
            v(1.86, 0.118, 0.062),
            dim(OAK, 1.18),
        );
    }
    m
}

fn motor() -> Mesh {
    let mut m = Mesh::default();
    // Coffered passenger cabin on a long bonnet. Local +Z points forward.
    m.cuboid(Y * 0.43, v(1.69, 0.26, 4.23), DARK);
    m.cuboid(Y * 0.69, v(1.85, 0.47, 4.4), WALL);
    m.cuboid(Y * 0.976, v(1.654, 0.18, 4.23), WALL);
    m.cuboid(Y * 1.27 - Z * 0.29, v(1.54, 0.52, 2.38), STEEL);
    m.cuboid(Y * 1.57 - Z * 0.32, v(1.64, 0.14, 2.48), WALL);
    m.cuboid(Y * 1.66 - Z * 0.32, v(1.49, 0.06, 2.23), WALL);
    for s in [-1., 1.] {
        m.cuboid(X * (s * 0.923) + Y * 0.76, v(0.058, 0.07, 4.29), GOLD);
        for z in [-1.46, -0.28, 0.84] {
            m.cuboid(v(s * 0.78, 1.26, z), v(0.056, 0.6, 0.072), WALL);
        }
        m.cuboid(Z * (s * 2.22) + Y * 0.45, v(2., 0.116, 0.11), CREAM);
        for z in [-1.38, 1.39] {
            let p = Y * 0.385 + Z * z;
            m.rod(p + X * (0.806 * s), p + X * (1.025 * s), 0.37, 12, DARK);
            m.rod(p + X * (1.027 * s), p + X * (1.054 * s), 0.218, 10, CREAM);
            m.rod(p + X * (1.056 * s), p + X * (1.078 * s), 0.14, 8, BRONZE);
            m.cuboid(p + X * (0.845 * s) + Y * 0.448, v(0.43, 0.15, 1.12), WALL);
        }
        let p = v(s * 0.703, 0.797, 2.18);
        m.rod(p, p + Z * 0.073, 0.143, 9, BRONZE);
        m.rod(p + Z * 0.073, p + Z * 0.082, 0.114, 9, LAMP);
        m.cuboid(
            v(s * 0.69, 0.81, -2.222),
            v(0.25, 0.12, 0.046),
            dim(PEACH, 0.85),
        );
    }
    m.cuboid(v(0., 0.738, 2.217), v(0.83, 0.46, 0.053), DARK);
    for j in -3..=3 {
        m.cuboid(v(j as f32 * 0.112, 0.74, 2.25), v(0.033, 0.4, 0.026), GOLD);
    }
    m
}

// A cafe umbrella with scalloped canvas gores and a brass finial.
fn cafe() -> Mesh {
    let mut m = Mesh::default();
    let n = 12;
    let rim = |i| {
        let a = i as f32 * TAU / n as f32;
        v(a.sin() * 1.41, 2.24, a.cos() * 1.41)
    };
    for i in 0..n {
        let f = if i % 2 == 0 { WALL } else { CREAM };
        let a = rim(i);
        let b = rim(i + 1);
        let p = Y * 2.81;
        let top = |k: V3| p + (k - p) * 0.084;
        m.panel([a, b, top(b), top(a)], f);
        m.panel([b, a, top(a), top(b)], dim(f, 0.74));
        m.panel([a - Y * 0.156, b - Y * 0.156, b, a], f);
    }
    m.rod(ZERO, Y * 2.889, 0.041, 8, BRONZE);
    m.rod(Y * 2.78, Y * 2.89, 0.124, 8, GOLD);
    m.rod(Y * 0.81, Y * 0.88, 0.554, 12, CREAM);
    m.rod(Y * 0.04, Y * 0.26, 0.29, 8, STEEL);
    for s in [-1., 1.] {
        let dir = v(s, 0., s * 0.18);
        let p = dir * 0.756;
        m.rod(p + Y * 0.43, p + Y * 0.497, 0.27, 8, OAK);
        m.rod(p, p + Y * 0.43, 0.053, 6, STEEL);
        m.rod(p, p + Y * 0.064, 0.185, 6, STEEL);
        m.rod(
            p + dir * 0.22 + Y * 0.44,
            p + dir * 0.264 + Y * 0.82,
            0.046,
            6,
            OAK,
        );
        m.cuboid(p + dir * 0.27 + Y * 0.88, v(0.064, 0.162, 0.404), OAK);
    }
    m
}

fn pedestrian(skirt: bool) -> Mesh {
    let mut m = Mesh::default();
    let skin = Finish(v(0.68, 0.42, 0.28), 5.);
    for sign in [-1., 1.] {
        let ankle = v(sign * 0.105, 0.04, sign * 0.12);
        let knit = if skirt { skin } else { STEEL };
        m.cuboid(ankle + Z * 0.045, v(0.125, 0.09, 0.259), DARK);
        m.tube(
            ankle,
            v(sign * 0.105, 0.902, 0.),
            0.055,
            0.092,
            6,
            true,
            knit,
        );
        let elbow = v(sign * 0.218, 1.086, -0.066 * sign);
        m.tube(
            v(sign * 0.151, 1.34, 0.),
            elbow,
            0.081,
            0.063,
            6,
            false,
            WALL,
        );
        m.tube(
            elbow,
            v(sign * 0.215, 0.817, -0.119 * sign),
            0.061,
            0.047,
            6,
            false,
            if skirt { skin } else { WALL },
        );
    }
    if skirt {
        m.tube(Y * 0.549, Y * 1.09, 0.233, 0.142, 8, true, WALL);
    }
    m.tube(Y * 0.87, Y * 1.36, 0.146, 0.175, 8, true, WALL);
    m.tube(Y * 1.36, Y * 1.42, 0.161, 0.071, 8, true, CREAM);
    m.sphere(Y * 1.542, v(0.11, 0.156, 0.129), 4, 7, skin);
    let hat = if skirt { CREAM } else { BRONZE };
    m.rod(
        Y * 1.64,
        Y * 1.67,
        if skirt { 0.257 } else { 0.169 },
        9,
        hat,
    );
    m.tube(Y * 1.67, Y * 1.781, 0.118, 0.088, 9, true, hat);
    m
}

pub struct Boulevard {
    pub palm: u32,
    pub bench: u32,
    pub cafe: u32,
    pub motor: u32,
    pub walkers: [u32; 2],
}
impl Boulevard {
    pub fn new(level: &mut Level) -> Result<Self, String> {
        Ok(Self {
            palm: level.register(palm())?,
            bench: level.register(bench())?,
            cafe: level.register(cafe())?,
            motor: level.register(motor())?,
            walkers: [
                level.register(pedestrian(false))?,
                level.register(pedestrian(true))?,
            ],
        })
    }

    pub fn walker(&self, c: &mut Cell, p: V3, yaw: f32, key: u32) -> Result<(), String> {
        let hue = [
            v(0.93, 0.74, 0.51),
            v(0.84, 0.24, 0.116),
            v(0.164, 0.46, 0.40),
            v(0.16, 0.22, 0.29),
            v(0.54, 0.18, 0.12),
        ][key as usize % 5];
        let h = 0.90 + (key % 18) as f32 * 0.01;
        detail(
            c,
            item(
                self.walkers[(key / 13) as usize % 2],
                p,
                ONE * h,
                yaw,
                hue,
                0.,
            ),
        )
    }

    pub fn block(&self, c: &mut Cell, p: V3) -> Result<(), String> {
        for side in 0..4 {
            let (u, n) = face(side);
            let turn = side as f32 * 90.;
            let key = rand(c.x, c.z, 0x762f + side * 11);
            for i in 0..4 {
                let row = rand(i, c.z, key.wrapping_add(i as u32));
                let at = p + u * (-16.2 + 10.8 * i as f32);
                if !row.is_multiple_of(5) {
                    let scale = 0.75 + (row % 56) as f32 * 0.01;
                    detail(
                        c,
                        item(
                            self.palm,
                            at + n * 26.32,
                            v(0.87, scale, 0.87),
                            turn + row.rem_euclid(350) as f32,
                            ONE,
                            0.,
                        ),
                    )?;
                }
                if !row.is_multiple_of(3) {
                    let color = [
                        v(0.73, 0.145, 0.075),
                        v(0.94, 0.74, 0.42),
                        v(0.12, 0.42, 0.426),
                        v(0.17, 0.24, 0.27),
                    ][row as usize % 4];
                    let mid = at + n * 29.64 + u * ((row % 23) as f32 * 0.23 - 2.64);
                    let mut a = item(self.motor, mid - Y * 0.15, ONE, turn + 90., color, 0.86);
                    a.mat.metal = 0.36;
                    a.mat.rough = 0.26;
                    detail(c, a)?;
                }
                if row.is_multiple_of(6) {
                    detail(
                        c,
                        item(self.bench, at + n * 26.5 + u * 2.17, ONE, turn, ONE, 0.),
                    )?;
                }
                if !row.is_multiple_of(4) {
                    let x = (row % 19) as f32 * 0.44 - 4.1;
                    self.walker(
                        c,
                        at + u * x + n * 25.39,
                        turn + if row.is_multiple_of(2) { 90. } else { -90. },
                        row,
                    )?;
                }
            }
            if key.is_multiple_of(2) {
                detail(
                    c,
                    item(
                        self.cafe,
                        p + n * 21.81,
                        ONE,
                        turn,
                        v(0.796, 0.214, 0.114),
                        0.,
                    ),
                )?;
            }
        }
        Ok(())
    }
}
