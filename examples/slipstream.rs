//! Offline geometry and level generator for the temporal study. The circuit
//! repeats a curved span. All positions are in metres, including the tyre radius.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh, BASE},
    noise::{fbm, Rng},
    scene::{field::*, finish::*, Actor, Camera, Surface, GHOST, HOVER},
    terrain::VOID,
};

const INK: Finish = Finish(v(0.041, 0.051, 0.069), 5.);
const RUBBER: Finish = Finish(v(0.075, 0.081, 0.093), 5.);
const SILVER: Finish = Finish(v(0.723, 0.747, 0.726), 2.);
const ALLOY: Finish = Finish(v(0.367, 0.415, 0.44), 2.);
const STEEL: Finish = Finish(v(0.13, 0.17, 0.189), 2.);
const SNOW: Finish = Finish(v(0.996, 0.981, 0.917), 5.);
const LIME: Finish = Finish(v(0.904, 0.974, 0.226), 5.);
const R: f32 = 65.;
const SECTORS: usize = 48;
const FRONT: f32 = -1.342;
const BACK: f32 = 1.362;
const TYRE: f32 = 0.344;

fn mat(c: V3, r: f32, m: f32) -> Surface {
    Surface {
        color: c,
        rough: r,
        metal: m,
        ..Default::default()
    }
}
fn arc_point(r: f32, a: f32, h: f32) -> V3 {
    v(r * a.cos() - R, h, -r * a.sin())
}
fn section(a: &[[f32; 4]], z: f32) -> [f32; 3] {
    let i = (a.partition_point(|p| p[0] < z).saturating_sub(1)).min(a.len() - 2);
    let s = a[i];
    let e = a[i + 1];
    let dt = e[0] - s[0];
    let u = ((z - s[0]) / dt).clamp(0., 1.);
    let prev = a[i.saturating_sub(1)];
    let next = a[(i + 2).min(a.len() - 1)];
    [1, 2, 3].map(|j| {
        let d0 = (e[j] - prev[j]) / (e[0] - prev[0]);
        let d1 = (next[j] - s[j]) / (next[0] - s[0]);
        s[j] + (e[j] - s[j]) * u * u * (3. - 2. * u) + dt * u * (1. - u) * (d0 * (1. - u) - d1 * u)
    })
}
#[path = "slipstream/city.rs"]
mod city;
#[path = "slipstream/curb.rs"]
mod curb;
#[path = "slipstream/razor.rs"]
mod razor;
#[path = "slipstream/signs.rs"]
mod signs;
#[path = "slipstream/storefront.rs"]
mod storefront;

fn road() -> Mesh {
    let mut m = Mesh::default();
    let len = TAU / SECTORS as f32;
    let at = |x, h, u| arc_point(R + x, u * len, h);
    for j in 0..9 {
        let a = j as f32 / 9.;
        let b = (j + 1) as f32 / 9.;
        let mut band =
            |x, z, y, f| m.panel([at(x, y, a), at(z, y, a), at(z, y, b), at(x, y, b)], f);
        band(-5., 5., 0., Finish(v(0.245, 0.267, 0.304), 0.));
        for s in [-1., 1.] {
            band(s * 4.12 - 0.071, s * 4.12 + 0.071, 0.005, SNOW);
            let c = if j % 3 == 2 {
                Finish(v(0.15, 0.43, 0.49), 5.)
            } else {
                SNOW
            };
            band(s * 4.48 - 0.256, s * 4.48 + 0.256, 0.006, c);
        }
        if j < 4 {
            for x in [-1.87, 1.87] {
                band(x - 0.052, x + 0.052, 0.004, SNOW);
            }
        }
        for s in [-1., 1.] {
            let x = s * 4.882;
            let col = Finish(v(0.631, 0.654, 0.666), 0.);
            m.panel(
                [at(x, 0., a), at(x, 0., b), at(x, 0.304, b), at(x, 0.304, a)],
                col,
            );
            m.panel(
                [
                    at(x, -0.595, b),
                    at(x, -0.595, a),
                    at(x, 0.304, a),
                    at(x, 0.304, b),
                ],
                col,
            );
            m.panel(
                [
                    at(x - s * 0.1, 0.304, a),
                    at(x + s * 0.11, 0.304, a),
                    at(x + s * 0.11, 0.304, b),
                    at(x - s * 0.1, 0.304, b),
                ],
                col,
            );
            for (height, r, material) in [
                (0.391, 0.03, STEEL),
                (0.592, 0.017, SILVER),
                (0.764, 0.037, ALLOY),
                (0.98, 0.017, SILVER),
            ] {
                m.rod(at(x, height, a), at(x, height, b), r, 5, material);
            }
            if j % 2 == 0 {
                m.rod(at(x, 0.304, a), at(x, 1.023, a), 0.038, 6, STEEL);
            }
        }
    }
    for side in [-1., 1.] {
        let x = side * 4.79;
        m.rod(at(x, 0.1, 0.), at(x, 1.03, 0.), 0.071, 9, ALLOY);
        m.rod(at(x, 0.856, 0.), at(x, 1.044, 0.), 0.076, 9, LIME);
        let p = at(side * 2.15, 0., 0.);
        m.tube(p - Y * 10., p - Y * 0.06, 0.77, 0.47, 12, true, ALLOY);
    }
    m
}
fn mast() -> Mesh {
    let mut m = Mesh::default();
    let beam = Finish(v(0.78, 0.227, 0.072), 5.);
    for s in [-1., 1.] {
        let a = v(5.25 * s, -1., 0.);
        let b = v(3.19 * s, 7.86, 0.);
        m.tube(a, b, 0.29, 0.206, 8, true, beam);
        m.tube(b, v(0., 10.4, 0.), 0.206, 0.164, 8, true, beam);
        m.rod(
            v(5.25 * s, -1., 0.),
            v(5.25 * s, -11., 0.),
            0.385,
            10,
            ALLOY,
        );
        for sign in [-1., 1.] {
            for i in 1..=5 {
                let u = sign * i as f32 * 0.041;
                let end = arc_point(R + 5.23 * s, u, 0.);
                m.rod(b - Y * (i as f32 * 0.283), end, 0.026, 6, STEEL);
            }
        }
    }
    m.cuboid(v(0., 7.08, 0.), v(6.7, 0.315, 0.381), beam);
    m.cuboid(v(0., 6.903, 0.), v(5.8, 0.059, 0.19), ALLOY);
    m
}
fn ridges() -> Mesh {
    let mut m = Mesh::default();

    let stride = 385;
    for ring in 0..=50 {
        let r = ring as f32 * 3.25 + 105.;
        let mut rng = Rng(4938 + ring * 997);
        let seam = rng.0;
        for i in 0..stride {
            if i == stride - 1 {
                rng.0 = seam;
            }
            let a = TAU * (i % (stride - 1)) as f32 / (stride - 1) as f32;
            let p = arc_point(r, a, 0.);
            let low = fbm(p.x * 0.016, p.z * 0.016, 6);
            let h = (PI * ring as f32 / 50.).sin() * (30. + 49. * low + 14. * (a * 11.).cos())
                + 6. * (a * 5.).sin()
                + rng.range(-2., 2.)
                - 12.;
            let snow = smooth(24., 38., h - 6. * low);
            let c = v(0.246, 0.282, 0.347).lerp(v(0.79, 0.885, 0.931), snow);
            let n = m.vertex(p + Y * h, Y, [0., 0.], Finish(c, 0.));
            if ring > 0 && i > 0 {
                m.quad(n - stride - 1, n - 1, n, n - stride);
            }
        }
    }
    m.normals();
    m
}
fn build(night: bool) -> Result<Level, String> {
    let mut level = Level::new(VOID, 2);
    let skin = level.register(razor::shell())?;
    let glass = level.register(razor::windows())?;
    let lamps = level.register(razor::trim())?;
    let disc = level.register(razor::turbine())?;
    for (i, k) in [
        (SUN_AZ, 159.),
        (SUN_EL, 22.),
        (SUN_POWER, 7.),
        (SUN_WARMTH, 0.95),
        (SKY, 0.),
        (AMBIENT, 1.),
        (WATER, -8.),
        (WATER_ON, 1.),
        (WAVES, 1.),
        (CLOUDS, 0.5),
        (FOG, 0.006),
        (FOG_HEIGHT, 28.),
        (HAZE, 0.85),
        (MIST, 0.1),
        (EXPOSURE, -0.1),
        (BLOOM, 0.17),
        (CONTRAST, 1.12),
        (SATURATION, 1.05),
        (SHARPEN, 0.4),
        (WIND, 0.),
        (FLY, 1.),
    ] {
        level.scene.settings[i] = k;
    }
    let rim = Surface {
        glow: 1.75,
        ..mat(ONE, 0.27, 0.62)
    };
    for (i, (kind, p, finish)) in [
        (skin, ZERO, mat(ONE, 0.22, 0.54)),
        (glass, ZERO, mat(v(0.024, 0.059, 0.096), 0.095, 0.65)),
        (
            lamps,
            ZERO,
            Surface {
                glow: 4.2,
                ..mat(ONE, 0.21, 0.)
            },
        ),
        (disc, v(-0.856, TYRE, FRONT), rim),
        (disc, v(0.856, TYRE, FRONT), rim),
        (disc, v(-0.899, TYRE, BACK), rim),
        (disc, v(0.899, TYRE, BACK), rim),
    ]
    .into_iter()
    .enumerate()
    {
        let mut a = Actor::new(kind, p);
        a.id = 49001 + i as u32;
        use schwartz::scene::{CONTACT_SHADOW, PROBE_ANCHOR, PROBE_OMIT, ROLLER};
        a.flags |= match i {
            0 => PROBE_ANCHOR | CONTACT_SHADOW,
            1 | 2 => PROBE_OMIT,
            _ => PROBE_OMIT | CONTACT_SHADOW | ROLLER,
        };
        a.body = GHOST;
        a.mat = finish;
        a.action = HOVER;
        a.speed = 0.;
        a.amplitude = 0.;
        a.range = 0.05;
        level.scene.spawn(a)?;
    }
    if night {
        city::district(&mut level)?;
        return Ok(level);
    }
    let span = level.register(road())?;
    let tower = level.register(mast())?;
    let rock = level.register(ridges())?;
    let mut fixed = |kind, p, yaw, s| -> Result<(), String> {
        let mut a = Actor::new(kind, p);
        a.mat = s;
        a.body = GHOST;
        a.rot = Y * yaw;
        level.scene.spawn(a)?;
        Ok(())
    };
    for i in 0..SECTORS {
        let degrees = 360. * i as f32 / SECTORS as f32;
        let p = arc_point(R, degrees.to_radians(), 0.);
        fixed(
            span,
            p,
            degrees,
            Surface {
                texture: LIMESTONE,
                ..mat(ONE, 0.79, 0.)
            },
        )?;
        if i % 6 == 4 {
            fixed(tower, p, degrees, mat(ONE, 0.44, 0.16))?;
        }
    }
    fixed(
        rock,
        ZERO,
        0.,
        Surface {
            texture: SANDSTONE,
            ..mat(ONE, 0.85, 0.)
        },
    )?;
    level.scene.camera = Camera::new(v(4.1, 1.19, -5.7), v(-0.78, 0.44, -0.54), 36.);
    Ok(level)
}
fn main() -> Result<(), String> {
    let out = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "slipstream.scw".into());
    let night = std::env::args_os().nth(2).is_some_and(|s| s == "--night");
    std::fs::write(out, build(night)?.encode()?).map_err(|e| e.to_string())
}
#[test]
fn circuit() {
    let l = build(false).unwrap();
    let bytes = l.encode().unwrap();
    assert!(bytes.len() < 8 * 1024 * 1024);
    for i in 0..7 {
        let a = &l.scene.actors[i];
        assert_eq!(a.id, 49001 + i as u32);
        assert_eq!(a.action, HOVER);
    }
}
#[test]
fn night_circuit() {
    let l = build(true).unwrap();
    assert_eq!(l.scene.settings[WATER_ON], 2.);
    assert!(l.scene.settings[MOTES] > 0.);
    for (i, a) in l.scene.actors.iter().take(11).enumerate() {
        if i < 7 {
            assert_eq!(a.id, 49001 + i as u32);
        } else {
            assert_eq!(a.kind, schwartz::scene::kind::POINT);
            assert_eq!(a.id, 49101 + (i as u32 - 7));
        }
    }
    let bytes = l.encode().unwrap();
    assert!(bytes.len() < 24 * 1024 * 1024);
    let restored = Level::decode(&bytes).unwrap();
    assert_eq!(restored.scene.actors.len(), l.scene.actors.len());
}
