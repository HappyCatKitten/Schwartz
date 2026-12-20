//! Lightwalk. Two elevated galleries, lit almost entirely by emissive geometry.
//! The central aisle stays clear for the repeatable 72 m out-and-back route.
use schwartz::{
    level::Level,
    math::{v, ONE, V3, ZERO},
    mesh::{Mesh, BASE},
    scene::{field, kind::*, Actor, Camera, Scene, Surface, GHOST},
    terrain::VOID,
};

fn finish(color: V3, metal: f32, rough: f32) -> Surface {
    Surface {
        color,
        metal,
        rough,
        ..Surface::default()
    }
}

fn neon(color: V3, glow: f32) -> Surface {
    Surface {
        color,
        glow,
        rough: 0.34,
        ..Surface::default()
    }
}

fn gallery(scene: &mut Scene, origin: V3, hoop: u32, distant: bool) -> Result<(), String> {
    let mut put = |kind, point: V3, size: V3, mat: Surface| {
        let mut a = Actor::new(kind, origin + point);
        a.size = size;
        a.body = GHOST;
        a.mat = mat;
        a.range = 0.05; // Negligible direct influence beyond the emitter.
        scene.spawn(a)
    };
    let pale = finish(v(0.82, 0.83, 0.87), 0.02, 0.56);
    let dark = finish(v(0.092, 0.123, 0.16), 0.34, 0.35);
    let brass = finish(v(0.89, 0.59, 0.28), 0.71, 0.24);
    let chrome = finish(v(0.82, 0.89, 0.98), 0.95, 0.125);
    let floor = finish(v(0.39, 0.47, 0.53), 0.12, 0.23);
    let warm = if distant {
        v(0.74, 0.07, 0.55)
    } else {
        v(1., 0.24, 0.043)
    };
    let cool = if distant {
        v(0.02, 1., 0.42)
    } else {
        v(0.045, 0.57, 1.)
    };
    let pearl = neon(v(0.95, 0.97, 1.), 1.65);
    let (bays, mid, length) = if distant {
        (3, -6., 36.)
    } else {
        (9, -42., 108.)
    };
    put(BOX, v(0., -0.18, mid), v(11., 0.36, length), floor)?;
    put(BOX, v(0., 6.15, mid), v(11., 0.3, length), dark)?;
    for side in [-1., 1.] {
        put(BOX, v(side * 5.25, 3., mid), v(0.36, 6., length), pale)?;
        put(
            BOX,
            v(side * 1.67, 0.009, mid),
            v(0.07, 0.015, length),
            brass,
        )?;
        put(
            BOX,
            v(side * 1.78, 0.017, mid),
            v(0.024, 0.021, length),
            pearl,
        )?;
        put(BOX, v(side * 4.86, 0.27, mid), v(0.42, 0.54, length), dark)?;
        put(BOX, v(side * 4.87, 5.7, mid), v(0.39, 0.6, length), dark)?;
    }

    for i in 0..bays {
        let z = 6. - 12. * i as f32;
        let hue = if i % 2 == 0 { warm } else { cool };
        let alt = if i % 2 == 0 { cool } else { warm };
        // Suspended light fins, a dropped ceiling and flush pavement joints.
        put(BOX, v(0., 5.72, z), v(2.2, 0.3, 9.), dark)?;
        for j in -2..=2 {
            put(
                BOX,
                v(0., 5.55, z + 1.6 * j as f32),
                v(1.76, 0.12, 0.41),
                pearl,
            )?;
        }
        for j in -1..=1 {
            put(
                BOX,
                v(0., 0.006, z + 4. * j as f32),
                v(10.2, 0.009, 0.036),
                dark,
            )?;
        }
        for side in [-1., 1.] {
            let c = if side < 0. { hue } else { alt };
            let x = side * 3.1;
            // Each luminous cove has a deep bronze surround and a raised sill.
            put(BOX, v(side * 4.98, 2.88, z), v(0.25, 4.7, 7.8), brass)?;
            put(
                BOX,
                v(side * 4.8, 2.87, z),
                v(0.22, 4.36, 7.45),
                neon(c, 1.27),
            )?;
            for j in -4..=4 {
                put(
                    BOX,
                    v(side * 4.58, 2.93, z + j as f32 * 0.81),
                    v(0.34, 4.75, 0.105),
                    dark,
                )?;
            }
            for end in [-1., 1.] {
                let w = z + end * 4.52;
                put(BOX, v(side * 4.42, 2.93, w), v(1.29, 5.86, 0.83), dark)?;
                put(
                    BOX,
                    v(side * 3.78, 3., w),
                    v(0.075, 4.81, 0.3),
                    neon(c, 3.8),
                )?;
                put(BOX, v(side * 2.88, 5.46, w), v(3.13, 0.72, 0.78), dark)?;
                put(
                    BOX,
                    v(side * 2.87, 5.07, w),
                    v(2.73, 0.07, 0.37),
                    neon(c, 2.2),
                )?;
            }
            for (height, diameter, thickness, mat) in [
                (0.095, 2.44, 0.19, dark),
                (0.216, 2.32, 0.056, brass),
                (0.542, 1.97, 0.61, pale),
                (0.87, 2.17, 0.08, dark),
                (0.93, 2.02, 0.065, neon(c, 2.4)),
                (1.005, 2.16, 0.08, brass),
            ] {
                put(
                    CYLINDER,
                    v(x, height, z),
                    v(diameter, thickness, diameter),
                    mat,
                )?;
            }
            let center = v(x, 2.48, z);
            for (r, mat) in [(1.33, brass), (1.24, neon(c, 4.5)), (1.13, chrome)] {
                put(hoop, center, ONE * r, mat)?;
            }
            put(
                SPHERE,
                center,
                ONE * 1.78,
                if side < 0. { pale } else { chrome },
            )?;
        }
    }
    let end = mid - 0.5 * length;
    put(BOX, v(0., 3., end), v(11., 6., 0.34), dark)?;
    for (r, mat) in [
        (2.95, brass),
        (2.76, neon(cool, 4.)),
        (2.55, brass),
        (2.42, neon(warm, 3.2)),
    ] {
        put(hoop, v(0., 3., end + 0.25), ONE * r, mat)?;
    }
    put(SPHERE, v(0., 3., end + 0.8), ONE * 3.08, chrome)?;
    Ok(())
}

fn main() -> Result<(), String> {
    let mut level = Level::new(VOID, 0);
    let mut rim = Mesh::default();
    rim.torus(ZERO, 1., 0.029, 80, 10, BASE);
    let hoop = level.register(rim)?;
    let scene = &mut level.scene;
    scene.camera = Camera::new(v(0., 1.78, 0.), v(0., 2.15, -7.), 55.);
    for (key, value) in [
        (field::FLY, 1.),
        (field::SUN_POWER, 0.),
        (field::AMBIENT, 0.36),
        (field::FOG, 0.),
        (field::BOUNCE, 1.),
        (field::BLOOM, 0.105),
        (field::EXPOSURE, -0.05),
        (field::AO, 0.75),
    ] {
        scene.settings[key] = value;
    }
    gallery(scene, ZERO, hoop, false)?;
    gallery(scene, v(1024., 32., 128.), hoop, true)?;
    let path = std::env::args_os().nth(1).ok_or("Pass output.scw")?;
    std::fs::write(path, level.encode()?).map_err(|e| e.to_string())
}
