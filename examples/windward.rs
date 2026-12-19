//! Offline scene builder for the streamed geometry study. Both roots and
//! custom architectural details remain available with no external files.
use schwartz::{
    cluster::Catalog,
    level::Level,
    math::*,
    mesh::{Finish, Mesh, IRON, STEEL},
    noise::Rng,
    scene::{field::*, kind::CUSTOM, Actor, Camera, Surface, GHOST},
    terrain::VOID,
};
use std::path::Path;

const PAINT: Finish = Finish(
    V3 {
        x: 0.91,
        y: 0.895,
        z: 0.812,
    },
    1.,
);
const RED: Finish = Finish(
    V3 {
        x: 0.73,
        y: 0.108,
        z: 0.036,
    },
    1.,
);
const TILE: Finish = Finish(
    V3 {
        x: 0.49,
        y: 0.112,
        z: 0.046,
    },
    5.,
);
const DARK: Finish = Finish(
    V3 {
        x: 0.087,
        y: 0.126,
        z: 0.155,
    },
    2.,
);
const BLACK: Finish = Finish(
    V3 {
        x: 0.025,
        y: 0.042,
        z: 0.06,
    },
    5.,
);
const STONE: Finish = Finish(
    V3 {
        x: 0.41,
        y: 0.405,
        z: 0.37,
    },
    1.,
);
const BRASS: Finish = Finish(
    V3 {
        x: 0.92,
        y: 0.514,
        z: 0.12,
    },
    2.,
);
const GLOW: Finish = Finish(
    V3 {
        x: 1.,
        y: 0.638,
        z: 0.23,
    },
    3.,
);
fn tower() -> Mesh {
    let mut m = Mesh::default();
    for (h, y, a, b, f) in [
        (-6., 0., 3.45, 3.2, STONE),
        (0., 0.19, 3.31, 3.31, PAINT),
        (0.19, 0.64, 2.38, 2.27, IRON),
        (0.64, 1.05, 2.22, 2.21, STONE),
        (1.05, 1.22, 2.26, 2.24, PAINT),
        (1.22, 4.52, 2.15, 1.913, PAINT),
        (4.52, 7.15, 1.915, 1.72, RED),
        (7.15, 10.17, 1.72, 1.494, PAINT),
        (10.17, 10.41, 1.49, 1.67, PAINT),
        (10.41, 10.51, 1.67, 1.66, IRON),
        (10.51, 10.85, 1.67, 2.12, RED),
        (10.85, 11.02, 2.16, 2.16, DARK),
        (11.02, 11.39, 1.39, 1.39, RED),
        (11.39, 11.56, 1.38, 1.43, DARK),
        (11.56, 11.72, 1.38, 1.36, BRASS),
        (11.72, 13.43, 1.23, 1.23, BLACK),
        (13.43, 13.6, 1.56, 1.56, DARK),
        (13.6, 14.46, 1.56, 0.22, RED),
        (14.46, 14.59, 0.26, 0.24, IRON),
        (14.59, 16.3, 0.043, 0.026, STEEL),
    ] {
        m.tube(Y * h, Y * y, a, b, 56, true, f);
    }
    for i in 0..28 {
        let at = |j| {
            let a = TAU * (j as f32) / 28.;
            v(a.sin(), 0., a.cos())
        };
        let u = at(i);
        let w = at(i + 1);
        for (height, r, top) in [(11.02, 2.08, 11.95), (0.19, 3.19, 1.05)] {
            if height < 1. && !(2..25).contains(&i) {
                continue;
            }
            m.rod(u * r + Y * height, u * r + Y * top, 0.027, 6, DARK);
            for h in [top, top - 0.42] {
                m.rod(u * r + Y * h, w * r + Y * h, 0.025, 5, DARK);
            }
        }
        m.rod(u * 1.52 + Y * 13.63, u * 0.19 + Y * 14.46, 0.019, 5, TILE);
        m.rod(u * 1.32 + Y * 11.66, u * 1.32 + Y * 13.48, 0.048, 6, DARK);
        let f = if !(8..=23).contains(&i) { GLOW } else { BRASS };
        m.panel(
            [
                u * 1.305 + Y * 11.78,
                w * 1.305 + Y * 11.78,
                w * 1.305 + Y * 13.37,
                u * 1.305 + Y * 13.37,
            ],
            f,
        );
        for h in [12.13, 13.1] {
            m.rod(u * 1.33 + Y * h, w * 1.33 + Y * h, 0.021, 5, DARK);
        }
    }
    for i in 0..8 {
        let t = i as f32 * TAU / 8.;
        let u = v(t.sin(), 0., t.cos());
        m.rod(u * 1.55 + Y * 9.92, u * 2.08 + Y * 10.91, 0.062, 6, IRON);
        if i % 2 == 0 {
            let q = Quat::euler(Y * (t.to_degrees() + 18.));
            let out = v(
                (t + 18_f32.to_radians()).sin(),
                0.,
                (t + 18_f32.to_radians()).cos(),
            );
            for (height, r, sz) in [(2.1, 2.12, 1.76), (5.9, 1.835, 0.8), (8.64, 1.633, 0.94)] {
                let p = out * r + Y * height;
                m.block(
                    p,
                    v(0.57, sz + 0.12, 0.23),
                    q,
                    if height < 5. { RED } else { PAINT },
                );
                m.block(p + out * 0.13, v(0.415, sz, 0.05), q, BLACK);
                m.block(p + out * 0.166, v(0.49, 0.045, 0.045), q, STEEL);
                m.block(p + out * 0.166, v(0.026, sz, 0.035), q, STEEL);
            }
        }
    }
    m.sphere(Y * 14.83, ONE * 0.131, 8, 12, BRASS);
    m.sphere(Y * 16.32, ONE * 0.059, 6, 8, GLOW);
    m
}
fn quarters() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(Y * (-0.55), v(4.4, 2.3, 3.1), STONE);
    m.cuboid(Y * 1.24, v(4.22, 2.3, 2.86), PAINT);
    for side in [-1., 1.] {
        m.block(
            v(0., 2.85, side * 0.78),
            v(4.65, 0.15, 1.92),
            Quat::euler(X * side * 31.),
            TILE,
        );
        for i in -12..=12 {
            let p = X * (i as f32 * 0.183);
            m.rod(p + Y * 3.4, p + v(0., 2.42, side * 1.62), 0.042, 5, RED);
        }
        m.panel(
            [
                v(side * 2.11, 2.39, 1.43),
                v(side * 2.11, 2.39, -1.43),
                v(side * 2.11, 3.27, -0.002),
                v(side * 2.11, 3.27, 0.002),
            ],
            PAINT,
        );
        for i in [-1., 1.] {
            let p = v(i * 1.27, 1.5, side * 1.44);
            m.cuboid(p, v(0.67, 0.89, 0.12), DARK);
            m.cuboid(p + Z * side * 0.08, v(0.47, 0.69, 0.076), GLOW);
            m.cuboid(p + Z * side * 0.12, v(0.042, 0.75, 0.05), BLACK);
            m.cuboid(p + Z * side * 0.12, v(0.55, 0.05, 0.05), BLACK);
        }
    }
    m.cuboid(v(0., 1.16, 1.47), v(0.85, 1.78, 0.1), RED);
    m.cuboid(v(-1.6, 3.2, 0.43), v(0.5, 1.96, 0.5), STONE);
    m.cuboid(v(-1.6, 4.17, 0.43), v(0.57, 0.12, 0.6), DARK);
    m
}

fn grass_cap() -> Mesh {
    let mut m = Mesh::default();
    let mut rng = Rng(9941);
    let mut a = 0.;
    let surface = |x: f32, z: f32| {
        9.55 - (x * 0.055).powi(2) * 2.12 - 0.18 * (z + 1.6).powi(2)
            + 0.19 * (x * 0.85 + z * 0.42).cos()
            + 0.12 * (x * 3.1 + z * 2.7).sin()
    };
    for row in 0..=48 {
        let d = row as f32 / 48.;
        for k in 0..=146 {
            let l = k as f32 / 146.;
            let x = (l - 0.5) * 39.;
            let z = (-7.4 + 10.55 * d + (x * 0.72).sin() * 0.5 * d + x.cos() * 0.28 * d)
                * ((1. - 0.81 * ((l - 0.5) * 2.).powi(2)).max(0.1));
            let h = surface(x, z) - ((d - 0.86) * 7.).max(0.).powi(2) * 3.;
            let f = Finish(v(0.49, 0.59, 0.33) * rng.range(0.8, 1.05), 0.);
            let i = m.vertex(v(x, h, z), Y, [l, d], f);
            if row != 0 && k != 0 {
                m.quad(i - 148, i - 1, i, i - 147);
            }
        }
    }
    m.normals();
    for _ in 0..750 {
        let x = rng.range(-14., 13.);
        let z = rng.range(-3., 1.37);
        let b = v(x, surface(x, z) - 0.07, z);
        a += 2.39996;
        for i in 0..6 {
            let (s, c) = (a + i as f32).sin_cos();
            let side = v(c, 0., s);
            let d = side.cross(Y);
            let pos = b + side * rng.range(0., 0.17);
            let h = rng.range(0.16, 0.57);
            let tip = pos + v(-0.15, h, 0.) + d * 0.083;
            let surface = Finish(v(0.53, 0.495, 0.206) * rng.range(0.66, 1.26), 5.);
            let j = m.vertex(pos - side * 0.037, Y, [0., 0.], surface);
            m.vertex(tip, Y, [0.5, 1.], surface);
            m.vertex(pos + side * 0.037, Y, [1., 0.], surface);
            m.tri(j, j + 1, j + 2);
        }
    }
    m
}
fn equipment() -> Mesh {
    let mut m = Mesh::default();
    // Telephone poles, line insulators and catenaries.
    let p = [
        v(-14., 8.17, -2.7),
        v(-8.1, 8.17, -2.2),
        v(-1.5, 9.52, -2.23),
        v(4.6, 9.1, -3.18),
    ];
    for &pos in &p {
        m.tube(pos - Y * 2., pos + Y * 4.4, 0.106, 0.074, 9, true, IRON);
        m.cuboid(pos + Y * 4.02, v(0.12, 0.12, 1.6), DARK);
        for side in [-1., 1.] {
            let t = pos + Y * 4.15 + Z * side * 0.58;
            m.rod(t - Y * 0.13, t + Y * 0.11, 0.048, 8, PAINT);
        }
    }
    for pair in p.windows(2) {
        for side in [-1., 1.] {
            let at = |s: f32| {
                pair[0].lerp(pair[1], s) + Y * (4.24 - 2.37 * s * (1. - s)) + Z * 0.58 * side
            };
            for k in 0..18 {
                m.rod(at(k as f32 / 18.), at((k + 1) as f32 / 18.), 0.015, 4, DARK);
            }
        }
    }
    let at = |i: f32| {
        v(
            -10. + i * 1.45,
            8.48 + 0.069 * i,
            0.71 - (i - 4.).max(0.) * 0.09,
        )
    };
    for i in 0..8 {
        let p = at(i as f32);
        m.rod(p - Y * 1.1, p + Y * 0.8, 0.051, 6, PAINT);
        if i > 0 {
            m.rod(p + Y * 0.77, at((i - 1) as f32) + Y * 0.77, 0.043, 5, PAINT);
            m.rod(p + Y * 0.43, at((i - 1) as f32) + Y * 0.43, 0.028, 5, DARK);
        }
    }
    m
}
fn main() -> Result<(), String> {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "games/windward".into());
    let dir = Path::new(&dir);
    let mut world = Level::new(VOID, 0);
    for file in ["headland.scmesh", "outcrop.scmesh"] {
        let b = std::fs::read(dir.join(file)).map_err(|e| e.to_string())?;
        let c = Catalog::parse(&b).map_err(|e| e.to_string())?;
        world.register(c.mesh(0, &b).map_err(|e| e.to_string())?)?;
    }
    let tower = world.register(tower())?;
    let house = world.register(quarters())?;
    let top = world.register(grass_cap())?;
    let rails = world.register(equipment())?;
    let s = &mut world.scene.settings;
    for (k, v) in [
        (SUN_AZ, 108.),
        (SUN_EL, 12.),
        (SUN_POWER, 8.52),
        (SKY, 0.),
        (SUN_WARMTH, 0.98),
        (CLOUDS, 1.),
        (FOG, 0.0048),
        (FOG_HEIGHT, 72.),
        (MIST, 0.082),
        (HAZE, 0.91),
        (SHAFTS, 0.24),
        (WATER_ON, 1.),
        (WATER, 0.2),
        (WAVES, 1.4),
        (WATER_RED, 0.046),
        (WATER_GREEN, 0.313),
        (WATER_BLUE, 0.37),
        (AMBIENT, 1.13),
        (EXPOSURE, -0.062),
        (CONTRAST, 1.24),
        (SATURATION, 1.09),
        (SHARPEN, 0.45),
        (WIND, 1.2),
        (BLOOM, 0.33),
        (VIGNETTE, 0.23),
        (FLY, 1.),
    ] {
        s[k] = v;
    }
    let mut add = |kind: u32, p: V3, rot: V3, size: V3, texture: i32, color: V3, glow: f32| {
        let mut a = Actor::new(kind, p);
        a.size = size;
        a.rot = rot;
        a.body = GHOST;
        a.mat = Surface {
            color,
            rough: 0.79,
            texture,
            glow,
            ..Default::default()
        };
        world.scene.spawn(a).unwrap()
    };
    add(top, ZERO, ZERO, ONE, 1, ONE, 0.);
    add(rails, ZERO, ZERO, ONE, -1, ONE, 0.);
    add(
        CUSTOM,
        v(0., -2.8, 0.),
        ZERO,
        v(1., 1.31, 1.3),
        0,
        v(0.91, 0.83, 0.77),
        0.,
    );
    add(
        CUSTOM,
        v(-18., -3., -17.),
        v(0., 51., -8.),
        v(1.34, 1.58, 1.13),
        0,
        ONE,
        0.,
    );
    add(
        CUSTOM,
        v(12., -5.7, -17.),
        v(0., -76., 3.),
        v(0.89, 1.23, 1.22),
        0,
        ONE,
        0.,
    );
    add(tower, v(4.15, 9.81, -0.79), Y * 7., ONE * 0.92, -1, ONE, 5.);
    for (p, d) in [(v(-1.65, 9.18, -0.83), 3.), (v(-6.48, 8.78, -1.75), -8.)] {
        add(
            house,
            p,
            Y * d,
            if d > 0. { ONE } else { v(0.88, 0.74, 0.91) },
            -1,
            ONE,
            0.67,
        );
    }
    for (x, y, z, h, rot) in [
        (-8.6, 2., 0.9, 6.1, 78.),
        (-6., 1.47, 1.08, 4.23, 31.),
        (-1.9, 1.45, 1.1, 5.6, -40.),
        (2.35, 1.3, 1.47, 5.7, 30.),
        (5.1, 1.67, 1., 5.81, 91.),
        (8.97, 1.7, -0.1, 6.7, 25.),
        (12., 2., -0.38, 6.14, 25.),
    ] {
        add(
            CUSTOM + 1,
            v(x, y, z),
            v(-16., rot, -9.),
            v(h * 0.8, h * 1.21, h * 0.67),
            0,
            v(0.8, 0.8, 0.71),
            0.,
        );
    }
    let mut rng = Rng(2491);
    // Each island uses the same streamed boulder at a different scale.
    for (x, z, h) in [
        (-128., -96., 68.),
        (-89., -151., 42.),
        (-11., -102., 14.),
        (5., -110., 12.),
        (-20., -100., 17.),
        (-136., -100., 43.),
        (-99., -122., 58.),
        (-171., -151., 48.),
        (-50., -69., 13.),
        (16., -1., 10.),
        (19., -4., 12.),
        (17., -6., 10.),
        (-17., -4., 8.),
        (-32., -9., 12.),
    ] {
        let k = if h > 30. { 1.17 } else { 0.87 };
        add(
            CUSTOM + 1,
            v(x, -0.22 * h, z),
            v(rng.range(-11., 11.), rng.range(0., 360.), 0.),
            v(h * k, h, h * 0.86),
            0,
            v(0.84, 0.81, 0.74),
            0.,
        );
    }
    for i in 0..29 {
        let x = rng.range(-22., 21.);
        let y = if i < 8 {
            rng.range(2., 6.1)
        } else {
            rng.range(0.84, 2.91)
        };
        let z = if x.abs() < 16. {
            rng.range(0.8, 4.6)
        } else {
            rng.range(1.9, 7.4)
        };
        add(
            CUSTOM + 1,
            v(x, -y * 0.32, z),
            v(rng.range(-8., 8.), rng.range(0., 360.), rng.range(-8., 8.)),
            v(y * 1.17, y, y * 0.83),
            0,
            v(0.81, 0.82, 0.85),
            0.,
        );
    }
    for (x, z, scale) in [
        (32., -9., 5.3),
        (25., -14., 6.5),
        (40., -26., 9.1),
        (26., -8., 3.9),
        (-26., -8., 9.2),
        (-40., -3., 13.4),
        (-36., 1., 4.7),
        (-33., 4., 5.2),
        (47., -19., 2.6),
    ] {
        add(
            CUSTOM + 1,
            v(x, -1.5, z),
            v(0., x * 18., 0.),
            v(scale, scale * 1.68, scale * 0.91),
            5,
            ONE,
            0.,
        );
    }
    world.scene.camera = Camera::new(v(21.3, 15.2, 45.9), v(-1.7, 11.38, -1.), 42.);
    let out = world.encode()?;
    std::fs::write(dir.join("windward.scw"), out).map_err(|e| e.to_string())?;
    Ok(())
}
