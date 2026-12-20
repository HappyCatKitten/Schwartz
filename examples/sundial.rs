//! A sun court for comparing fine shadow tiles with the ordinary cascades.
//! This is an offline level generator. No code here is linked into the player.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh, BASE},
    noise::Rng,
    scene::{
        field::*,
        finish::*,
        kind::{BOX, CYLINDER, SPHERE},
        Actor, Camera, Surface, GHOST, SPIN,
    },
    terrain::VOID,
};

const COPPER: V3 = v(0.80, 0.422, 0.259);
const SAND: V3 = v(0.90, 0.807, 0.695);
const STONE: V3 = v(0.832, 0.804, 0.742);
const BRONZE: V3 = v(0.83, 0.50, 0.214);
const DARK: V3 = v(0.12, 0.185, 0.21);
const TEAL: V3 = v(0.035, 0.407, 0.43);

fn paint(c: V3) -> Surface {
    Surface {
        color: c,
        rough: 0.72,
        texture: PLASTER,
        ..Default::default()
    }
}
fn metal(c: V3) -> Surface {
    Surface {
        color: c,
        rough: 0.29,
        metal: 0.82,
        texture: PATINA,
        ..Default::default()
    }
}
fn place(l: &mut Level, k: u32, p: V3, size: V3, mat: Surface) -> Result<u32, String> {
    let mut a = Actor::new(k, p);
    a.body = GHOST;
    a.size = size;
    a.mat = mat;
    l.scene.spawn(a)
}
fn block(l: &mut Level, p: V3, size: V3, color: V3) -> Result<(), String> {
    let mut mat = paint(color);
    if size.y < 0.25 {
        mat.texture = LIMESTONE;
    }
    place(l, BOX, p, size, mat)?;
    Ok(())
}
// Fill the four corners around a circular aperture. Both faces and the
// interior wall of the opening use real triangles, including in shadows.
fn oculus() -> Mesh {
    let mut m = Mesh::default();
    let at = |i: usize| {
        let (s, c) = (TAU * i as f32 / 160.).sin_cos();
        let d = v(c, s, 0.);
        (d * 2.675, d * (3.25 / c.abs().max(s.abs())))
    };
    for i in 0..160 {
        let ((a, b), (d, c)) = (at(i), at(i + 1));
        let z = Z * 0.39;
        m.panel([a + z, b + z, c + z, d + z], BASE);
        m.panel([a - z, d - z, c - z, b - z], BASE);
        m.panel([a + z, d + z, d - z, a - z], BASE);
        m.panel([b - z, c - z, c + z, b + z], BASE);
    }
    m
}
fn slats() -> Mesh {
    let mut m = Mesh::default();
    // Geometry narrow enough for a difference between the two texel sizes.
    for i in 0..63 {
        let x = (i as f32 - 31.) * 0.126;
        m.cuboid(X * x, v(0.036, 0.048, 6.32), BASE);
    }
    for z in [-3.06, 0., 3.06] {
        m.cuboid(v(0., -0.09, z), v(8.06, 0.12, 0.083), BASE);
    }
    m
}
fn mobile() -> Mesh {
    let mut m = Mesh::default();
    m.torus(ZERO, 1.336, 0.047, 112, 12, BASE);
    m.torus(ZERO, 1.193, 0.018, 112, 8, BASE);
    let at = |k: f32| {
        let a = k * TAU / 60.;
        v(a.cos(), a.sin(), 0.)
    };
    for k in 0..60 {
        let d = at(k as f32);
        let width = if k % 5 == 0 { 0.017 } else { 0.007 };
        m.rod(d * 1.193, d * 1.336, width, 6, BASE);
    }
    m.rod(-Y * 1.388, Y * 1.388, 0.024, 14, BASE);
    m.rod(-X * 1.18, X * 1.18, 0.018, 12, BASE);
    m.rod(-Y * 1.39, -Y * 1.69, 0.048, 18, BASE);
    m.sphere(-Y * 1.27, ONE * 0.103, 15, 20, BASE);
    m.sphere(Y * 1.3, ONE * 0.072, 15, 20, BASE);
    m.sphere(X * 0.918, ONE * 0.122, 19, 24, BASE);
    m
}
// Thick blade rosettes at the edge of the terrace.
fn agave() -> Mesh {
    let mut m = Mesh::default();
    let mut r = Rng(51317);
    for k in 0..64 {
        let angle = k as f32 * 2.399963;
        let d = v(angle.cos(), 0., angle.sin());
        let side = d.cross(Y);
        let t = k as f32 / 64.;
        let end = d * (t.sqrt() * 0.785) + Y * ((1.30 - t) * 0.72);
        let a = r.range(0.8, 1.3);
        let tint = Finish(v(0.19, 0.466, 0.384) * r.range(0.57, 1.27), 0.);
        for j in 0..=7 {
            let u = j as f32 / 7.;
            let w = (0.08 + 0.045 * t) * (u * PI).sin().max(0.).sqrt() + 0.001;
            let p = (end * u + Y * (0.37 * (PI * u).sin()) * t) * a;
            let n = (Y * 0.74 - d * 0.65).norm();
            let b = m.vertex(p - side * w, n, [0., u], tint);
            m.vertex(p + Y * w * 0.32, n, [0.5, u], tint);
            m.vertex(p + side * w, n, [1., u], tint);
            if j > 0 {
                for x in [b - 3, b - 2] {
                    m.quad(x, x + 3, x + 4, x + 1);
                    m.quad(x + 1, x + 4, x + 3, x);
                }
            }
        }
    }
    m
}
fn mountains() -> Mesh {
    let mut m = Mesh::default();
    for row in 0..=32 {
        let z = -22. - row as f32 * 1.1;
        for i in 0..=90 {
            let x = (i as f32 - 45.) * 1.35;
            let k = (x * 0.119 + z * 0.037).sin();
            let h = (row as f32 * 0.0982).sin()
                * (4.4
                    + 5.9 * k * k
                    + 1.52 * (z * 0.68 + x * 0.55).cos()
                    + 0.46 * (x * 4.6 + z * 1.85).sin())
                - 0.8;
            let v0 = m.vertex(v(x, h, z), Y, [0., 0.], BASE);
            if i > 0 && row > 0 {
                m.quad(v0 - 92, v0 - 91, v0, v0 - 1);
            }
        }
    }
    m.normals();
    m
}
fn build() -> Result<Level, String> {
    let mut l = Level::new(VOID, 2);
    let circle = l.register(oculus())?;
    let canopy = l.register(slats())?;
    let wheel = l.register(mobile())?;
    let flower = l.register(agave())?;
    let hills = l.register(mountains())?;
    let s = &mut l.scene.settings;
    for (i, k) in [
        (SUN_AZ, 134.),
        (SUN_EL, 44.),
        (SUN_POWER, 5.75),
        (SUN_WARMTH, 0.81),
        (AMBIENT, 0.77),
        (CLOUDS, 0.32),
        (SKY, 1.),
        (FOG, 0.0138),
        (FOG_HEIGHT, 11.),
        (WATER_ON, 0.),
        (WIND, 0.),
        (MIST, 0.),
        (BLOOM, 0.17),
        (CONTRAST, 1.12),
        (VIGNETTE, 0.20),
        (SATURATION, 1.037),
        (EXPOSURE, -0.25),
        (AO, 1.53),
        (BOUNCE, 0.51),
        (SHARPEN, 0.2),
        (FLY, 1.),
    ] {
        s[i] = k;
    }
    place(
        &mut l,
        hills,
        ZERO,
        ONE,
        Surface {
            texture: SANDSTONE,
            ..paint(v(0.60, 0.52, 0.46))
        },
    )?;
    block(&mut l, v(0., -0.5, -11.), v(42., 0.42, 40.), SAND)?;
    block(
        &mut l,
        v(0., -0.215, 0.3),
        v(20., 0.4, 18.),
        v(0.48, 0.41, 0.36),
    )?;
    // Separate pale stone panels, with a narrow joint at each edge.
    let mut rng = Rng(731);
    for i in -5..=5 {
        for j in -5..=5 {
            let tint = STONE * rng.range(0.935, 1.);
            block(
                &mut l,
                v(i as f32 * 1.42, -0.042, j as f32 * 1.42),
                v(1.411, 0.084, 1.411),
                tint,
            )?;
        }
    }
    for i in 0..3 {
        let k = i as f32;
        block(
            &mut l,
            v(0., 0.078 + k * 0.156, -3.68 - 0.21 * k),
            v(10.98 - k * 0.26, 0.156, 5.08 - k * 0.42),
            SAND,
        )?;
    }
    let center = v(0., 3.25, -5.35);
    place(&mut l, circle, center, ONE, paint(COPPER))?;
    for j in [-1., 1.] {
        block(&mut l, v(j * 5.25, 3.25, -5.35), v(4., 6.5, 0.78), COPPER)?;
        block(&mut l, v(j * 6.71, 2.38, -1.7), v(0.62, 4.76, 8.0), SAND)?;
        block(&mut l, v(j * 6.69, 0.49, 4.6), v(0.63, 0.98, 5.88), SAND)?;
        for k in 0..11 {
            block(
                &mut l,
                v(j * (3.67 + k as f32 * 0.227), 2.29, -4.87),
                v(0.053, 4.58, 0.18),
                COPPER * 0.83,
            )?;
        }
        let x = j * 4.45;
        for (z, w) in [(-2.31, 1.15), (-2.97, 0.65), (1.72, 0.91), (1.09, 0.56)] {
            let h = w * 0.71;
            place(
                &mut l,
                CYLINDER,
                v(x + 0.52 * z, h * 0.5, z),
                v(w, h, w),
                paint(DARK),
            )?;
            place(
                &mut l,
                flower,
                v(x + 0.52 * z, h, z),
                v(w, w * 1.4, w),
                Surface {
                    texture: -1,
                    ..paint(ONE)
                },
            )?;
        }
    }
    let pivot = v(0., 2.83, -2.62);
    let mut sculpture = Actor::new(wheel, pivot);
    sculpture.id = 48001;
    sculpture.mat = metal(BRONZE);
    sculpture.body = GHOST;
    sculpture.action = SPIN;
    sculpture.axis = Y;
    sculpture.rot = Y * 15.;
    l.scene.spawn(sculpture)?;
    place(&mut l, SPHERE, pivot, ONE * 0.94, metal(TEAL))?;
    for (height, h, w, mat) in [
        (0.711, 0.502, 1.69, paint(DARK)),
        (0.973, 0.044, 1.82, metal(BRONZE)),
        (1.063, 0.15, 1.1, paint(DARK)),
    ] {
        place(&mut l, CYLINDER, v(0., height, pivot.z), v(w, h, w), mat)?;
    }
    place(
        &mut l,
        canopy,
        v(0.32, 4.95, 4.34),
        ONE,
        paint(v(0.46, 0.266, 0.157)),
    )?;
    for x in [-3.61, 4.25] {
        block(&mut l, v(x, 4.89, 4.35), v(0.14, 0.21, 6.8), DARK)?;
        for z in [1.32, 7.44] {
            block(&mut l, v(x, 2.43, z), v(0.124, 4.86, 0.124), DARK)?;
            block(&mut l, v(x, 0.24, z), v(0.216, 0.48, 0.216), BRONZE)?;
        }
    }
    l.scene.camera = Camera::new(v(-0.88, 1.79, 5.6), v(0., 2.17, -2.5), 54.);
    Ok(l)
}
#[path = "sundial/arcade.rs"]
mod arcade;

fn main() -> Result<(), String> {
    let dest = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "sundial.scw".into());
    let level = match std::env::args().nth(2).as_deref() {
        Some("--arcade") => arcade::build()?,
        Some(_) => return Err("Expected a .scw path and optional --arcade".into()),
        None => build()?,
    };
    std::fs::write(dest, level.encode()?).map_err(|e| e.to_string())?;
    Ok(())
}
#[test]
fn roundtrip() {
    let l = build().unwrap();
    let bytes = l.encode().unwrap();
    assert!(bytes.len() < 2 * 1024 * 1024);
    assert!(l
        .scene
        .actors
        .iter()
        .any(|a| a.id == 48001 && a.action == SPIN));
}
