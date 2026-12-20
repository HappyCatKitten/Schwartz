//! South arcade. A plaster wall separates cast shadows from silhouettes.
//! Its front is exactly z=0 so cameras at different ranges can frame the
//! same square metres and the same rail spacing.
use super::*;

fn fork(m: &mut Mesh, rng: &mut Rng, from: V3, axis: V3, r: f32, depth: usize) {
    let tip = from + axis;
    m.tube(
        from,
        tip,
        r,
        r * 0.62,
        8,
        true,
        Finish(v(0.25, 0.12, 0.055), 5.),
    );
    if depth == 0 {
        for _ in 0..6 {
            let a = rng.range(-PI, PI);
            let d = v(a.cos(), rng.range(-0.3, 1.), 0.55 * a.sin()).norm();
            let normal = v(a.sin(), 0.55, a.cos()).norm();
            let side = d.cross(normal).norm() * rng.range(0.016, 0.037);
            let middle = tip + d * rng.range(0.05, 0.12);
            let end = middle * 2. - tip;
            let f = Finish(v(0.26, 0.40, 0.10) * rng.range(0.55, 1.3), 5.);
            m.panel([tip, middle + side, end, middle - side], f);
            m.panel([tip, middle - side, end, middle + side], f);
        }
        return;
    }
    for i in -1..=1 {
        let q =
            Quat::axis(Y, rng.range(-0.36, 0.36)) * Quat::axis(Z, i as f32 * rng.range(0.39, 0.84));
        let next = q.rotate(axis) * rng.range(0.52, 0.76) + Y * 0.04;
        fork(m, rng, tip, next, r * 0.62, depth - 1);
    }
}

fn olive() -> Mesh {
    let mut m = Mesh::default();
    let mut rng = Rng(9207);
    let wood = Finish(v(0.29, 0.15, 0.074), 5.);
    let root = v(0., 2.85, 0.);
    m.tube(ZERO, root, 0.22, 0.13, 12, true, wood);
    for a in [
        v(-0.42, 1.33, 0.05),
        v(0.69, 1.02, 0.1),
        v(1.48, 0.66, -0.13),
        v(0.17, 0.97, -0.12),
    ] {
        fork(&mut m, &mut rng, root, a, 0.097, 4);
    }
    m
}

fn railing() -> Mesh {
    let mut m = Mesh::default();
    let gold = Finish(BRONZE, 2.);
    let iron = Finish(DARK, 1.);
    for i in 0..=30 {
        let x = i as f32 * 0.15;
        let mark = i % 10 == 0;
        let width = if mark { 0.066 } else { 0.036 };
        m.cuboid(v(x, 2.88, 0.), v(width, 1.8, 0.036), iron);
        if mark {
            m.rod(v(x, 3.8, 0.), v(x, 3.96, 0.), 0.035, 8, gold);
            m.sphere(v(x, 4., 0.), ONE * 0.068, 5, 10, gold);
        } else {
            m.torus(v(x, 3.6, 0.025), 0.055, 0.013, 10, 5, gold);
        }
    }
    for y in [1.97, 2.10, 3.43, 3.76] {
        m.cuboid(v(2.25, y, 0.), v(4.62, 0.045, 0.069), iron);
    }
    m.rod(v(-0.07, 3.81, 0.), v(4.57, 3.81, 0.), 0.042, 12, gold);
    m
}

fn medal() -> Mesh {
    let mut m = Mesh::default();
    let gold = Finish(BRONZE, 2.);
    m.torus(ZERO, 0.53, 0.035, 72, 8, gold);
    m.torus(ZERO, 0.37, 0.024, 64, 8, gold);
    for i in 0..12 {
        let a = i as f32 * TAU / 12.;
        let p = v(a.cos(), a.sin(), 0.);
        m.rod(p * 0.16, p * 0.49, 0.022, 5, gold);
        m.sphere(p * 0.54, ONE * 0.045, 5, 6, gold);
    }
    m.sphere(ZERO, v(0.205, 0.205, 0.084), 8, 16, Finish(TEAL, 2.));
    m
}

fn detail(level: &mut Level, m: Mesh, p: V3) -> Result<u32, String> {
    let id = level.register(m)?;
    place(
        level,
        id,
        p,
        ONE,
        Surface {
            texture: -1,
            ..paint(ONE)
        },
    )
}

fn bay() -> Mesh {
    let mut m = Mesh::default();
    let bronze = Finish(BRONZE, 2.);
    let jamb = Finish(COPPER, 5.);
    let paint = Finish(TEAL, 1.);
    let shade = Finish(DARK * 0.52, 5.);
    m.cuboid(-Y * 0.92 + Z * 0.07, v(3.43, 1.90, 0.12), shade);
    for i in 0..28 {
        let x = (i as f32 - 13.5) * 0.12;
        let y = (1.68 * 1.68 - x * x).max(0.).sqrt();
        m.cuboid(
            v(x, 0.5 * (y - 1.76), 0.19),
            v(0.113, y + 1.76, 0.16),
            paint,
        );
    }
    for i in 0..18 {
        let start = PI * i as f32 / 18.;
        m.arc(
            1.86,
            0.35,
            0.15,
            0.37,
            start + 0.006,
            start + PI / 18. - 0.006,
            2,
            jamb,
        );
    }
    for side in [-1., 1.] {
        m.cuboid(v(side * 1.86, -0.87, 0.15), v(0.35, 1.74, 0.37), jamb);
    }
    for i in 0..=8 {
        let (s, c) = (PI * i as f32 / 8.).sin_cos();
        m.rod(Z * 0.31, v(c * 1.68, s * 1.68, 0.31), 0.029, 6, bronze);
    }
    m.arc(1.25, 0.061, 0.30, 0.09, 0., PI, 32, bronze);
    m.cuboid(v(0., -1.85, 0.35), v(4.5, 0.21, 0.94), Finish(STONE, 5.));
    m.cuboid(v(0., -1.08, 0.77), v(4.1, 0.075, 0.09), bronze);
    for i in -12..=12 {
        m.cuboid(
            v(i as f32 * 0.168, -1.42, 0.77),
            v(0.045, 0.68, 0.045),
            shade,
        );
    }
    m
}

pub fn build() -> Result<Level, String> {
    let mut l = Level::new(VOID, 0);
    for (id, value) in [
        (SUN_AZ, 118.),
        (SUN_EL, 17.),
        (SUN_POWER, 6.65),
        (SUN_WARMTH, 0.82),
        (AMBIENT, 0.68),
        (SKY, 1.),
        (WATER_ON, 0.),
        (WIND, 0.),
        (FOG, 0.0014),
        (MIST, 0.),
        (CONTRAST, 1.08),
        (EXPOSURE, -0.19),
        (VIGNETTE, 0.22),
        (AO, 1.4),
    ] {
        l.scene.settings[id] = value;
    }
    block(&mut l, v(0., 6.05, -0.25), v(44., 12.10, 0.50), SAND)?;
    block(&mut l, v(0., -0.18, 32.), v(42., 0.36, 66.), STONE)?;
    let window = l.register(bay())?;
    for j in -2..=2 {
        let p = v(j as f32 * 6.14, 9.12, 0.);
        place(
            &mut l,
            window,
            p,
            ONE,
            Surface {
                texture: -1,
                ..paint(ONE)
            },
        )?;
    }
    for sign in [-1., 1.] {
        place(
            &mut l,
            window,
            v(sign * 9.15, 3.54, 0.),
            ONE * 1.25,
            Surface {
                texture: -1,
                ..paint(ONE)
            },
        )?;
        block(
            &mut l,
            v(sign * 12.69, 3.20, 0.4),
            v(1.44, 6.40, 0.84),
            COPPER,
        )?;
        block(&mut l, v(sign * 12.69, 5.85, 0.4), v(1.72, 0.38, 1.), SAND)?;
    }
    for z in [6., 12., 18., 24., 30., 36.] {
        block(&mut l, v(0., 0., z), v(38., 0.01, 0.094), COPPER)?;
    }
    for (y, h, z, color) in [
        (0.18, 0.36, 0.084, DARK),
        (0.41, 0.085, 0.16, COPPER),
        (0.50, 0.072, 0.11, STONE),
        (6.06, 0.068, 0.12, COPPER),
        (6.33, 0.43, 0.092, TEAL),
        (6.66, 0.22, 0.18, SAND),
    ] {
        block(&mut l, v(0., y, z * 0.5), v(36., h, z), color)?;
    }
    for i in -58..=58 {
        let mut a = Actor::new(BOX, v(i as f32 * 0.28, 6.34, 0.117));
        a.size = v(0.17, 0.17, 0.062);
        a.rot.z = 45.;
        a.mat = metal(BRONZE);
        l.scene.spawn(a)?;
    }
    for sign in [-1., 1.] {
        let x = 5.53 * sign;
        block(&mut l, v(x, 3.1, 0.2), v(0.98, 6.2, 0.44), COPPER)?;
        for j in -2..=2 {
            place(
                &mut l,
                CYLINDER,
                v(x + 0.155 * j as f32, 3.1, 0.4),
                v(0.075, 5.8, 0.075),
                metal(DARK),
            )?;
        }
        for y in [0.48, 5.69, 5.95] {
            block(&mut l, v(x, y, 0.22), v(1.14, 0.16, 0.74), STONE)?;
        }
    }
    // A brass sun ornament travels on a horizontal track.
    block(&mut l, v(-1.32, 4.55, 0.08), v(4.92, 0.047, 0.15), DARK)?;
    detail(&mut l, medal(), v(-2.2, 4.55, 0.54))?;
    l.scene.actors.last_mut().unwrap().id = 47111;
    detail(&mut l, railing(), v(0.91, 0., 2.15))?;
    block(&mut l, v(3.22, 1.88, 1.77), v(4.94, 0.18, 1.05), COPPER)?;
    block(&mut l, v(3.22, 1.71, 1.67), v(4.79, 0.17, 0.98), DARK)?;
    for x in [1.14, 4.79] {
        block(&mut l, v(x, 0.85, 1.73), v(0.42, 1.70, 0.67), SAND)?;
    }
    detail(&mut l, olive(), v(5.58, 0., 2.31))?;
    let plant = l.register(agave())?;
    for (x, z, r) in [(-5.4, 1.4, 0.94), (-4.84, 1.52, 0.52), (4.1, 2.5, 0.76)] {
        place(
            &mut l,
            CYLINDER,
            v(x, 0.35 * r, z),
            v(r, 0.70 * r, r),
            metal(TEAL),
        )?;
        place(
            &mut l,
            plant,
            v(x, 0.70 * r, z),
            ONE * r,
            Surface {
                texture: -1,
                ..paint(ONE)
            },
        )?;
    }
    l.scene.camera = Camera::new(v(0., 3.35, 8.), v(0., 3.35, 0.), 47.258754);
    Ok(l)
}

#[test]
fn repeatable_arcade_roundtrip() {
    let encoded = build().unwrap().encode().unwrap();
    let l = Level::decode(&encoded).unwrap();
    assert_eq!(l.scene.actors.iter().filter(|a| a.id == 47111).count(), 1);
    let medal = l.scene.actors.iter().find(|a| a.id == 47111).unwrap();
    assert_eq!(medal.pos, v(-2.2, 4.55, 0.54));
    assert_eq!(l.scene.camera.pos, v(0., 3.35, 8.));
    assert_eq!(encoded, build().unwrap().encode().unwrap());
}
