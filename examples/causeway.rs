//! Two identical transit viaducts 786,432 metres apart. The same custom mesh
//! library is shared by the directory and all payloads. The camera route and
//! delayed reader are in tests/showcase/causeway.mjs.
use schwartz::{
    level::Level,
    math::{v, Quat, ONE, V3, X, Y, Z, ZERO},
    mesh::{Finish, Mesh, ICE, IRON, IVORY, LIGHT, ORANGE, RUBBER, STEEL},
    partition::{cook_with_level, Cell},
    scene::{field, kind::BOX, Actor, Camera, Surface, GHOST, NO_SHADOW},
    terrain::VOID,
};

const OXIDE: Finish = Finish(v(0.08, 0.19, 0.22), 2.);
const MIDNIGHT: Finish = Finish(v(0.025, 0.046, 0.071), 5.);

fn truss() -> Mesh {
    let mut m = Mesh::default();
    for s in [-1., 1.] {
        let x = s * 4.5;
        let foot = v(x, 0., 0.);
        for (z, r, material) in [
            (-0.49, 0.07, OXIDE),
            (0.49, 0.07, OXIDE),
            (0.58, 0.035, LIGHT),
        ] {
            let from = foot * 0.89 + Y * 3.6 + Z * z;
            m.rod(from, from + v(-s * 1.98, 2.1, 0.), r, 8, material);
        }
        m.block(
            foot + v(-s * 0.94, 4.62, 0.),
            v(0.36, 3.54, 0.92),
            Quat::axis(Z, s * 0.76),
            IVORY,
        );
        m.cuboid(foot + v(0., 2.8, 0.), v(1., 0.38, 1.3), OXIDE);
        m.cuboid(foot + v(0., 1.18, 0.), v(1.02, 0.54, 1.1), ORANGE);
        m.cuboid(foot + v(0., 1.18, 0.), v(1.03, 0.066, 1.11), LIGHT);
        m.cuboid(foot + v(-s * 0.24, 2.1, 0.53), v(0.12, 1., 0.1), ICE);
        for side in [-1., 1.] {
            let p = foot + v(side * 0.26, 3.4, 0.49);
            m.rod(p - Y * 0.3, p + Y * 2., 0.047, 8, IRON);
        }
        for y in [0.46, 0.79, 1.04] {
            let p = foot + v(-s * 0.45, y, 0.);
            m.rod(
                p - Z * 8.,
                p + Z * 8.,
                0.046,
                8,
                if y > 1. { STEEL } else { OXIDE },
            );
        }
        for j in -4..4 {
            let z = j as f32 * 2. + 1.;
            m.cuboid(v(s * 4.04, 0.6, z), v(0.09, 1., 0.12), IRON);
            m.cuboid(v(s * 3.62, 0.012, z), v(0.12, 0.022, 1.75), IVORY);
            m.cuboid(v(s * 1.72, 0.012, z), v(0.083, 0.022, 1.95), LIGHT);
            m.cuboid(v(s * 2.99, 0.012, z), v(0.26, 0.022, 1.7), OXIDE);
        }
        for dx in [-0.54, 0.53] {
            let p = v(x + dx, 6.54, 0.);
            m.rod(p - Z * 8., p + Z * 8., 0.18, 12, IRON);
            for z in [-6., -2., 2., 6.] {
                m.cuboid(p + Z * z, v(0.45, 0.53, 0.36), IVORY);
            }
        }
        m.cuboid(v(0., 6.04, s * 0.42), v(4.5, 0.31, 0.23), OXIDE);
        m.cuboid(v(0., 5.87, s * 0.42), v(4.1, 0.085, 0.28), ICE);
        m.cuboid(v(s * 1.4, 0.004, 0.), v(0.36, 0.01, 16.), IRON);
        m.cuboid(v(s * 1.4, 0.028, 0.), v(0.17, 0.05, 16.), STEEL);
    }
    m
}

// Framed inspection carriage. Its pivot moves along the centre conductor.
fn carriage() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(ZERO, v(2.12, 1.36, 3.1), ORANGE);
    m.cuboid(Y * 0.19, v(2.22, 0.69, 3.18), MIDNIGHT);
    m.cuboid(Y * 0.72, v(2.26, 0.14, 3.26), IVORY);
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let p = v(s * 1.04, -0.46, t * 1.07);
            m.cuboid(p, v(0.74, 0.72, 0.92), OXIDE);
            m.tube(p - X * 0.42, p + X * 0.42, 0.4, 0.4, 18, true, RUBBER);
            m.tube(p - X * 0.44, p + X * 0.44, 0.24, 0.24, 18, true, STEEL);
            m.tube(p - X * 0.45, p + X * 0.45, 0.15, 0.15, 18, true, ORANGE);
        }
        let p = v(s * 0.74, -0.28, 1.54);
        m.cuboid(p, v(0.52, 0.22, 0.22), RUBBER);
        m.cuboid(p + Z * 0.12, v(0.4, 0.09, 0.06), ICE);
        m.cuboid(
            v(s * 0.53, 0.18, 1.6),
            v(0.98, 0.51, 0.03),
            Finish(v(0.04, 0.24, 0.34), 2.),
        );
        m.cuboid(v(s * 1.06, 0.21, 0.44), v(0.152, 0.76, 0.09), ORANGE);
    }
    for i in -3..=3 {
        m.cuboid(
            v(i as f32 * 0.095, -0.27, 1.57),
            v(0.044, 0.24, 0.038),
            IRON,
        );
    }
    for s in [-1., 1.] {
        m.rod(
            v(s * 0.85, 0.63, 1.53),
            v(s * 1.04, -0.52, 1.55),
            0.041,
            8,
            STEEL,
        );
        m.cuboid(v(s * 0.78, 0.59, 1.56), v(0.38, 0.08, 0.12), LIGHT);
        m.cuboid(v(s * 1.18, 0.26, 1.31), v(0.21, 0.24, 0.18), RUBBER);
        m.cuboid(v(s * 0.51, 0.23, 1.622), v(0.88, 0.038, 0.016), OXIDE);
        m.rod(
            v(s * 0.8, 0.81, -1.),
            v(s * 0.8, 0.81, 1.),
            0.042,
            8,
            RUBBER,
        );
    }
    m.cuboid(Z * 1.63 - Y * 0.54, v(2.16, 0.13, 0.18), STEEL);
    m.cuboid(Y * 0.91, v(0.87, 0.13, 0.45), LIGHT);
    m
}

fn box_actor(pos: V3, size: V3, tint: V3) -> Actor {
    Actor {
        size,
        mat: Surface {
            color: tint,
            metal: 0.22,
            rough: 0.48,
            ..Surface::default()
        },
        ..Actor::new(BOX, pos)
    }
}
fn paired(c: &mut Cell, mut a: Actor) -> Result<(), String> {
    a.id = c.push(a)?;
    c.proxy(a)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("Pass a .scw and .scpart output")?;
    let pack = args.next().ok_or("Pass a .scw and .scpart output")?;
    if path == pack || args.next().is_some() {
        return Err("Expected two distinct outputs".into());
    }
    let mut level = Level::new(VOID, 0);
    let span = level.register(truss())?;
    let cab = level.register(carriage())?;
    level.scene.camera = Camera::new(v(-1.25, 1.85, 4.), v(0., 2.22, -9.), 54.);
    for (field, val) in [
        (field::SUN_AZ, -118.),
        (field::SUN_EL, 24.),
        (field::SUN_POWER, 9.2),
        (field::SKY, 0.3),
        (field::FOG, 0.007),
        (field::HAZE, 0.67),
        (field::SUN_WARMTH, 1.),
        (field::CLOUDS, 0.8),
        (field::BLOOM, 0.3),
        (field::AMBIENT, 0.77),
        (field::EXPOSURE, -0.35),
        (field::CONTRAST, 1.16),
        (field::BOUNCE, 0.61),
        (field::SATURATION, 1.11),
        (field::VIGNETTE, 0.18),
    ] {
        level.scene.settings[field] = val;
    }
    let mut cells = Vec::new();
    for base in [0, 49152] {
        for z in -10..=1 {
            let center = v((base * 16) as f32, 0., (z * 16 + 8) as f32);
            let mut c = Cell::new(base, z);
            // The six structural pieces are the safe support prefix. Both
            // tiers use exactly the same transform and physics material.
            paired(
                &mut c,
                box_actor(center - Y * 0.4, v(10., 0.8, 16.), v(0.27, 0.34, 0.39)),
            )?;
            paired(
                &mut c,
                box_actor(center + Y * 6.2, v(10.3, 0.69, 0.84), IVORY.0),
            )?;
            for s in [-1., 1.] {
                paired(
                    &mut c,
                    box_actor(center + v(s * 4.5, 2.95, 0.), v(0.8, 5.9, 0.91), IVORY.0),
                )?;
                paired(
                    &mut c,
                    box_actor(center + v(s * 4.25, 0.14, 0.), v(0.52, 0.3, 16.), OXIDE.0),
                )?;
            }
            // The luminaire and carriage cast shadows without blocking the
            // entire span. Carriage identity is local ID 8 in either district.
            let mut luminaire =
                box_actor(center + Y * 5.79, v(4.09, 0.12, 0.71), v(0.35, 0.86, 1.));
            luminaire.body = GHOST;
            luminaire.mat.glow = 3.4;
            luminaire.range = 10.;
            paired(&mut c, luminaire)?;
            if z == -1 {
                let mut cab = Actor::new(cab, center + v(0., 0.91, 3.));
                cab.body = GHOST;
                cab.mat.color = ONE;
                paired(&mut c, cab)?;
            }
            let mut trim = Actor::new(span, center);
            trim.body = GHOST;
            trim.mat.color = ONE;
            trim.flags = NO_SHADOW;
            paired(&mut c, trim)?;
            // Small, non-colliding stop markers are payload-only details.
            for j in -3..=3 {
                let mut paint = box_actor(
                    center + v(0., 0.006, j as f32 * 2.),
                    v(0.083, 0.01, 0.62),
                    IVORY.0,
                );
                paint.flags = NO_SHADOW;
                paint.body = GHOST;
                c.push(paint)?;
            }
            cells.push(c);
        }
    }
    std::fs::write(path, level.encode()?).map_err(|e| e.to_string())?;
    std::fs::write(pack, cook_with_level(16., &cells, &level)?).map_err(|e| e.to_string())
}
