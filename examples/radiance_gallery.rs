//! A compact material and lighting study. The rectangular emitter is behind
//! the starting camera. Its reflection and indirect illumination are visible
//! in front of the camera even when none of its own pixels are on screen.
use schwartz::{
    level::Level,
    math::{v, ONE, V3, X, Y, Z, ZERO},
    mesh::{Mesh, BASE},
    scene::{field, kind::*, Actor, Camera, Scene, Surface, GHOST, HOVER},
    terrain::VOID,
};

const SOURCE: u32 = 47001;
const IVORY: V3 = v(0.89, 0.87, 0.81);
const SLATE: V3 = v(0.16, 0.19, 0.22);
const BRASS: V3 = v(0.92, 0.62, 0.31);
const CORAL: V3 = v(1., 0.24, 0.07);
const ICE: V3 = v(0.06, 0.76, 1.);

/// Put one object into the study. Luminous panels use only a 5 cm local
/// light radius, isolating the indirect contribution at viewing distances.
fn place(scene: &mut Scene, kind: u32, pos: V3, size: V3, mat: Surface) -> Result<u32, String> {
    let mut a = Actor::new(kind, pos);
    a.body = GHOST;
    a.size = size;
    a.mat = mat;
    a.range = 0.05;
    scene.spawn(a)
}
fn paint(color: V3, metal: f32, rough: f32) -> Surface {
    Surface {
        color,
        metal,
        rough,
        ..Surface::default()
    }
}
fn luminous(color: V3, glow: f32) -> Surface {
    Surface {
        color,
        rough: 0.31,
        glow,
        ..Surface::default()
    }
}
fn base() -> Mesh {
    // A bevel catches the thin skylight along the upper edge of each drum.
    let mut m = Mesh::default();
    let mut y0 = 0.;
    let mut r0 = 0.98;
    for (y, r) in [(0.025, 1.), (0.975, 1.), (1., 0.98)] {
        m.tube(Y * y0, Y * y, r0, r, 80, false, BASE);
        y0 = y;
        r0 = r;
    }
    m.rod(Y * 0.995, Y, 0.98, 80, BASE);
    m
}
fn build() -> Result<Level, String> {
    let mut level = Level::new(VOID, 0);
    let drum = level.register(base())?;
    let mut rim = Mesh::default();
    rim.torus(ZERO, 1., 0.017, 112, 8, BASE);
    let rim = level.register(rim)?;
    let scene = &mut level.scene;
    let settings = &mut scene.settings;
    for (k, v) in [
        (field::FLY, 1.),
        (field::SUN_POWER, 5.6),
        (field::SUN_AZ, -108.),
        (field::SUN_EL, 59.),
        (field::FOG, 0.),
        (field::BOUNCE, 0.88),
        (field::BLOOM, 0.16),
        (field::EXPOSURE, -0.05),
        (field::AO, 0.64),
        (field::AMBIENT, 1.05),
        (field::CONTRAST, 1.),
        (field::SATURATION, 1.),
    ] {
        settings[k] = v;
    }
    scene.camera = Camera::new(v(0., 2.15, 4.4), v(0., 1.62, -1.7), 54.);
    let plaster = paint(IVORY, 0., 0.71);
    let frame = paint(SLATE, 0.57, 0.38);
    let gold = paint(BRASS, 0.83, 0.32);
    let floor = paint(v(0.57, 0.60, 0.66), 0.025, 0.64);

    // Inset cove lighting at the back and a slatted clerestory overhead.
    place(scene, BOX, v(0., -0.1, 1.), v(9.4, 0.2, 10.), floor)?;
    for z in [-3.65, 5.7] {
        place(scene, BOX, v(0., 2.5, z), v(9.4, 5., 0.22), plaster)?;
    }
    for (sign, hue) in [(-1., CORAL), (1., ICE)] {
        place(
            scene,
            BOX,
            v(4.5 * sign, 2.4, 0.85),
            v(0.25, 4.8, 9.7),
            paint(hue * 0.81, 0., 0.63),
        )?;
        place(
            scene,
            BOX,
            v(4.36 * sign, 0.09, 0.85),
            v(0.08, 0.18, 9.7),
            frame,
        )?;
        place(
            scene,
            BOX,
            v(sign * 3.86, 4.83, 0.85),
            v(2.4, 0.3, 9.7),
            plaster,
        )?;
        place(
            scene,
            BOX,
            v(sign * 4., 2.35, -3.39),
            v(0.57, 4.7, 0.28),
            frame,
        )?;
        place(
            scene,
            BOX,
            v(sign * 4., 2.35, -3.2),
            v(0.28, 4.5, 0.13),
            luminous(hue, 4.4),
        )?;
        for i in 0..5 {
            let z = -2.78 + 0.67 * i as f32;
            place(
                scene,
                BOX,
                v(sign * 4.32, 2.4, z),
                v(0.14, 4.8, 0.08),
                frame,
            )?;
            place(
                scene,
                BOX,
                v(sign * 4.24, 2.4, z),
                v(0.03, 4.8, 0.032),
                gold,
            )?;
        }
    }
    for z in [-2.9, 3.8] {
        place(scene, BOX, v(0., 4.83, z), v(5.4, 0.3, 4.), plaster)?;
    }
    for i in -3..=3 {
        place(
            scene,
            BOX,
            v(i as f32 * 0.72, 4.79, 0.5),
            v(0.12, 0.20, 3.),
            frame,
        )?;
    }
    place(scene, BOX, v(0., 0.09, -3.46), v(9., 0.18, 0.13), frame)?;

    // Two recessed softboxes just outside the image give the matte and
    // polished surfaces a common white reference alongside the colored fill.
    for sign in [-1., 1.] {
        place(
            scene,
            BOX,
            v(2.61 * sign, 4.62, 3.38),
            v(2.82, 0.075, 1.67),
            luminous(v(0.94, 0.96, 1.), 1.24),
        )?;
    }
    // Fine fluting on the back wall frames the suspended circular artwork.
    for i in -20..=20 {
        place(
            scene,
            BOX,
            v(0.17 * i as f32, 2.48, -3.49),
            v(0.063, 4.38, 0.13),
            paint(IVORY * 0.89, 0.04, 0.53),
        )?;
    }
    let center = v(0., 2.47, -3.12);
    place(scene, rim, center, ONE * 1.89, gold)?;
    place(
        scene,
        rim,
        center + Z * 0.01,
        ONE * 1.82,
        luminous(v(1., 0.77, 0.47), 3.7),
    )?;
    place(scene, rim, center + Z * 0.03, ONE * 1.62, frame)?;

    // Identical drum geometry supports three distinct test materials.
    for (x, z, h, metal, rough, tone) in [
        (-2.23, -0.76, 0.77, 0.025, 0.67, IVORY),
        (0., -0.99, 1.12, 0.97, 0.115, v(0.94, 0.97, 1.)),
        (2.23, -0.76, 0.77, 0.92, 0.285, v(1., 0.72, 0.37)),
    ] {
        let at = X * x + Z * z;
        let radius = if x == 0. { 0.91 } else { 0.77 };
        let diameter = 2. * radius;
        // A stepped base plate shows the contact patch against the floor.
        for (height, width, finish) in [
            (0.007, 1.19, frame),
            (0.019, 1.16, gold),
            (0.031, 1.14, frame),
        ] {
            place(
                scene,
                CYLINDER,
                at + Y * height,
                v(diameter * width, 0.013, diameter * width),
                finish,
            )?;
        }
        place(
            scene,
            CYLINDER,
            at + Y * 0.037,
            v(diameter * 0.84, 0.074, diameter * 0.84),
            frame,
        )?;
        place(scene, drum, at + Y * 0.074, v(radius, h, radius), plaster)?;
        place(
            scene,
            CYLINDER,
            at + Y * (h + 0.085),
            v(diameter * 0.93, 0.023, diameter * 0.93),
            gold,
        )?;
        place(
            scene,
            CYLINDER,
            at + Y * (h + 0.12),
            v(diameter * 0.96, 0.047, diameter * 0.96),
            frame,
        )?;
        place(
            scene,
            CYLINDER,
            at + Y * (h + 0.18),
            v(0.63, 0.074, 0.63),
            gold,
        )?;
        place(
            scene,
            SPHERE,
            at + Y * (h + radius + 0.19),
            ONE * diameter,
            paint(tone, metal, rough),
        )?;
    }

    // Hosts can move the emitter horizontally or change its hue and power.
    let mut emitter = Actor::new(BOX, v(-1.85, 2.38, 5.14));
    emitter.id = SOURCE;
    emitter.size = v(3.55, 3.8, 0.12);
    emitter.mat = luminous(v(1., 0.39, 0.11), 2.45);
    emitter.range = 0.05;
    emitter.body = GHOST;
    emitter.action = HOVER;
    emitter.amplitude = 0.;
    scene.spawn(emitter)?;
    Ok(level)
}
fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "gallery.scw".into());
    let bytes = build()?.encode()?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    println!("Wrote {} ({} bytes)", path.to_string_lossy(), bytes.len());
    Ok(())
}
#[test]
fn emitter_stays_behind_the_camera() -> Result<(), String> {
    let level = Level::decode(&build()?.encode()?)?;
    let panel = level
        .scene
        .actors
        .iter()
        .find(|a| a.id == SOURCE)
        .ok_or("Missing panel")?;
    let camera = level.scene.camera;
    assert!((panel.pos - camera.pos).dot(camera.axes()[2]) > panel.size.z);
    assert_eq!(panel.range, 0.05);
    Ok(())
}
