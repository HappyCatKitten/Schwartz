//! Offline level builder for Dyson Sphere. The same geometry runs on the
//! device and in a fixed-step film capture. Dimensions are in model metres.
use schwartz::{
    level::Level,
    math::*,
    mesh::Mesh,
    scene::{field::*, kind::POINT, Actor, Camera, Surface, GHOST, NO_SHADOW, SPOT_LIGHT},
    terrain::VOID,
};

#[path = "dyson/circuit.rs"]
mod circuit;
#[path = "dyson/lattice.rs"]
mod lattice;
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
    lamp(&mut l, v(2.64, 2.77, -1.92), v(0.6, 0.85, 1.), 9., 6.)?;
    lamp(&mut l, v(-3., 0.05, -1.66), v(0.54, 0.75, 1.), 4., 3.)?;
    lamp(&mut l, v(-1.6, -2.14, -1.04), v(1., 0.50, 0.18), 4., 2.8)?;
    lamp(&mut l, v(-1., 2., 2.), v(0.86, 0.93, 1.), 12., 8.)?;
    lamp(&mut l, v(2., -3., 1.4), v(0.20, 0.64, 1.), 9., 7.)?;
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
    rings(&mut l)?;
    let mut feeds = station(l.register(circuit::make())?, ZERO);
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
