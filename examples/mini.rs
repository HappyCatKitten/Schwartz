//! Highline. Recover three power cells on a rooftop transfer station.
//! The layout, meshes and actor actions share one .scw. See docs/mini.md.
use schwartz::{
    level::Level,
    math::*,
    mesh::{Finish, Mesh, IRON, RUBBER, STEEL},
    noise::Rng,
    scene::{field::*, kind::*, Actor, Camera, Scene, GHOST, GOAL, LIFT, NO_SHADOW, PATROL},
    terrain::STAGE,
};

const HEIGHT: f32 = 30.;
const CYAN: Finish = Finish(v(0.13, 0.9, 1.), 3.);
const GOLD: Finish = Finish(v(1., 0.52, 0.14), 3.);
const PEARL: Finish = Finish(v(0.79, 0.84, 0.89), 1.);
const BLUE: Finish = Finish(v(0.16, 0.24, 0.35), 5.);

// The tile occupies a unit box. Scaling an instance scales its collider too.
// The thin painted markings on the upper face don't need physics bodies.
fn tile() -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(ZERO, v(0.99, 0.74, 0.99), BLUE);
    m.cuboid(Y * 0.41, v(0.97, 0.17, 0.998), IRON);
    m.cuboid(-Y * 0.42, v(0.93, 0.16, 0.95), RUBBER);
    m.cuboid(Y * 0.45, v(0.73, 0.10, 0.977), PEARL);
    for s in [-1., 1.] {
        m.cuboid(v(s * 0.30, 0., 0.495), v(0.26, 0.055, 0.01), CYAN);
        m.cuboid(v(s * 0.30, -0.15, 0.495), v(0.26, 0.12, 0.01), IRON);
        m.cuboid(v(s * 0.43, 0.36, 0.), v(0.112, 0.28, 0.98), BLUE);
        m.cuboid(v(s * 0.48, 0.01, 0.), v(0.04, 0.095, 0.65), CYAN);
        m.cuboid(v(s * 0.39, 0.5, 0.), v(0.009, 0.01, 0.93), GOLD);
        for z in [-0.38, 0.38] {
            m.cuboid(v(s * 0.447, 0., z), v(0.106, 1., 0.09), STEEL);
            m.cuboid(v(s * 0.447, 0.5, z), v(0.045, 0.015, 0.05), RUBBER);
        }
    }
    m
}

fn pad() -> Mesh {
    let mut m = Mesh::default();
    for (h, r, finish) in [(0.023, 1.12, IRON), (0.036, 1., CYAN), (0.05, 0.92, BLUE)] {
        m.rod(ZERO, Y * h, r, 32, finish);
    }
    m
}

// Windows are tiny sections of the same mesh as the building. A block
// behind the gate can share geometry with a much taller distant tower.
fn tower(rng: &mut Rng, lights: Finish) -> Mesh {
    let mut m = Mesh::default();
    m.cuboid(Y * 0.48, v(0.96, 0.96, 0.96), BLUE);
    m.cuboid(Y * 0.975, v(0.71, 0.05, 0.68), IRON);
    m.cuboid(v(-0.31, 1.04, 0.2), v(0.025, 0.11, 0.025), STEEL);
    m.cuboid(v(-0.31, 1.093, 0.2), v(0.04, 0.01, 0.04), GOLD);
    for face in 0..4 {
        let q = Quat::axis(Y, PI * 0.5 * face as f32);
        let edge = |x, y| q.rotate(v(x, y, 0.487));
        m.block(edge(-0.37, 0.54), v(0.10, 0.85, 0.033), q, RUBBER);
        m.block(edge(0.39, 0.78), v(0.023, 0.32, 0.01), q, lights);
        for row in 0..24 {
            let y = 0.16 + 0.032 * row as f32;
            let left = rng.range(-0.28, 0.17);
            let right = rng.range(left + 0.07, 0.32);
            m.panel(
                [
                    edge(left, y),
                    edge(right, y),
                    edge(right, y + 0.009),
                    edge(left, y + 0.009),
                ],
                if rng.unit() < 0.62 { lights } else { RUBBER },
            );
        }
    }
    m
}

fn skyline(level: &mut Level) -> Result<(), String> {
    let mut rng = Rng(320);
    let warm = level.register(tower(&mut rng, GOLD))?;
    let cool = level.register(tower(&mut rng, Finish(v(0.54, 0.71, 1.), 3.)))?;
    for (count, radius) in [(36, 49.), (64, 92.), (84, 147.)] {
        for i in 0..count {
            let t = (i as f32 + 0.5) * TAU / count as f32;
            let dist = radius * rng.range(0.9, 1.15);
            let p = v(t.sin(), 0., -t.cos()) * dist;
            let mut building = Actor::new(if rng.unit() < 0.6 { cool } else { warm }, p);
            let w = rng.range(4., 9.);
            let height =
                rng.range(12., 46.) - 15. * smooth(0.94, 1., t.cos()) + (radius - 50.) * 0.17;
            building.size = v(w, height.max(9.), w * 0.8);
            building.body = GHOST;
            building.flags = NO_SHADOW;
            building.mat.glow = rng.range(0.18, 1.25);
            building.range = 0.1;
            level.scene.spawn(building)?;
        }
    }
    // The commuter line running below the station gives a sense of scale.
    let mut shell = Mesh::default();
    shell.cuboid(ZERO, ONE, IRON);
    for z in [-0.5, 0.5] {
        shell.cuboid(v(0., -0.18, z), v(0.98, 0.05, 0.01), GOLD);
        for x in [-0.35, -0.12, 0.12, 0.35] {
            shell.cuboid(
                v(x, 0.12, z),
                v(0.18, 0.29, 0.01),
                Finish(v(1., 0.74, 0.53), 3.),
            );
        }
    }
    let tram = level.register(shell)?;
    for (y, z, offset) in [(9., -25., -22.), (12., 18., 22.)] {
        let mut rail = Actor::new(BOX, v(0., y, z));
        rail.size = v(117., 0.7, 2.);
        rail.body = GHOST;
        rail.mat.color = BLUE.0;
        level.scene.spawn(rail)?;
        for i in 0..5 {
            let mut car = Actor::new(tram, v(offset + i as f32 * 4.5 - 9., y + 1.15, z));
            car.body = GHOST;
            car.size = v(4.4, 1.6, 1.9);
            car.mat.glow = 1.6;
            car.range = 0.1;
            car.action = PATROL;
            car.axis = X;
            car.amplitude = -2. * offset;
            car.speed = 0.31;
            car.phase = -0.5 * PI;
            level.scene.spawn(car)?;
        }
    }
    Ok(())
}

fn build() -> Result<Level, String> {
    let mut level = Level::new(STAGE, 0);
    skyline(&mut level)?;
    let deck = level.register(tile())?;
    let disc = level.register(pad())?;
    let scene = &mut level.scene;
    scene.settings[SUN_AZ] = -22.;
    scene.settings[SUN_EL] = -9.8;
    scene.settings[CLOUDS] = 0.;
    scene.settings[FOG] = 0.026;
    scene.settings[FOG_HEIGHT] = 31.;
    scene.settings[AMBIENT] = 3.3;
    scene.settings[HAZE] = 4.;
    scene.settings[EXPOSURE] = 0.05;
    scene.settings[VIGNETTE] = 0.45;
    scene.settings[SATURATION] = 0.98;
    scene.settings[WALK] = 5.;
    scene.settings[JUMP] = 6.9;
    scene.settings[GRAVITY] = 15.;
    scene.camera = Camera::new(v(0., HEIGHT + 4.4, 12.5), v(0., HEIGHT + 0.8, -6.), 60.);
    let mut spawn = Actor::new(SPAWN, v(0., HEIGHT, 11.));
    spawn.rot.x = -6.;
    scene.spawn(spawn)?;

    // The player can walk straight to the gate, but it stays dormant
    // until both of the outlying lifts have also been visited.
    for (z, length) in [(10., 4.), (6., 4.), (1., 6.)] {
        platform(scene, deck, v(0., HEIGHT, z), 4.5, length, None)?;
    }
    let mut stair = Actor::new(STAIR, v(0., HEIGHT + 0.8, -3.6));
    stair.size = v(4.5, 1.6, 3.2);
    scene.spawn(stair)?;
    platform(scene, deck, v(0., HEIGHT + 1.6, -8.6), 12., 6.8, None)?;
    let mut exit = Actor::new(GATE, v(0., HEIGHT + 4.7, -9.));
    exit.action = GOAL;
    exit.size = ONE * 11.;
    exit.range = 1.5;
    scene.spawn(exit)?;
    for side in [-1., 1.] {
        let mut support = Actor::new(BEAM, v(side * 4.05, HEIGHT * 0.5, -9.));
        support.size = v(1.7, HEIGHT, 1.7);
        support.mat.color = BLUE.0;
        scene.spawn(support)?;
        // The chevrons mark a forgiving takeoff point at walking speed.
        for x in [0.85, 1.24] {
            for z in [-1., 1.] {
                let mut arrow = Actor::new(BOX, v(side * x, HEIGHT + 0.006, 1. + z * 0.2));
                arrow.size = v(0.11, 0.01, 0.6);
                arrow.rot.y = -side * z * 45.;
                arrow.mat.color = v(0.66, 0.9, 1.);
                arrow.mat.glow = 0.7;
                arrow.range = 0.1;
                arrow.body = GHOST;
                scene.spawn(arrow)?;
            }
        }
        let mut lamp = Actor::new(LAMP, v(side * 2., HEIGHT, -1.7));
        lamp.size = ONE * 1.4;
        lamp.mat.glow = 3.;
        lamp.range = 4.2;
        scene.spawn(lamp)?;
        for (x, y) in [(4., 4.4), (1.6, 8.5)] {
            let mut light = Actor::new(POINT, v(x * side, HEIGHT + y, -6.5));
            light.mat.glow = 44.;
            light.mat.color = v(1., 0.64, 0.36);
            light.range = 5.;
            scene.spawn(light)?;
        }
    }

    for (i, x) in [0., -6.75, 6.75].into_iter().enumerate() {
        let pos = v(x, HEIGHT, if i == 0 { 6. } else { 1. });
        let mut base = Actor::new(disc, pos);
        base.body = GHOST;
        base.mat.glow = 1.8;
        base.range = 1.5;
        let mut cell = Actor::new(CHARGE, pos + Y * 1.21);
        cell.size = ONE * 1.18;
        cell.mat.glow = 6.;
        cell.range = 1.42;
        if i != 0 {
            // Giving independent actors a shared phase keeps the cell
            // and its illuminated pad in sync with their moving support.
            let phase = if x < 0. { 0. } else { PI };
            platform(scene, deck, pos, 4.5, 4.5, Some(phase))?;
            base.action = LIFT;
            motion(&mut base, phase);
            motion(&mut cell, phase);
        }
        scene.spawn(base)?;
        scene.spawn(cell)?;
        // Copy the pad's motion into its number bars. They stay lit when
        // the pickup disappears, so the two lifts are easy to tell apart.
        for bar in 0..=i {
            let mut mark = base;
            mark.kind = BOX;
            mark.pos += v(0.24 * bar as f32 - 0.12 * i as f32, 0.05, 0.);
            mark.size = v(0.115, 0.014, 0.7);
            mark.mat.color = CYAN.0;
            mark.range = 0.1;
            scene.spawn(mark)?;
        }
    }
    Ok(level)
}

fn motion(actor: &mut Actor, phase: f32) {
    actor.amplitude = 0.34;
    actor.speed = 1.7;
    actor.phase = phase;
}

fn platform(
    scene: &mut Scene,
    kind: u32,
    top: V3,
    width: f32,
    length: f32,
    phase: Option<f32>,
) -> Result<(), String> {
    let mut a = Actor::new(kind, top - Y * 0.45);
    a.size = v(width, 0.9, length);
    a.mat.glow = 1.7;
    a.range = 1.1;
    if let Some(t) = phase {
        a.action = LIFT;
        motion(&mut a, t);
    }
    scene.spawn(a)?;
    Ok(())
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "mini.scw".into());
    let bytes = build()?.encode()?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    println!("Wrote {path} ({} bytes)", bytes.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::{
        player::Input,
        runtime::{Game, EVENT_JUMP},
    };

    fn load() -> Scene {
        let bytes = build().unwrap().encode().unwrap();
        let level = Level::decode(&bytes).unwrap();
        assert_eq!(level.encode().unwrap(), bytes);
        level.scene
    }

    #[test]
    fn four_jumps_and_a_finish() {
        let scene = load();
        for (hz, side, wait) in [(24, -1., 0.18), (60, 1., 1.1), (144, -1., 0.4)] {
            let mut game = Game::new(&scene, &[], false);
            let mut jumps = 0;
            // Each leg is just a held WASD key and one optional Space tap.
            // No teleportation, injected velocity or direct changes to score.
            let mut walk = |seconds: f32, forward, strafe| {
                for frame in 0..(seconds * hz as f32).round() as i32 {
                    game.tick(
                        &scene,
                        1. / hz as f32,
                        Input {
                            forward,
                            strafe,
                            jump: strafe != 0. && frame == hz / 4,
                            ..Input::default()
                        },
                    );
                    jumps += u32::from(game.state.events & EVENT_JUMP != 0);
                    assert!(
                        game.player.feet.y > HEIGHT - 0.5,
                        "miss at {hz} Hz, {:?}",
                        game.player.feet
                    );
                }
            };
            walk(2., 1., 0.);
            for direction in [side, -side, -side, side] {
                walk(1.35, 0., direction);
                walk(wait, 0., 0.);
            }
            walk(2., 1., 0.);
            assert_eq!(jumps, 4);
            assert_eq!(game.state.collected, 3);
            assert!(game.state.completed && !game.player.flying);
        }
    }

    #[test]
    fn early_gate_and_missed_jump_keep_the_round_alive() {
        let scene = load();
        let mut game = Game::new(&scene, &[], false);
        let forward = Input {
            forward: 1.,
            ..Default::default()
        };
        let reset = Input {
            respawn: true,
            ..Default::default()
        };
        for _ in 0..240 {
            game.tick(&scene, 1. / 60., forward);
        }
        assert!(game.player.feet.z < -8.5);
        assert_eq!(game.state.collected, 1);
        assert!(!game.state.completed);
        game.tick(&scene, 1. / 60., reset);
        for _ in 0..120 {
            game.tick(&scene, 1. / 60., forward);
        }
        for _ in 0..60 {
            game.tick(
                &scene,
                1. / 60.,
                Input {
                    strafe: 1.,
                    ..Default::default()
                },
            );
        }
        assert!(game.player.feet.y < HEIGHT - 1.);
        game.tick(&scene, 1. / 60., reset);
        assert!((game.player.feet - v(0., HEIGHT, 11.)).len() < 0.05);
        assert_eq!(game.state.collected, 1);
        assert!(!game.state.completed);
    }
}
