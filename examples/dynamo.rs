//! Cutaway generator. Each Finish carries a fallback colour and a graph style.
//! See docs/materials.md for the shader definitions and build commands.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh},
    scene::{field, kind, Actor, Camera, GHOST},
    terrain::VOID,
};
use std::path::PathBuf;

const CASE: Finish = Finish(v(0.13, 0.16, 0.19), 16.);
const COPPER: Finish = Finish(v(0.81, 0.4, 0.2), 17.);
const CERAMIC: Finish = Finish(v(0.86, 0.83, 0.77), 18.);
const NICKEL: Finish = Finish(v(0.55, 0.62, 0.66), 19.);
const LIGHT: Finish = Finish(v(0.04, 0.71, 0.87), 20.);
const HAZARD: Finish = Finish(v(0.98, 0.62, 0.12), 21.);
const GASKET: Finish = Finish(v(0.065, 0.07, 0.08), 5.);

fn generator() -> Mesh {
    let mut m = Mesh::default();
    let lathe = |m: &mut Mesh, radius, width, z, depth, finish| {
        m.arc(radius, width, z, depth, 0., TAU, 96, finish);
    };
    m.rod(-Z * 0.91, Z * 0.08, 1.09, 96, CASE);
    // Laminated rear stack, bolted face plate and recessed contact rings.
    for i in 0..10 {
        lathe(&mut m, 1.145, 0.18, -0.91 + 0.052 * i as f32, 0.035, CASE);
    }
    for (r, w, z, h, finish) in [
        (1.1, 0.13, -0.97, 0.09, NICKEL),
        (1.19, 0.13, -0.38, 0.12, COPPER),
        (1.11, 0.12, 0.39, 0.15, NICKEL),
        (1.02, 0.08, 0.393, 0.10, GASKET),
        (0.97, 0.04, 0.354, 0.055, COPPER),
        (0.919, 0.038, 0.326, 0.049, LIGHT),
        (0.80, 0.18, 0.21, 0.055, CASE),
        (0.72, 0.063, 0.384, 0.073, NICKEL),
        (0.65, 0.08, 0.345, 0.094, GASKET),
        (0.582, 0.029, 0.302, 0.035, LIGHT),
    ] {
        lathe(&mut m, r, w, z, h, finish);
    }
    for i in 0..12 {
        let t = (i as f32 + 0.5) * TAU / 12.;
        let dir = v(t.cos(), t.sin(), 0.);
        let rot = Quat::axis(Z, t);
        m.arc(
            1.175,
            0.193,
            0.026,
            0.672,
            t - 0.236,
            t + 0.236,
            10,
            CERAMIC,
        );
        m.arc(1.227, 0.067, 0.367, 0.049, t - 0.22, t + 0.22, 10, CERAMIC);
        m.arc(0.874, 0.13, 0.292, 0.081, t - 0.225, t + 0.225, 10, CASE);
        // The narrow copper bundles sit below the outer steel rim.
        for j in -5..=5 {
            let at = t + j as f32 * 0.036;
            m.arc(0.815, 0.117, 0.37, 0.071, at - 0.014, at + 0.014, 1, COPPER);
        }
        m.block(dir * 1.04 + Z * 0.41, v(0.20, 0.091, 0.133), rot, CASE);
        m.rod(
            dir * 1.044 + Z * 0.47,
            dir * 1.044 + Z * 0.51,
            0.038,
            8,
            NICKEL,
        );
        m.rod(
            dir * 1.044 + Z * 0.509,
            dir * 1.044 + Z * 0.514,
            0.018,
            6,
            GASKET,
        );
        for sign in [-1., 1.] {
            let u = t + sign * 0.173;
            let at = v(u.cos(), u.sin(), 0.) * 1.117;
            m.rod(at + Z * 0.463, at + Z * 0.485, 0.021, 8, CASE);
        }
        // Exposed, swept blades leave some of the interior in shadow.
        let a = dir * 0.421 + Z * 0.353;
        m.block(a, v(0.275, 0.048, 0.20), rot * Quat::axis(Z, -0.43), NICKEL);
        m.arc(
            1.10,
            0.031,
            0.471,
            0.021,
            t - 0.123,
            t + 0.123,
            4,
            if i % 3 == 0 { LIGHT } else { COPPER },
        );
    }
    m.rod(Z * 0.085, Z * 0.437, 0.319, 80, CASE);
    lathe(&mut m, 0.283, 0.041, 0.448, 0.052, COPPER);
    lathe(&mut m, 0.219, 0.065, 0.443, 0.062, NICKEL);
    m.rod(Z * 0.421, Z * 0.499, 0.175, 12, CASE);
    m.rod(Z * 0.497, Z * 0.509, 0.096, 12, LIGHT);
    // Side heat exchangers and maintenance conduits.
    for sign in [-1., 1.] {
        let x = sign * 1.437;
        m.cuboid(v(x, 0., -0.28), v(0.58, 1.35, 1.05), CASE);
        m.cuboid(v(x, 0., 0.269), v(0.43, 1.23, 0.066), NICKEL);
        m.cuboid(v(x, 0., 0.314), v(0.37, 1.16, 0.059), GASKET);
        for i in 0..16 {
            m.cuboid(
                v(x, -0.52 + i as f32 * 0.066, 0.351),
                v(0.29, 0.026, 0.048),
                CASE,
            );
        }
        for dx in [-0.192, 0.192] {
            for y in [-0.59, 0.59] {
                m.rod(v(x + dx, y, 0.302), v(x + dx, y, 0.323), 0.015, 8, CASE);
            }
        }
        for y in [-0.75, 0.75] {
            m.cuboid(v(x, y, -0.22), v(0.67, 0.13, 1.10), CERAMIC);
            m.cuboid(v(x, y, 0.35), v(0.605, 0.023, 0.047), LIGHT);
        }
        for i in 0..4 {
            let z = 0.132 - 0.23 * i as f32;
            m.rod(
                v(sign * 1.747, -1.23, z),
                v(sign * 1.747, 0.707, z),
                0.073,
                16,
                COPPER,
            );
            for y in [-0.59, 0., 0.59] {
                m.rod(
                    v(sign * 1.747, y - 0.034, z),
                    v(sign * 1.747, y + 0.034, z),
                    0.087,
                    16,
                    NICKEL,
                );
            }
        }
        m.cuboid(v(x, -1.019, -0.26), v(0.49, 0.41, 0.97), CASE);
    }
    m.cuboid(v(0., -1.339, -0.17), v(3.91, 0.227, 1.89), CASE);
    m.cuboid(v(0., -1.473, -0.17), v(4.04, 0.049, 1.94), NICKEL);
    for x in [-1.87, -1.75, 1.75, 1.87] {
        m.rod(v(x, -1.336, 0.775), v(x, -1.336, 0.802), 0.034, 6, NICKEL);
    }
    m.cuboid(v(0., -1.336, 0.79), v(3.40, 0.12, 0.022), HAZARD);
    m
}

// Continuous studio sweep to avoid a hard horizon crossing the cutaway.
fn studio() -> Mesh {
    let mut m = Mesh::default();
    for row in 0..=26 {
        let t = ((row as f32 - 1.) / 24.).clamp(0., 1.);
        let (sn, cs) = (t * TAU * 0.25).sin_cos();
        let y = if row == 26 {
            10.
        } else {
            -1.498 + 2. * (1. - cs)
        };
        let z = if row == 0 { 13. } else { -1.6 - 2. * sn };
        let tint = v(0.20, 0.235, 0.274) * (1. - t) + v(0.068, 0.10, 0.138) * t;
        let i = m.vertex(v(-14., y, z), v(0., cs, sn), [0., t], Finish(tint, 0.));
        m.vertex(v(14., y, z), v(0., cs, sn), [1., t], Finish(tint, 0.));
        if row > 0 {
            m.quad(i - 2, i - 1, i + 1, i);
        }
    }
    m
}

fn scene(swatch: bool) -> Result<Level, String> {
    let mut level = Level::new(VOID, 0);
    let mesh = if swatch {
        // Exactly 128 pixels per metre at 1024 x 384. Row two tests
        // minification. Row three reserves additional styles for tests.
        let mut m = Mesh::default();
        for row in 0..3 {
            for i in 0..8 {
                let x = i as f32 - 3.5;
                let y = 1. - row as f32;
                let style = match row {
                    0 => [16., 17., 18., 19., 20., 21., 2., 0.][i],
                    1 => 21.,
                    _ => 22. + i as f32,
                };
                let k = m.verts.len();
                m.panel(
                    [
                        v(x - 0.438, y - 0.438, 0.),
                        v(x + 0.438, y - 0.438, 0.),
                        v(x + 0.438, y + 0.438, 0.),
                        v(x - 0.438, y + 0.438, 0.),
                    ],
                    Finish(v(0.3, 0.52, 0.76), style),
                );
                if row == 1 {
                    for point in &mut m.verts[k..] {
                        point.uv[0] *= (1 << i) as f32;
                    }
                }
            }
        }
        m
    } else {
        generator()
    };
    let kind = level.register(mesh)?;
    let mut rotor = Actor::new(kind, ZERO);
    rotor.mat.color = ONE;
    rotor.body = GHOST;
    if !swatch {
        let mut backdrop = Actor::new(level.register(studio())?, ZERO);
        backdrop.mat.color = ONE;
        backdrop.mat.rough = 0.38;
        backdrop.mat.metal = 0.18;
        backdrop.body = GHOST;
        level.scene.spawn(backdrop)?;
    }
    let s = &mut level.scene;
    s.spawn(rotor)?;
    s.settings[field::FLY] = 1.;
    s.settings[field::FOG] = 0.;
    s.settings[field::SHAFTS] = 0.;
    if swatch {
        s.camera = Camera::new(Z * 6., ZERO, 2. * 0.25f32.atan().to_degrees());
        return Ok(level);
    }
    s.camera = Camera::new(v(2.45, 1.14, 5.68), v(0., -0.297, 0.), 35.);
    for (key, value) in [
        (field::SUN_AZ, -146.),
        (field::SUN_EL, 36.),
        (field::SUN_POWER, 4.2),
        (field::AMBIENT, 0.70),
        (field::EXPOSURE, -0.26),
        (field::BLOOM, 0.21),
        (field::AO, 1.22),
        (field::BOUNCE, 0.48),
        (field::VIGNETTE, 0.45),
    ] {
        s.settings[key] = value;
    }
    for (at, color, candela) in [
        (v(1.8, 2.4, -1.4), v(0.23, 0.73, 1.), 27.),
        (v(-2.3, -0.1, 1.65), v(1., 0.54, 0.22), 8.1),
        (v(2.9, 1.23, 1.65), v(0.74, 0.89, 1.), 8.3),
    ] {
        let mut lamp = Actor::new(kind::POINT, at);
        lamp.mat.glow = candela;
        lamp.mat.color = color;
        lamp.range = 6.;
        s.spawn(lamp)?;
    }
    Ok(level)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist/dynamo"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("dynamo.scw"), scene(false)?.encode()?)?;
    #[cfg(feature = "clusters")]
    {
        let swatches = scene(true)?;
        std::fs::write(dir.join("swatches.scw"), swatches.encode()?)?;
        std::fs::write(
            dir.join("swatches.scmesh"),
            schwartz::cluster::build(&swatches.meshes[0])?,
        )?;
    }
    Ok(())
}
