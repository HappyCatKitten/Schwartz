//! A mechanics bay with articulated boots, a loose wheel, a portable case
//! and an isolated leaf sample. The test drives foot poses from the host.
use schwartz::{
    level::Level,
    math::{v, Quat, ONE, TAU, X, Y, Z, ZERO},
    mesh::{Finish, Mesh, ICE, IRON, IVORY, LIGHT, ORANGE, RUBBER, STEEL},
    scene::{field, kind::BOX, Actor, Camera, Surface, CONTACT_SHADOW, GHOST, ROLLER},
    terrain::VOID,
};
const BLUE: Finish = Finish(v(0.06, 0.42, 0.48), 1.);
const DARK: Finish = Finish(v(0.08, 0.125, 0.16), 2.);
const GOLD: Finish = Finish(v(0.93, 0.66, 0.21), 1.);

fn boot() -> Mesh {
    let mut m = Mesh::default();
    for i in -3..=3 {
        m.cuboid(
            v(0., 0.018, i as f32 * 0.072),
            v(0.239, 0.036, 0.062),
            RUBBER,
        );
    }
    m.cuboid(Y * 0.065, v(0.251, 0.065, 0.495), DARK);
    m.cuboid(Y * 0.105, v(0.255, 0.026, 0.5), GOLD);
    m.cuboid(v(0., 0.159, -0.047), v(0.229, 0.126, 0.37), ORANGE);
    m.sphere(v(0., 0.155, 0.133), v(0.126, 0.061, 0.118), 8, 24, IRON);
    m.cuboid(v(0., 0.154, 0.216), v(0.145, 0.029, 0.037), IVORY);
    for s in [-1., 1.] {
        let p = v(s * 0.111, 0.26, -0.076);
        m.tube(p - X * 0.032, p + X * 0.032, 0.095, 0.095, 24, true, DARK);
        m.tube(p - X * 0.036, p + X * 0.036, 0.067, 0.067, 24, true, STEEL);
        m.tube(p - X * 0.04, p + X * 0.04, 0.033, 0.033, 12, true, ORANGE);
        m.rod(p + Y * 0.05, p + Y * 0.48, 0.032, 12, IRON);
        m.rod(p + Y * 0.15, p + Y * 0.46, 0.036, 12, STEEL);
    }
    let lower = v(0., 0.22, -0.07);
    m.rod(lower, lower + Y * 0.84, 0.095, 20, RUBBER);
    m.tube(
        lower + Y * 0.14,
        lower + Y * 0.52,
        0.092,
        0.137,
        16,
        true,
        IVORY,
    );
    m.cuboid(lower + Y * 0.33 + Z * 0.103, v(0.113, 0.32, 0.04), ORANGE);
    for i in 0..4 {
        m.cuboid(
            lower + Y * (0.39 + i as f32 * 0.023) + Z * 0.126,
            v(0.079, 0.012, 0.016),
            DARK,
        );
    }
    m.sphere(lower + Y * 0.609, v(0.16, 0.146, 0.139), 12, 20, DARK);
    m.tube(
        lower + Y * 0.69,
        lower + Y * 1.6,
        0.145,
        0.18,
        20,
        true,
        ORANGE,
    );
    m
}
fn wheel() -> Mesh {
    let mut m = Mesh::default();
    for (r, span, finish) in [
        (0.351, 0.237, RUBBER),
        (0.333, 0.249, DARK),
        (0.287, 0.255, RUBBER),
        (0.25, 0.259, IVORY),
        (0.225, 0.262, DARK),
        (0.177, 0.266, IRON),
        (0.091, 0.291, ORANGE),
        (0.059, 0.302, STEEL),
    ] {
        m.tube(-X * span * 0.5, X * span * 0.5, r, r, 48, true, finish);
    }
    for i in 0..36 {
        let q = Quat::axis(X, i as f32 * TAU / 36.);
        for s in [-1., 1.] {
            m.block(
                q.rotate(v(s * 0.062, 0.354, 0.)),
                v(0.111, 0.032, 0.051),
                q,
                RUBBER,
            );
            if i % 6 == 0 {
                let p = q.rotate(v(s * 0.137, 0.13, 0.));
                m.block(p, v(0.023, 0.17, 0.046), q, STEEL);
                m.rod(p - X * 0.024, p + X * 0.024, 0.016, 8, IRON);
            }
        }
    }
    m
}
fn case() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(Y * 0.044, v(0.535, 0.088, 0.37), RUBBER);
    m.cuboid(Y * 0.191, v(0.522, 0.285, 0.36), BLUE);
    m.cuboid(Y * 0.262, v(0.535, 0.028, 0.369), DARK);
    m.cuboid(Y * 0.349, v(0.54, 0.032, 0.38), IVORY);
    m.rod(v(-0.109, 0.422, 0.), v(0.109, 0.422, 0.), 0.022, 12, RUBBER);
    for s in [-1., 1.] {
        m.rod(v(s * 0.1, 0.35, 0.), v(s * 0.1, 0.424, 0.), 0.019, 8, IRON);
        for z in [-1., 1.] {
            m.cuboid(v(s * 0.22, 0.182, z * 0.172), v(0.055, 0.35, 0.035), DARK);
            m.cuboid(
                v(s * 0.157, 0.267, z * 0.189),
                v(0.069, 0.117, 0.028),
                STEEL,
            );
            m.cuboid(
                v(s * 0.157, 0.254, z * 0.203),
                v(0.052, 0.052, 0.012),
                ORANGE,
            );
        }
    }
    for i in -3..=3 {
        m.block(
            v(i as f32 * 0.028, 0.161, 0.182),
            v(0.014, 0.042, 0.01),
            Quat::axis(Z, -0.39),
            IVORY,
        );
    }
    m
}
fn bench() -> Mesh {
    let mut m = Mesh::default();
    for i in -4..=4 {
        let x = i as f32 * 1.02;
        m.cuboid(
            v(x, 1.51, -3.02),
            v(1., 3.04, 0.25),
            if i % 3 == 0 { BLUE } else { DARK },
        );
        m.cuboid(v(x, 1.76, -2.8), v(0.74, 0.066, 0.2), ICE);
        m.cuboid(v(x, 0.47, -2.7), v(1., 0.85, 0.39), IRON);
        for j in 0..4 {
            let p = v(x, 0.185 + j as f32 * 0.17, -2.487);
            m.cuboid(p, v(0.91, 0.16, 0.08), BLUE);
            m.cuboid(p + Z * 0.05, v(0.229, 0.029, 0.033), STEEL);
        }
        m.cuboid(v(x, 0.93, -2.6), v(1.02, 0.075, 0.72), RUBBER);
        for j in 0..5 {
            let p = v(x + 0.12 * j as f32 - 0.24, 0.97, -2.51);
            m.tube(
                p,
                p + Y * (0.107 + (j % 3) as f32 * 0.044),
                0.041,
                0.041,
                12,
                true,
                if j % 3 == 0 { LIGHT } else { ORANGE },
            );
        }
        m.cuboid(v(x, 0.004, -1.7), v(0.84, 0.008, 0.068), GOLD);
    }
    for z in [-1.52, 1.15] {
        m.cuboid(v(0., 0.003, z), v(8., 0.006, 0.012), DARK);
    }
    m
}
fn main() -> Result<(), String> {
    let output = std::env::args_os().nth(1).ok_or("Pass a .scw output")?;
    let mut level = Level::new(VOID, 0);
    let s = &mut level.scene;
    s.camera = Camera::new(v(1.12, 0.79, 3.54), v(0., 0.41, -0.1), 34.);
    for (i, value) in [
        (field::SUN_AZ, -112.),
        (field::SUN_EL, 34.),
        (field::SUN_POWER, 4.7),
        (field::AMBIENT, 0.92),
        (field::FOG, 0.002),
        (field::BOUNCE, 0.57),
        (field::AO, 1.15),
        (field::EXPOSURE, -0.28),
        (field::CONTRAST, 1.12),
        (field::VIGNETTE, 0.16),
        (field::BLOOM, 0.12),
    ] {
        s.settings[i] = value;
    }
    let feet = level.register(boot())?;
    let tyre = level.register(wheel())?;
    let kit = level.register(case())?;
    let bay = level.register(bench())?;
    let mut leaf = Mesh::default();
    leaf.cuboid(Y * 0.02, v(1.8, 0.04, 1.8), Finish(ONE, 32.));
    let foliage = level.register(leaf)?;
    for (id, kind, pos, yaw, flags) in [
        (1, feet, v(-1.03, 0., 0.09), 11., 0),
        (2, feet, v(-0.59, 0., -0.085), -8., 0),
        (3, tyre, v(0.11, 0.37, 0.), -36., CONTACT_SHADOW | ROLLER),
        (4, kit, v(1.01, 0., 0.035), -13., CONTACT_SHADOW),
        (5, bay, ZERO, 0., 0),
        (6, foliage, v(6., 0., 0.), 0., 0),
        (7, BOX, v(2., -0.1, 0.), 0., 0),
    ] {
        let mut a = Actor::new(kind, pos);
        a.id = id;
        a.body = GHOST;
        a.flags = flags;
        a.rot = Y * yaw;
        a.mat = Surface {
            color: ONE,
            rough: 0.51,
            metal: 0.16,
            ..Surface::default()
        };
        if id == 7 {
            a.size = v(20., 0.2, 15.);
            a.mat.color = v(0.52, 0.57, 0.63);
            a.mat.rough = 0.73;
        }
        level.scene.spawn(a)?;
    }
    // A work lamp behind each station would leak onto the visible side of
    // the boots and case without shadows for short punctual light rays.
    for (i, x) in [-0.81, 0.11, 1.01].into_iter().enumerate() {
        let mut lamp = Actor::new(schwartz::scene::kind::POINT, v(x, 0.66, -0.78));
        lamp.id = 8 + i as u32;
        lamp.mat.color = v(0.82, 0.89, 1.);
        lamp.mat.glow = 4.65;
        lamp.range = 2.8;
        level.scene.spawn(lamp)?;
    }
    std::fs::write(output, level.encode()?).map_err(|e| e.to_string())
}
