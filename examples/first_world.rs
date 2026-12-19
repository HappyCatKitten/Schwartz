//! An editor-free first game. Walk down the pier and activate the beacon.
//! It removes the barrier. Take the blue cell, then pass through the arch.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh, BASE, IRON, IVORY, ORANGE, RUBBER, STEEL},
    scene::{field, kind::*, Actor, Camera, GHOST, GOAL, SPIN, SWITCH},
    terrain::ALPINE,
};

// A reusable custom mesh. The lines and the two rings are one draw batch.
fn beacon() -> Mesh {
    let mut m = Mesh::default();
    for z in [-0.12, 0.12] {
        m.torus(Z * z, 0.54, 0.033, 40, 6, BASE);
    }
    for i in 0..6 {
        let t = i as f32 * TAU / 6.;
        let p = v(t.cos(), t.sin(), 0.) * 0.54;
        m.rod(p - Z * 0.12, p + Z * 0.12, 0.034, 6, BASE);
    }
    m
}

// All of the slats, stripes and the illuminated stop indicator are one
// object. The standard box collider spans the closed barrier, including
// the small viewing slots. One switch can then remove the entire object.
fn safety_gate() -> Mesh {
    let mut m = Mesh::default();
    let red = Finish(v(1., 0.081, 0.026), 3.);
    let signal = Finish(v(1., 0.54, 0.13), 3.);
    for side in [-1., 1.] {
        let x = 0.464 * side;
        m.cuboid(X * x, v(0.072, 1., 0.94), IRON);
        m.cuboid(v(x, 0., 0.47), v(0.045, 0.97, 0.06), ORANGE);
        m.cuboid(v(x, 0.405, 0.513), v(0.02, 0.103, 0.05), signal);
        for y in [-0.46, -0.18, 0.18, 0.46] {
            m.cuboid(v(x, y, 0.51), v(0.07, 0.044, 0.12), STEEL);
        }
    }
    for y in [-0.42, -0.28, 0.28, 0.42] {
        m.cuboid(Y * y, v(0.88, 0.075, 0.58), STEEL);
        m.cuboid(v(0., y, 0.31), v(0.84, 0.045, 0.05), ORANGE);
    }
    m.cuboid(Z * 0.07, v(0.88, 0.33, 0.67), ORANGE);
    for side in [-1., 1.] {
        m.cuboid(v(0., side * 0.148, 0.41), v(0.86, 0.036, 0.04), IRON);
        for i in 0..4 {
            let x = (0.145 + i as f32 * 0.069) * side;
            m.block(
                v(x, 0., 0.41),
                v(0.034, 0.243, 0.025),
                Quat::axis(Z, side * 0.234),
                RUBBER,
            );
        }
    }
    m.cuboid(Z * 0.435, v(0.21, 0.36, 0.05), RUBBER);
    m.cuboid(Z * 0.465, v(0.175, 0.295, 0.034), IVORY);
    m.cuboid(Z * 0.49, v(0.16, 0.27, 0.03), IRON);
    m.cuboid(Z * 0.52, v(0.124, 0.053, 0.032), red);
    m
}

fn build() -> Result<Level, String> {
    let mut level = Level::new(ALPINE, 421);
    let symbol = level.register(beacon())?;
    let gate = level.register(safety_gate())?;
    let scene = &mut level.scene;
    scene.camera = Camera::new(v(7.7, 6.2, 0.), v(-0.2, 4.6, -14.), 52.);
    scene.settings[field::SUN_AZ] = 56.;
    scene.settings[field::SUN_EL] = 12.;
    scene.settings[field::WATER] = 0.7;
    // The top face of the deck is at y=2, with a matching spawn height.
    scene.spawn(Actor::new(SPAWN, v(0., 2., -3.)))?;
    for i in 0..8 {
        let z = -3. - 3. * i as f32;
        let mut tile = Actor::new(PLATFORM, v(0., 1.76, z));
        tile.size = v(4., 0.48, 3.);
        scene.spawn(tile)?;
        if i % 2 == 0 {
            for x in [-1.88, 1.88] {
                let mut post = Actor::new(PYLON, v(x, -0.5, z));
                post.size = ONE * 3.1;
                scene.spawn(post)?;
            }
        }
    }

    // spawn() returns a stable identifier. A switch may toggle a linked
    // actor's visibility and collisions in one fixed simulation step.
    let mut barrier = Actor::new(gate, v(0., 3.2, -10.));
    barrier.size = v(4., 2.4, 0.26);
    barrier.mat.glow = 4.;
    let door = scene.spawn(barrier)?;
    let mut switch = Actor::new(LAMP, v(-1.3, 2., -8.));
    switch.size = ONE * 1.6;
    switch.action = SWITCH;
    switch.range = 2.7;
    switch.link = door;
    switch.mat.color = v(0.13, 0.92, 1.);
    scene.spawn(switch)?;
    let mut marker = Actor::new(symbol, v(-1.3, 4.42, -8.));
    marker.action = SPIN;
    marker.body = GHOST;
    marker.mat.color = switch.mat.color;
    marker.mat.glow = 3.;
    scene.spawn(marker)?;

    scene.spawn(Actor::new(CHARGE, v(0., 3., -15.)))?;
    let mut exit = Actor::new(GATE, v(0., 5.48, -22.));
    exit.size = ONE * 13.;
    exit.action = GOAL;
    exit.range = 1.6;
    scene.spawn(exit)?;
    Ok(level)
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "pier.scw".into());
    let bytes = build()?.encode()?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    println!("Wrote {path} ({} bytes)", bytes.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::{player::Input, runtime::Game};

    #[test]
    fn switch_controls_the_route_after_reloading() {
        let scene = Level::decode(&build().unwrap().encode().unwrap())
            .unwrap()
            .scene;
        let cover = schwartz::flora::cover(
            &scene.ground,
            schwartz::flora::density(&scene.settings),
            scene.settings[field::WATER],
        );
        let mut game = Game::new(&scene, &cover, false);
        for _ in 0..180 {
            game.tick(
                &scene,
                1. / 60.,
                Input {
                    forward: 1.,
                    ..Default::default()
                },
            );
        }
        assert!(
            game.player.feet.z > -10. && game.state.near_switch != 0,
            "{:?}",
            game.player.feet
        );
        game.tick(
            &scene,
            1. / 60.,
            Input {
                interact: true,
                ..Default::default()
            },
        );
        for _ in 0..220 {
            game.tick(
                &scene,
                1. / 60.,
                Input {
                    forward: 1.,
                    ..Default::default()
                },
            );
            if game.state.completed {
                break;
            }
        }
        assert!(game.state.completed && game.state.collected == 1);
    }
}
