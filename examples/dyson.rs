//! Offline level builder for Dyson Sphere. The same geometry runs on the
//! device and in a fixed-step film capture. Dimensions are in model metres.
use schwartz::{
    level::Level,
    math::*,
    mesh::Mesh,
    scene::{
        field::*, kind::POINT, Actor, Camera, Surface, GHOST, NO_SHADOW, RECT_LIGHT, SPOT_LIGHT,
    },
    terrain::VOID,
};

#[path = "dyson/circuit.rs"]
mod circuit;
#[path = "dyson/lattice.rs"]
mod lattice;
#[path = "dyson/occlusion.rs"]
mod occlusion;
#[path = "dyson/receiver.rs"]
mod receiver;
#[path = "dyson/spans.rs"]
mod spans;
#[path = "dyson/swarm.rs"]
mod swarm;
#[path = "dyson/tender.rs"]
mod tender;

const HUB: V3 = v(0., 0., 120.);
const COUNT: usize = 48;
const WIDTHS: [f32; 6] = [1., 0.79, 0.62, 1.09, 0.73, 0.67];
const ORBITS: [[f32; 4]; 6] = [
    // normalized radius, inclination, node and roll (degrees)
    [1., 0., 0., 0.],
    [0.86, 36., 43., 23.],
    [0.74, -52., -30., -18.],
    [1.164, 58., -53., 42.],
    [1.345, -67., -44., 35.],
    [0.617, 11., 90., 67.],
];

fn euler(rotation: Quat) -> V3 {
    let [x, y, z] = rotation.axes();
    v((-z.y).clamp(-1., 1.).asin(), z.x.atan2(z.z), x.y.atan2(y.y)) * (180. / PI)
}
fn station(kind: u32, at: V3) -> Actor {
    let mut a = Actor::new(kind, at);
    a.body = GHOST;
    a.mat = Surface {
        color: ONE,
        rough: 0.31,
        metal: 0.7,
        glow: 0.,
        texture: -1,
    };
    a
}
fn mount(level: &mut Level, m: Mesh) -> Result<u32, String> {
    let kind = level.register(m)?;
    let mut a = station(kind, HUB);
    a.id = 100 + level.scene.actors.len() as u32;
    level.scene.spawn(a)?;
    Ok(kind)
}
fn lamp(level: &mut Level, offset: V3, rgb: V3, power: f32, radius: f32) -> Result<(), String> {
    let mut a = Actor::new(POINT, HUB + offset);
    a.range = radius;
    a.mat.color = rgb;
    a.mat.glow = power;
    level.scene.spawn(a)?;
    Ok(())
}
// Finite light sources cast shadows through the actual pipes and impeller.
// Aim the emitting face (local -Z) at a point in the receiver frame.
fn panel(
    level: &mut Level,
    at: V3,
    target: V3,
    size: [f32; 2],
    rgb: V3,
    power: f32,
    range: f32,
) -> Result<(), String> {
    let dir = (target - at).norm();
    let mut a = Actor::new(POINT, HUB + at);
    a.flags = RECT_LIGHT;
    a.size = v(size[0], size[1], 0.01);
    a.rot = v(dir.y.asin(), (-dir.x).atan2(-dir.z), 0.) * (180. / PI);
    a.mat.color = rgb;
    a.mat.glow = power;
    a.range = range;
    level.scene.spawn(a)?;
    Ok(())
}
fn rings(level: &mut Level) -> Result<(), String> {
    let mut span = [0; 3];
    let mut relay = [0; 2];
    for (i, key) in span.iter_mut().enumerate() {
        *key = level.register(spans::span(i as u8))?;
    }
    let layouts = [
        span[0],
        level.register(spans::variant(0, 1))?,
        level.register(spans::variant(0, 2))?,
    ];
    for (i, key) in relay.iter_mut().enumerate() {
        *key = level.register(spans::relay(i as u8))?;
    }
    for (i, [scale, incline, node, roll]) in ORBITS.into_iter().enumerate() {
        let plane = Quat::euler(v(incline, node, roll));
        for j in 0..COUNT {
            let angle = TAU * j as f32 / COUNT as f32;
            let q = plane * Quat::axis(Y, angle);
            let d = j.min(COUNT - 1 - j);
            let detail = if i > 0 || d > 3 {
                0
            } else if d == 0 {
                2
            } else {
                1
            };
            let kind = if detail == 0 {
                layouts[(j + j / 5 + j / 11 + i * 2) % 3]
            } else {
                span[detail]
            };
            let mut a = station(kind, q.rotate(HUB * scale));
            a.id = (1000 + i * 100 + j * 2) as u32;
            // Vary the width of the industrial decks without changing
            // the radius or the pitch of their docking collars.
            let width = WIDTHS[i];
            a.size = v(1., width, 1.) * scale;
            a.rot = euler(q);
            if i > 0 {
                a.flags |= NO_SHADOW;
            }
            level.scene.spawn(a)?;
            // The first junction carries three independently moving meshes.
            if i == 0 && j == 0 {
                continue;
            }
            a.id += 1;
            a.kind = relay[usize::from(detail > 0)];
            level.scene.spawn(a)?;
        }
    }
    Ok(())
}
fn build() -> Result<Level, String> {
    let mut l = Level::new(VOID, 42);
    l.scene.camera = Camera::new(v(58., 27., 249.), ZERO, 34.);
    for (index, value) in [
        (FLY, 1.),
        (SUN_AZ, 5.),
        (SUN_EL, 6.),
        (SUN_POWER, 6.),
        (SKY, 0.),
        (AMBIENT, 0.8),
        (MIST, 0.),
        (FOG, 0.),
        (HAZE, 0.),
        (CLOUDS, 0.),
        (SHAFTS, 0.),
        (EXPOSURE, -0.09),
        (CONTRAST, 1.088),
        (SATURATION, 0.90),
        (BLOOM, 0.235),
        (VIGNETTE, 0.68),
        (FOCUS, 150.),
        (APERTURE, 0.),
        (AO, 1.54),
        (BOUNCE, 0.42),
        (WIND, 0.),
        (WATER_ON, 0.),
    ] {
        l.scene.settings[index] = value;
    }
    let (shell, rotor, ring) = receiver::receiver();
    for m in [shell, rotor, ring] {
        mount(&mut l, m)?;
    }
    lamp(&mut l, v(0.2, 0.3, -1.92), v(1., 0.69, 0.42), 4.1, 3.8)?;
    // Blue service strip, low amber return and a rake across the conduit deck.
    panel(
        &mut l,
        v(3.21, 2.61, -2.51),
        v(1., 0., -1.),
        [2.28, 0.31],
        v(0.47, 0.81, 1.),
        42.,
        7.,
    )?;
    panel(
        &mut l,
        v(-2.51, -1.93, -1.79),
        v(-0.2, -0.5, -0.71),
        [0.22, 1.88],
        v(1., 0.5, 0.21),
        19.,
        5.3,
    )?;
    panel(
        &mut l,
        v(-8.66, 0.52, -2.23),
        v(-4.2, -2., -0.46),
        [2.24, 0.35],
        v(0.43, 0.78, 1.),
        51.,
        9.8,
    )?;
    lamp(&mut l, v(-2.66, 0.81, -1.5), v(0.17, 0.74, 1.), 2.8, 2.38)?;
    lamp(&mut l, v(-1., 2., 2.), v(0.86, 0.93, 1.), 12., 8.)?;
    lamp(&mut l, v(2., -3., 1.4), v(0.20, 0.64, 1.), 9., 7.)?;
    // The convoy flies below the maintenance gantry and back into shadow.
    panel(
        &mut l,
        v(47., -5.73, -13.1),
        v(50., -11., -20.),
        [5.36, 0.94],
        v(1., 0.63, 0.32),
        225.,
        15.4,
    )?;
    let service = l.register(tender::tender(1))?;
    let convoy = l.register(tender::tender(0))?;
    for k in 0..5 {
        let mut a = station(
            if k == 0 { service } else { convoy },
            v(41. + k as f32 * 6., 8., 94.),
        );
        a.rot = Y * 75.;
        a.id = 210 + k;
        l.scene.spawn(a)?;
    }
    for k in 0..10 {
        let mut jet = Actor::new(POINT, ZERO);
        jet.id = 220 + k;
        jet.flags |= SPOT_LIGHT;
        jet.size.x = 5.3;
        jet.mat.color = v(0.34, 0.63, 1.);
        jet.mat.glow = 0.;
        jet.range = 3.9;
        l.scene.spawn(jet)?;
    }
    // The collimated plumes point away from the hull. A short-range
    // emitter inside each exhaust column lights its surrounding shield.
    for k in 0..2 {
        let mut spill = Actor::new(POINT, ZERO);
        spill.id = 230 + k;
        spill.mat.color = v(0.25, 0.69, 1.);
        spill.mat.glow = 0.;
        spill.range = 2.32;
        l.scene.spawn(spill)?;
    }
    rings(&mut l)?;
    let rails = circuit::make(&mut l)?;
    let mut feeds = station(l.register(rails)?, ZERO);
    feeds.id = 3002;
    feeds.flags = NO_SHADOW;
    l.scene.spawn(feeds)?;
    let mut cage = station(l.register(lattice::make())?, ZERO);
    cage.id = 3000;
    cage.rot = v(-12., 10., 27.);
    cage.flags = NO_SHADOW;
    l.scene.spawn(cage)?;
    let mut sails = station(l.register(swarm::fleet())?, ZERO);
    sails.id = 3001;
    sails.flags = NO_SHADOW;
    l.scene.spawn(sails)?;
    Ok(l)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args_os()
        .nth(1)
        .ok_or("Pass a .scw destination")?;
    let l = build()?;
    let bytes = l.encode()?;
    println!(
        "{} actors, {} bytes, {} unique vertices",
        l.scene.actors.len(),
        bytes.len(),
        l.meshes.iter().map(|m| m.verts.len()).sum::<usize>()
    );
    for (i, m) in l.meshes.iter().enumerate() {
        println!("slot {i}  {} triangles", m.indices.len() / 3);
    }
    std::fs::write(out, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_round_trip_preserves_the_film_rig_and_closed_orbits() {
        let level = build().unwrap();
        let packed = level.encode().unwrap();
        let l = Level::decode(&packed).unwrap();
        assert_eq!(l.encode().unwrap(), packed);
        let a = &l.scene.actors;
        assert_eq!(a[3].kind, POINT);
        assert_eq!(
            a[0..3].iter().map(|o| o.id).collect::<Vec<_>>(),
            [100, 101, 102]
        );
        let find = |id: u32| a.iter().find(|actor| actor.id == id).unwrap();
        assert_eq!(find(3000).pos, ZERO);
        assert_eq!(find(3001).pos, ZERO);
        assert_eq!(find(3002).pos, ZERO);
        for id in 220..230 {
            assert_ne!(find(id).flags & SPOT_LIGHT, 0);
            assert_eq!(find(id).kind, POINT);
        }
        assert_ne!(find(210).kind, find(211).kind);
        for (i, [scale, ..]) in ORBITS.iter().enumerate() {
            let span = |j| find((1000 + 100 * i + 2 * (j % COUNT)) as u32);
            for j in 0..COUNT {
                let base = span(j);
                let plane = Quat::euler(base.rot);
                let next = span(j + 1).pos;
                let end = Quat::axis(Y, TAU / COUNT as f32).rotate(HUB);
                assert!((plane.rotate(HUB * *scale) - base.pos).len() < 0.001);
                assert!((plane.rotate(end * *scale) - next).len() < 0.001);
                if i != 0 || j != 0 {
                    assert_eq!(find(base.id + 1).pos, base.pos);
                }
            }
        }
    }

    #[test]
    fn emitters_fit_the_renderer_and_follow_the_rail_clock() {
        let level = build().unwrap();
        let actors = &level.scene.actors;
        let lamps = actors.iter().filter(|a| a.kind == POINT);
        assert!(lamps.clone().count() <= schwartz::scene::MAX_LIGHTS);
        assert_eq!(lamps.filter(|a| a.flags & RECT_LIGHT != 0).count(), 4);
        for (i, [scale, ..]) in ORBITS.iter().enumerate() {
            let find = |dir| {
                actors
                    .iter()
                    .find(|a| a.id == 240 + 2 * i as u32 + dir)
                    .unwrap()
            };
            let (left, right) = (find(0), find(1));
            assert_eq!(left.phase, right.phase);
            assert_eq!(left.amplitude, right.amplitude);
            assert!((left.speed * scale * 0.68 - 1.).abs() < 0.00001);
            assert_eq!(left.speed, -right.speed);
            assert_eq!(left.mat.glow, 0.);
        }
    }

    #[test]
    fn service_and_collector_meshes_have_consistent_normals() {
        let level = build().unwrap();
        for mesh in &level.meshes {
            for vertex in &mesh.verts {
                assert!((vertex.n.len2() - 1.).abs() < 0.001);
            }
            for face in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = face.map(|i| mesh.verts[i as usize]);
                let normal = (b.p - a.p).cross(c.p - a.p);
                assert!(normal.len2() > 1.0e-20);
                assert!(normal.dot(a.n + b.n + c.n) > 0.);
            }
        }
    }
}
