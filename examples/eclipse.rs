//! South observatory. One world and two surface captures of the same hall.
//! The orrery behind the camera can use either baked cards or exact triangles.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Mesh, BASE},
    noise::Rng,
    radiance::cards::{cook_precise_emission, Config},
    scene::{
        field, finish,
        kind::{BOX, POINT},
        Actor, Camera, Surface, GHOST,
    },
    terrain::VOID,
};
use std::{fs, path::PathBuf};

const EYE: f32 = 4.8;
const AXIS: f32 = 2.45;
const ORIGIN: V3 = v(0., AXIS, 0.);
const COPPER: V3 = v(0.91, 0.52, 0.28);
const BRASS: V3 = v(1., 0.78, 0.41);
const JADE: V3 = v(0.085, 0.325, 0.34);
const NIGHT: V3 = v(0.043, 0.080, 0.145);
const SKY: V3 = v(0.075, 0.31, 0.41);

fn finish(color: V3, rough: f32, metal: f32) -> Surface {
    Surface {
        color,
        rough,
        metal,
        ..Surface::default()
    }
}
fn luminous(color: V3, glow: f32) -> Surface {
    Surface {
        glow,
        ..finish(color, 0.53, 0.)
    }
}
fn place(l: &mut Level, kind: u32, pos: V3, size: V3, surface: Surface) -> Result<(), String> {
    let mut a = Actor::new(kind, pos);
    a.body = GHOST;
    a.size = size;
    a.mat = surface;
    a.range = 0.05;
    l.scene.spawn(a)?;
    Ok(())
}
fn mesh(l: &mut Level, shape: Mesh, pos: V3, surface: Surface) -> Result<(), String> {
    let kind = l.register(shape)?;
    place(l, kind, pos, ONE, surface)
}
fn lamp(l: &mut Level, p: V3, hue: V3, power: f32, radius: f32) -> Result<(), String> {
    let mut a = Actor::new(POINT, p);
    a.mat = luminous(hue, power);
    a.range = radius;
    l.scene.spawn(a)?;
    Ok(())
}

fn hall(calibration: bool) -> Result<Level, String> {
    let mut l = Level::new(VOID, 13);
    for (i, s) in [
        (field::FLY, 1.),
        (field::FOG, 0.),
        (field::SUN_POWER, 0.),
        (field::SUN_EL, 8.),
        (field::AMBIENT, 0.19),
        (field::SHAFTS, 0.),
        (field::BLOOM, 0.19),
        (field::BOUNCE, 1.),
        (field::AO, 1.35),
        (field::EXPOSURE, 0.14),
        (field::VIGNETTE, 0.24),
        (field::SHARPEN, 0.12),
        (field::CONTRAST, 1.06),
        (field::SATURATION, 1.05),
    ] {
        l.scene.settings[i] = s;
    }
    l.scene.camera = Camera::new(ORIGIN + Z * EYE, ORIGIN, 54.);
    let brass = finish(BRASS, 0.29, 0.82);
    let dark = finish(NIGHT, 0.67, 0.36);
    let bronze = Surface {
        texture: finish::PATINA,
        ..finish(COPPER, 0.41, 0.76)
    };
    let jade = Surface {
        texture: finish::PLASTER,
        ..finish(JADE, 0.72, 0.)
    };
    let graphite = finish(v(0.14, 0.175, 0.20), 0.23, 0.55);
    // The mirror's front surface is the world z=0 plane.
    let mut glass = Mesh::default();
    glass.rod(-Z * 0.09, ZERO, 1.79, 192, BASE);
    mesh(&mut l, glass, ORIGIN, finish(v(0.965, 0.98, 1.), 0.055, 1.))?;
    place(&mut l, BOX, v(0., AXIS, -0.36), v(11., 6., 0.25), dark)?;
    place(&mut l, BOX, v(0., -0.09, 0.12), v(12., 0.18, 1.4), graphite)?;
    let mut bezel = Mesh::default();
    for (r, w, z, d) in [
        (1.794, 0.073, 0.042, 0.15),
        (1.96, 0.176, -0.035, 0.15),
        (2.095, 0.056, -0.08, 0.14),
    ] {
        bezel.arc(r, w, z, d, 0., TAU, 160, BASE);
    }
    mesh(&mut l, bezel, ORIGIN, bronze)?;
    let mut enamel = Mesh::default();
    enamel.arc(1.90, 0.139, 0.033, 0.082, 0., TAU, 160, BASE);
    mesh(
        &mut l,
        enamel,
        ORIGIN,
        finish(v(0.05, 0.24, 0.27), 0.44, 0.4),
    )?;
    let mut trim = Mesh::default();
    for (r, w, z) in [
        (1.755, 0.014, 0.076),
        (1.84, 0.015, 0.108),
        (1.97, 0.023, 0.079),
        (2.07, 0.008, 0.02),
    ] {
        trim.torus(Z * z, r, w, 144, 9, BASE);
    }
    for i in 0..96 {
        let a = i as f32 * TAU / 96.;
        let ray = v(a.cos(), a.sin(), 0.);
        let z = Z * 0.084;
        if i % 8 == 0 {
            trim.sphere(z + ray * 1.908, v(0.041, 0.041, 0.026), 6, 10, BASE);
        } else {
            let h = if i % 2 == 0 { 0.077 } else { 0.041 };
            trim.rod(z + ray * 1.863, z + ray * (1.863 + h), 0.007, 5, BASE);
        }
    }
    for i in 0..32 {
        let x = (-15.5 + i as f32) * 0.27;
        for side in [-1., 1.] {
            let y = side * 2.345;
            trim.rod(
                v(x, y, -0.15),
                v(x + 0.135, y - side * 0.125, -0.15),
                0.009,
                6,
                BASE,
            );
            trim.rod(
                v(x + 0.135, y - side * 0.125, -0.15),
                v(x + 0.27, y, -0.15),
                0.009,
                6,
                BASE,
            );
        }
    }
    mesh(&mut l, trim, ORIGIN, brass)?;
    // Fluted jambs and suspended lantern cages.
    for side in [-1., 1.] {
        let center = ORIGIN + X * (3.25 * side);
        place(&mut l, BOX, center - Z * 0.166, v(2.07, 4.12, 0.088), jade)?;
        let mut ribs = Mesh::default();
        for x in [-1.03, -0.91, -0.79, 0.79, 0.91, 1.03] {
            ribs.rod(v(x, -2.14, -0.066), v(x, 2.14, -0.066), 0.046, 12, BASE);
            for y in [-2.06, 2.06] {
                ribs.rod(
                    v(x, y - 0.07, -0.066),
                    v(x, y + 0.07, -0.066),
                    0.085,
                    16,
                    BASE,
                );
            }
        }
        let mut cage = Mesh::default();
        for i in 0..5 {
            let w = 0.31 + i as f32 * 0.091;
            for k in [-1., 1.] {
                let x = k * w;
                let rise = 1.36 - w;
                cage.rod(v(x, -rise, -0.054), v(x, rise, -0.054), 0.012, 7, BASE);
                for s in [-1., 1.] {
                    cage.rod(
                        v(x, rise * s, -0.054),
                        v(0., (rise + w * 1.55) * s, -0.054),
                        0.012,
                        7,
                        BASE,
                    );
                }
            }
        }
        let lamp_center = Z * 0.34;
        let mut milk = Mesh::default();
        milk.rod(
            lamp_center - Y * 0.66,
            lamp_center + Y * 0.66,
            0.127,
            24,
            BASE,
        );
        for s in [-1., 1.] {
            for (y, r, d) in [
                (0.65, 0.207, 0.042),
                (0.722, 0.164, 0.087),
                (0.80, 0.102, 0.052),
            ] {
                let p = lamp_center + Y * (y * s);
                ribs.rod(p - Y * d, p + Y * d, r, 22, BASE);
            }
            cage.sphere(lamp_center + Y * (s * 0.87), ONE * 0.056, 8, 12, BASE);
            cage.rod(
                lamp_center + Y * (0.78 * s),
                Y * (0.78 * s) - Z * 0.11,
                0.036,
                8,
                BASE,
            );
        }
        for i in 0..8 {
            let phi = TAU * (i as f32 + 0.5) / 8.;
            let p = lamp_center + v(phi.cos(), 0., phi.sin()) * 0.149;
            cage.rod(p - Y * 0.66, p + Y * 0.66, 0.012, 6, BASE);
        }
        mesh(&mut l, cage, center, brass)?;
        mesh(&mut l, ribs, center, bronze)?;
        mesh(&mut l, milk, center, luminous(v(1., 0.78, 0.52), 6.2))?;
        lamp(&mut l, center + Z * 0.52, v(1., 0.48, 0.19), 2.5, 2.42)?;
        lamp(
            &mut l,
            center + Y * 1.78 + Z * 0.67,
            v(0.11, 0.63, 1.),
            1.8,
            2.9,
        )?;
        for (z, h, w) in [(0., 0.30, 1.9), (0.075, 0.095, 2.04), (0.11, 0.032, 2.16)] {
            for y in [-1., 1.] {
                place(
                    &mut l,
                    BOX,
                    center + v(0., y * (2.14 - h * 0.5), z - 0.06),
                    v(w, h, 0.17),
                    bronze,
                )?;
            }
        }
    }
    for s in [-1., 1.] {
        for (y, h, z, mat) in [
            (2.19, 0.044, 0.012, brass),
            (2.37, 0.056, 0.04, brass),
            (2.42, 0.061, 0.02, bronze),
        ] {
            place(&mut l, BOX, ORIGIN + v(0., s * y, z), v(9.8, h, 0.13), mat)?;
        }
    }
    lamp(
        &mut l,
        ORIGIN + v(-1.26, 1.86, 1.43),
        v(1., 0.63, 0.29),
        4.2,
        3.8,
    )?;
    lamp(
        &mut l,
        ORIGIN + v(1.39, -1.72, 1.58),
        v(0.19, 0.67, 1.),
        4.4,
        3.9,
    )?;
    // The sky panel and solar lamp are common to both captures. Keep both
    // well behind the observer and the optional foreground mechanism.
    place(
        &mut l,
        BOX,
        ORIGIN + Z * 9.39,
        v(12., 11., 0.22),
        luminous(SKY, 0.43),
    )?;
    let mut light = Mesh::default();
    light.rod(ZERO, Z * 0.118, 1.745, 136, BASE);
    mesh(
        &mut l,
        light,
        ORIGIN + v(-0.15, 0.32, 8.85),
        luminous(v(1., 0.70, 0.29), 4.8),
    )?;
    if calibration {
        // A concealed matte plate sits outside the mirror's right edge. The
        // left half lies behind a thin baffle, the right half sees the lamp.
        place(
            &mut l,
            BOX,
            v(5.625, 3.45, 8.825),
            v(1.54, 1.15, 0.12),
            finish(ONE, 0.85, 0.),
        )?;
        lamp(&mut l, v(5.625, 3.45, 5.48), ONE, 24., 5.2)?;
    }
    lamp(&mut l, v(-1.29, 3.82, 6.14), v(0.26, 0.64, 1.), 12.8, 3.3)?;
    Ok(l)
}

// Draft the installation in apparent metres on the mirror plane. The result
// is real 3D geometry, with differently tilted orbits and a nearby balcony.
fn at(x: f32, y: f32, z: f32) -> V3 {
    ORIGIN + v(x, y, 0.) * (1. + z / EYE) + Z * z
}
fn disc(p: V3, r: f32, n: usize, m: &mut Mesh) {
    let centre = m.vertex(p, -Z, [0., 0.], BASE);
    for i in 0..=n {
        let a = i as f32 * TAU / n as f32;
        let u = v(a.cos(), a.sin(), 0.);
        let k = m.vertex(p + u * r, -Z, [u.x, u.y], BASE);
        if i > 0 {
            m.tri(centre, k, k - 1);
        }
    }
}
fn ribbon(m: &mut Mesh, n: usize, width: f32, point: impl Fn(f32) -> V3) {
    let mut previous = [ZERO; 2];
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let p = point(t);
        let lateral = (point(t + 0.001) - point(t - 0.001)).cross(Z).norm();
        let delta = lateral * (0.5 * width * (1. + p.z / EYE));
        let next = [p - delta, p + delta];
        if i > 0 {
            m.panel([previous[0], next[0], next[1], previous[1]], BASE);
        }
        previous = next;
    }
}
fn orbit(m: &mut Mesh, radius: V3, tilt: f32, z: f32, width: f32) {
    let (a, b) = tilt.sin_cos();
    ribbon(m, 160, width, |s| {
        let (j, i) = (s * TAU).sin_cos();
        let x = radius.x * i;
        let y = radius.y * j;
        at(x * b - y * a, y * b + x * a + 0.10, z + j * radius.z)
    });
}
struct Mechanism<'a> {
    scene: &'a mut Level,
    records: Vec<u8>,
}
impl Mechanism<'_> {
    // Match the static card cooker's conversion from authored sRGB.
    fn attach(
        &mut self,
        mut m: Mesh,
        owner: u32,
        material: u32,
        hue: V3,
        emission: f32,
    ) -> Result<(), String> {
        let linear = hue * (hue * (hue * 0.305306 + ONE * 0.682171) + ONE * 0.012523);
        for (face, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let p = |i: usize| m.verts[tri[i] as usize].p;
            if (p(1) - p(0)).cross(p(2) - p(0)).len2() < 1e-14 {
                return Err("Degenerate triangle".into());
            }
            let words = [
                p(0).with(owner as f32),
                p(1).with(face as f32),
                p(2).with(material as f32),
                linear.with(emission),
            ];
            for f in words.into_iter().flatten() {
                self.records.extend_from_slice(&f.to_le_bytes());
            }
        }
        let center = m.bounds().0;
        for vertex in &mut m.verts {
            vertex.p -= center;
        }
        mesh(self.scene, m, center, luminous(hue, emission))
    }
}
fn installation(scene: &mut Level, calibration: bool) -> Result<Vec<u8>, String> {
    let mut rig = Mechanism {
        scene,
        records: Vec::new(),
    };
    let gilded = v(1., 0.69, 0.27);
    let ion = v(0.26, 0.89, 1.);
    let shadow = v(0.105, 0.185, 0.27);
    let mut moon = Mesh::default();
    let moon_z = 7.65;
    let centre = at(0.15, 0.227, moon_z);
    // A shallow oblate lunar shell takes the light along its curved limb.
    let radius = 0.526 * (1. + moon_z / EYE);
    let rim = |i: usize, j: usize| {
        let a = i as f32 * TAU / 96.;
        let lat = j as f32 * (0.5 * PI / 12.);
        centre
            + v(
                a.cos() * radius * lat.cos(),
                a.sin() * radius * lat.cos(),
                -0.50 * lat.sin(),
            )
    };
    for i in 0..96 {
        for j in 0..11 {
            moon.panel(
                [rim(i, j), rim(i, j + 1), rim(i + 1, j + 1), rim(i + 1, j)],
                BASE,
            );
        }
        let a = rim(i, 11);
        let b = centre - Z * 0.50;
        let c = rim(i + 1, 11);
        let normal = (b - a).cross(c - a).norm();
        let k = moon.vertex(a, normal, [0., 0.], BASE);
        moon.vertex(b, normal, [0., 0.], BASE);
        moon.vertex(c, normal, [0., 0.], BASE);
        moon.tri(k, k + 1, k + 2);
    }
    rig.attach(moon, 100, 1, shadow, 0.13)?;
    let mut rim = Mesh::default();
    ribbon(&mut rim, 100, 0.013, |t| {
        let (s, c) = (t * 4.2 - 0.74).sin_cos();
        at(0.15 + 0.522 * c, 0.227 + 0.522 * s, 7.49)
    });
    rig.attach(rim, 101, 2, ion, 1.08)?;
    let mut corona = Mesh::default();
    let mut rng = Rng(1905);
    for i in 0..96 {
        let a = TAU * (i as f32 + 0.15) / 96.;
        let ray = v(a.cos(), a.sin(), 0.);
        let height = if i % 8 == 0 {
            0.29
        } else {
            rng.range(0.025, 0.173)
        };
        let w = if i % 8 == 0 { 0.024 } else { 0.011 };
        ribbon(&mut corona, 1, w, |t| {
            let p = ray * (0.674 + t * height);
            at(-0.05 + p.x, 0.113 + p.y, 8.35)
        });
    }
    for r in [0.646, 0.873] {
        ribbon(&mut corona, 144, 0.012, |t| {
            let (s, c) = (t * TAU).sin_cos();
            at(-0.05 + r * c, 0.113 + r * s, 8.44)
        });
    }
    rig.attach(corona, 110, 3, gilded, 2.4)?;
    // Three tilted armillary hoops cross in projection at different depths.
    for (i, (radius, tilt, z, width, color, gain)) in [
        (v(1.54, 0.39, 0.30), 0.29, 6.51, 0.020, gilded, 1.96),
        (v(1.42, 0.61, 0.41), -0.51, 7.12, 0.014, ion, 2.07),
        (v(1.02, 1.02, 0.), 0., 8.21, 0.014, BRASS, 0.78),
    ]
    .into_iter()
    .enumerate()
    {
        let mut m = Mesh::default();
        orbit(&mut m, radius, tilt, z, width);
        rig.attach(m, 120 + i as u32, 4 + i as u32, color, gain)?;
    }
    let mut jewels = Mesh::default();
    for (x, y, r) in [
        (-1.21, -0.064, 0.068),
        (0.974, 0.106, 0.041),
        (1.22, 0.739, 0.075),
        (-0.74, 0.802, 0.055),
    ] {
        let p = at(x, y, 6.15);
        disc(p, r * (1. + p.z / EYE), 36, &mut jewels);
        ribbon(&mut jewels, 32, 0.011, |t| {
            let (s, c) = (t * TAU).sin_cos();
            at(x + 1.6 * r * c, y + 1.6 * r * s, 6.24)
        });
    }
    rig.attach(jewels, 130, 7, BRASS, 3.8)?;
    let mut stars = Mesh::default();
    for _ in 0..156 {
        let theta = rng.range(0., TAU);
        let r = rng.range(0.922, 1.78);
        let p = at(r * theta.cos(), r * theta.sin(), 8.56);
        let size = rng.range(0.009, 0.039);
        disc(p, size, 6, &mut stars);
    }
    rig.attach(stars, 131, 8, v(0.68, 0.87, 1.), 3.8)?;
    // Arched doorway with solid jambs. Two layers of ribs, spans and posts
    // are intentionally thinner than the 18.75 cm surface-cache cells.
    let mut arch = Mesh::default();
    let mut jambs = Mesh::default();
    let mut band = Mesh::default();
    for side in [-1., 1.] {
        let x = side * 1.52;
        jambs.panel(
            [
                at(x, -1.7, 7.95),
                at(x, 0., 7.95),
                at(x * 1.26, 0., 7.95),
                at(x * 1.26, -1.7, 7.95),
            ],
            BASE,
        );
        // Flare the top of each pier into the springing of the arch.
        for (i, y) in [-0.096, -0.032, 0.038].into_iter().enumerate() {
            let width = 0.36 + 0.03 * i as f32;
            ribbon(&mut band, 1, 0.019, |t| {
                at((1.503 + width * t) * side, y, 7.66)
            });
        }
        for i in 0..4 {
            let p = at((1.544 + 0.057 * i as f32) * side, 0.003, 7.64);
            disc(p, 0.040, 8, &mut band);
        }
        for a in [1.50, 1.59, 1.65] {
            ribbon(&mut arch, 1, 0.015, |s| at(a * side, -1.55 * s, 7.79));
        }
    }
    for r in [1.49, 1.58, 1.633] {
        ribbon(&mut arch, 120, 0.018, |t| {
            let (s, c) = (t * PI).sin_cos();
            at(c * r, s * r, 7.84)
        });
    }
    for i in 0..72 {
        let theta = (i as f32 + 0.5) * PI / 72.;
        let len = if i % 3 == 0 { 0.077 } else { 0.040 };
        ribbon(&mut band, 1, 0.012, |t| {
            let r = 1.61 - len * t;
            at(theta.cos() * r, theta.sin() * r, 7.777)
        });
    }
    rig.attach(jambs, 201, 12, v(0.065, 0.097, 0.14), 0.49)?;
    rig.attach(arch, 200, 9, v(0.12, 0.67, 0.78), 0.81)?;
    rig.attach(band, 202, 13, gilded, 1.4)?;
    let mut balcony = Mesh::default();
    let rail = |x: f32, y: f32| at(x, y + 0.163 * x * x, 5.47 + 0.13 * x * x);
    for i in -10..=10 {
        let x = i as f32 * 0.151;
        let w = if i % 3 == 0 { 0.042 } else { 0.023 };
        ribbon(&mut balcony, 1, w, |s| rail(x, -1.88 + 1.22 * s));
        let p = rail(x, -0.653);
        disc(p, w * 2.35, 12, &mut balcony);
    }
    for y in [-0.71, -0.79, -1.228] {
        ribbon(&mut balcony, 40, 0.038, |s| rail((s - 0.5) * 3.11, y));
    }
    rig.attach(balcony, 300, 10, v(0.19, 0.106, 0.09), 0.16)?;
    let mut edge = Mesh::default();
    for y in [-0.682, -0.815, -1.204] {
        ribbon(&mut edge, 52, 0.014, |s| {
            rail((s - 0.5) * 3.11, y) - Z * 0.031
        });
    }
    rig.attach(edge, 301, 11, gilded, 1.6)?;
    let mut sill = Mesh::default();
    let mut lines = Mesh::default();
    for i in 0..40 {
        let x = (i as f32 - 20.) * 0.08;
        sill.panel(
            [
                rail(x, -1.23),
                rail(x + 0.08, -1.23),
                rail(x + 0.08, -2.14),
                rail(x, -2.14),
            ],
            BASE,
        );
        for sign in [-1., 1.] {
            let p = sign * (i as f32 + 0.5) * 0.035;
            ribbon(&mut lines, 1, 0.009, |s| {
                rail(p * (1. + 0.26 * s), -1.305 - s * 0.413) - Z * 0.027
            });
        }
    }
    for y in [-1.273, -1.298, -1.61, -1.656] {
        ribbon(&mut lines, 48, 0.013, |s| {
            rail((s - 0.5) * 3.11, y) - Z * 0.022
        });
    }
    rig.attach(sill, 302, 14, v(0.055, 0.24, 0.26), 0.43)?;
    rig.attach(lines, 303, 15, v(0.78, 0.43, 0.18), 0.86)?;
    let mut shield = Mesh::default();
    let mut compass = Mesh::default();
    let hub = at(0., -1.40, 5.26);
    disc(hub, 0.49, 60, &mut shield);
    for r in [0.201, 0.224] {
        ribbon(&mut compass, 58, 0.011, |t| {
            let (s, c) = (t * TAU).sin_cos();
            at(r * c, -1.40 + r * s, 5.22)
        });
    }
    for i in 0..8 {
        let a = TAU * i as f32 / 8.;
        let len = if i % 2 == 0 { 0.165 } else { 0.109 };
        let pos = |theta: f32, r: f32| at(theta.cos() * r, -1.40 + theta.sin() * r, 5.16);
        compass.panel(
            [
                pos(a, 0.),
                pos(a + 0.35, 0.052),
                pos(a, len),
                pos(a - 0.35, 0.052),
            ],
            BASE,
        );
    }
    rig.attach(shield, 304, 16, shadow, 0.25)?;
    rig.attach(compass, 305, 17, gilded, 2.1)?;
    if calibration {
        let mut baffle = Mesh::default();
        baffle.panel(
            [
                v(4.93, 3.05, 7.15),
                v(4.93, 3.98, 7.15),
                v(5.66, 3.98, 7.15),
                v(5.66, 3.05, 7.15),
            ],
            BASE,
        );
        rig.attach(baffle, 400, 18, NIGHT, 0.)?;
    }
    Ok(rig.records)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dest = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass a directory for the assets")?,
    );
    fs::create_dir_all(&dest)?;
    // The free camera can see around the edge of the mirror. Leave the
    // external validation rig out of the tour, retain it for measurements.
    let calibration = match std::env::args().nth(2).as_deref() {
        None => true,
        Some("--tour") => false,
        Some(_) => return Err("Usage: eclipse DIRECTORY [--tour]".into()),
    };
    let mut level = hall(calibration)?;
    let capture = Config {
        center: v(0., AXIS, 4.125),
        pitch: 0.1875,
        dims: [72, 64, 64],
    };
    let base = cook_precise_emission(&level, &[], capture)?;
    let records = installation(&mut level, calibration)?;
    let full = cook_precise_emission(&level, &[], capture)?;
    let stage = level.encode()?;
    fs::write(dest.join("eclipse.scw"), &stage)?;
    fs::write(dest.join("eclipse.bin"), &full)?;
    fs::write(dest.join("hall.bin"), &base)?;
    fs::write(dest.join("mechanism.bin"), &records)?;
    println!(
        "{} triangles, {} bytes in the level, {} + {} bytes of cards",
        records.len() / 64,
        stage.len(),
        full.len(),
        base.len()
    );
    Ok(())
}

#[test]
fn triangle_records_match_the_drawable_level() {
    use std::collections::BTreeSet;
    let mut scene = hall(true).unwrap();
    let start = scene.scene.actors.len();
    let bytes = installation(&mut scene, true).unwrap();
    let scene = Level::decode(&scene.encode().unwrap()).unwrap();
    let mut keys = BTreeSet::new();
    let mut iter = bytes.as_chunks::<64>().0.iter();
    for actor in &scene.scene.actors[start..] {
        let mesh = &scene.meshes[(actor.kind - schwartz::scene::kind::CUSTOM) as usize];
        for (face, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let rec = iter.next().unwrap().as_chunks::<4>().0;
            let f = |i: usize| f32::from_le_bytes(rec[i]);
            assert_eq!(f(7), face as f32);
            assert!(keys.insert((f(3) as u32, face)));
            assert_eq!(f(15), actor.mat.glow);
            for (i, &index) in tri.iter().enumerate() {
                let expected = mesh.verts[index as usize].p + actor.pos;
                let p = v(f(4 * i), f(4 * i + 1), f(4 * i + 2));
                assert!(p.z > EYE && (p - expected).len() < 0.000002);
            }
        }
    }
    assert!(iter.next().is_none());
}
