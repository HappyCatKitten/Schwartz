//! A dark light gallery for testing off-camera transport. The two levels
//! differ only by a light-tight shutter behind the fixed viewing position.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Mesh, BASE},
    scene::{field, kind::*, Actor, Camera, Scene, Surface, GHOST},
    terrain::VOID,
};
use std::path::PathBuf;

#[path = "card-room/armillary.rs"]
mod armillary;

const LAMP: u32 = 42001;
const SHUTTER: u32 = 42002;
const EYE: V3 = v(0., 1.64, 2.14);

fn paint(color: V3, metal: f32, rough: f32) -> Surface {
    Surface {
        color,
        metal,
        rough,
        ..Surface::default()
    }
}

fn place(scene: &mut Scene, kind: u32, at: V3, size: V3, mat: Surface) -> Result<(), String> {
    let mut a = Actor::new(kind, at);
    a.body = GHOST;
    a.size = size;
    a.mat = mat;
    // The local lights generated from emissive panels reach only 5 cm.
    a.range = 0.05;
    scene.spawn(a)?;
    Ok(())
}

fn gallery(closed: bool) -> Result<Level, String> {
    let mut level = Level::new(VOID, 0);
    let mut disk = Mesh::default();
    disk.rod(-Z * 0.16, ZERO, 1.04, 128, BASE);
    let disk = level.register(disk)?;
    // Thin baffles face the mirror. They are open sheets, deliberately
    // exercising the unsigned-distance path on non-watertight geometry.
    let mut sheet = Mesh::default();
    sheet.panel(
        [
            v(-0.5, -0.5, 0.),
            v(-0.5, 0.5, 0.),
            v(0.5, 0.5, 0.),
            v(0.5, -0.5, 0.),
        ],
        BASE,
    );
    let sheet = level.register(sheet)?;
    let mut trim = Mesh::default();
    // A wide, chamfered bezel with fine radial graduations.
    trim.arc(1.088, 0.059, 0., 0.081, 0., TAU, 128, BASE);
    trim.torus(-Z * 0.016, 1.154, 0.011, 128, 8, BASE);
    for i in 0..60 {
        let start = i as f32 * TAU / 60.;
        let (w, h) = if i % 5 == 0 {
            (0.009, 0.07)
        } else {
            (0.004, 0.022)
        };
        trim.arc(
            1.184 + h * 0.5,
            h,
            -0.02,
            0.016,
            start - w,
            start + w,
            1,
            BASE,
        );
    }
    let trim = level.register(trim)?;
    let scene = &mut level.scene;
    for (field, value) in [
        (field::FLY, 1.),
        (field::SUN_POWER, 0.),
        (field::AMBIENT, 0.),
        (field::AO, 0.),
        (field::BOUNCE, 1.),
        (field::FOG, 0.),
        (field::SHAFTS, 0.),
        (field::BLOOM, 0.),
        (field::EXPOSURE, 1.25),
        (field::CONTRAST, 1.),
        (field::SATURATION, 1.),
    ] {
        scene.settings[field] = value;
    }
    scene.camera = Camera::new(EYE, v(0., 1.38, -1.47), 58.);
    let chalk = paint(v(0.91, 0.902, 0.87), 0., 0.78);
    let basalt = paint(v(0.28, 0.31, 0.34), 0.11, 0.67);
    let bronze = paint(v(0.99, 0.76, 0.49), 0.29, 0.26);
    let dark = paint(v(0.077, 0.086, 0.109), 0.28, 0.43);
    let polish = paint(v(0.94, 0.96, 0.97), 1., 0.095);
    let floor = paint(v(0.61, 0.62, 0.63), 0.23, 0.18);
    place(scene, BOX, v(0., -0.1, 0.8), v(8.4, 0.2, 6.), floor)?;
    place(scene, BOX, v(0., 3.72, 0.8), v(8.4, 0.24, 6.), dark)?;
    place(scene, BOX, v(0., 1.8, -1.98), v(8.4, 3.6, 0.24), basalt)?;
    place(scene, BOX, v(0., 1.8, -1.776), v(2.84, 3.6, 0.16), basalt)?;
    for side in [-1., 1.] {
        let x = |p| side * p;
        place(scene, BOX, v(x(4.05), 1.8, 0.8), v(0.18, 3.6, 6.), basalt)?;
        // Large neutral panels leave room for diffuse measurements without
        // mixing the mirror, seams or polished floor into the sample.
        place(
            scene,
            BOX,
            v(x(2.07), 1.73, -1.68),
            v(1.14, 3.02, 0.26),
            chalk,
        )?;
        for p in [1.451, 2.695] {
            place(
                scene,
                BOX,
                v(x(p), 1.73, -1.595),
                v(0.019, 3.02, 0.042),
                bronze,
            )?;
        }
        for i in 0..4 {
            let at = x(2.93 + 0.31 * i as f32);
            place(
                scene,
                BOX,
                v(at, 1.78, -1.72),
                v(0.244, 3.36, 0.235),
                basalt,
            )?;
            place(
                scene,
                BOX,
                v(at, 1.78, -1.59),
                v(0.029, 2.92 - 0.4 * i as f32, 0.031),
                bronze,
            )?;
        }
        for y in [0.105, 3.385] {
            place(
                scene,
                BOX,
                v(x(2.706), y, -1.725),
                v(2.68, 0.026, 0.22),
                bronze,
            )?;
        }
        place(
            scene,
            BOX,
            v(x(1.449), 0.003, 0.94),
            v(0.021, 0.006, 5.55),
            bronze,
        )?;
        // Amber and cyan luminous slots behind the camera, separated by
        // black fins. Gaps remain wider than the 6.25 cm card samples.
        let hue = if side < 0. {
            v(1., 0.47, 0.16)
        } else {
            v(0.08, 0.81, 1.)
        };
        for i in 0..3 {
            let pos = v(x(1.125 + 0.5 * i as f32), 1.625, 3.295);
            let mat = Surface {
                glow: 2.9 - 0.34 * i as f32,
                ..paint(hue, 0., 0.6)
            };
            place(scene, sheet, pos, v(0.375, 3.0 - 0.75 * i as f32, 1.), mat)?;
        }
        place(
            scene,
            sheet,
            v(x(3.125), 1.625, 3.295),
            v(1., 3., 1.),
            Surface {
                glow: 1.55,
                ..paint(hue, 0., 0.6)
            },
        )?;
    }
    let center = v(0., 1.67, -1.438);
    place(scene, disk, center, ONE, polish)?;
    place(scene, trim, center + Z * 0.016, ONE, bronze)?;

    // The adjustable lamp can illuminate the white bounce panel but its
    // radius ends in empty space long before the visible wall or floor.
    place(scene, BOX, v(0., 1.8, 3.655), v(8.4, 3.6, 0.18), dark)?;
    place(scene, disk, v(0., 1.625, 3.5), v(0.775, 0.775, 1.), chalk)?;
    let mut lamp = Actor::new(POINT, v(0., 1.62, 2.82));
    lamp.id = LAMP;
    lamp.mat.color = ONE;
    lamp.mat.glow = 4.4;
    lamp.range = 1.32;
    scene.spawn(lamp)?;
    if closed {
        let mut shutter = Actor::new(BOX, v(0., 1.8, 2.46));
        shutter.id = SHUTTER;
        shutter.size = v(8.4, 3.8, 0.18);
        shutter.mat = paint(ZERO, 0., 1.);
        scene.spawn(shutter)?;
    }
    Ok(level)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist/card-room"));
    std::fs::create_dir_all(&dir)?;
    for (closed, name) in [(false, "open.scw"), (true, "closed.scw")] {
        let path = dir.join(name);
        let bytes = gallery(closed)?.encode()?;
        std::fs::write(&path, &bytes)?;
        println!("Wrote {} ({} bytes)", path.display(), bytes.len());
    }
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("--exhibit")) {
        let path = dir.join("armillary.scw");
        let bytes = armillary::build()?.encode()?;
        std::fs::write(&path, &bytes)?;
        println!("Wrote {} ({} bytes)", path.display(), bytes.len());
    }
    Ok(())
}

#[test]
fn sources_and_shutter_stay_out_of_frame() -> Result<(), String> {
    let open = gallery(false)?;
    let closed = Level::decode(&gallery(true)?.encode()?)?;
    assert_eq!(open.scene.actors.len() + 1, closed.scene.actors.len());
    let camera = closed.scene.camera;
    let back = camera.axes()[2];
    let mut emitters = 0;
    for a in &closed.scene.actors {
        if a.mat.glow > 0. || a.id == SHUTTER {
            let extent = if a.kind == POINT { ZERO } else { a.size * 0.5 };
            assert!((a.pos - camera.pos).dot(back) > extent.dot(back.abs()));
            if a.mat.glow > 0. {
                assert!(a.pos.z - a.range > 1.4 && a.pos.y > a.range);
                emitters += 1;
            }
        }
    }
    assert_eq!(emitters, 9);
    Ok(())
}
