//! A headless game saves in one region and restores with a fresh world stream.
use schwartz::{
    checkpoint,
    math::{v, X, Y, Z},
    partition::{cook, Asset, Budget, Cell, Stream},
    player::Input,
    runtime::Game,
    scene::{kind, Actor, Camera, Scene, DYNAMIC},
    terrain::STAGE,
};

fn regions() -> Result<Stream, String> {
    let mut cells = [Cell::new(0, 0), Cell::new(24, 0)];
    for cell in &mut cells {
        let p = X * (cell.x as f32 * 32.);
        let floor = Actor {
            size: v(10., 1., 10.),
            ..Actor::new(kind::PLATFORM, p + Y * 0.5)
        };
        let id = cell.push(floor)?;
        cell.proxy(Actor { id, ..floor })?;
        cell.push(Actor::new(kind::BOX, p + X * 3. + Y * 1.5))?;
    }
    let pack = cook(32., &cells)?;
    Stream::with_budget(
        Asset::from_bytes(pack)?,
        Budget {
            cells: 1,
            ..Budget::default()
        },
    )
}

fn level() -> Result<Scene, String> {
    let mut scene = Scene::blank(STAGE, 42);
    let eye = Y * 2.61;
    scene.camera = Camera::new(eye, eye - Z, 62.);
    scene.spawn(Actor {
        body: DYNAMIC,
        ..Actor::new(kind::CRATE, v(-2., 4., 0.))
    })?;
    Ok(scene)
}

fn main() -> Result<(), String> {
    let saved = {
        let scene = level()?;
        let mut game = Game::new(&scene, &[], false);
        let mut stream = regions()?;
        stream.update(game.camera().pos);
        game.sync_partition(&stream);
        for _ in 0..21 {
            game.tick(&scene, 1. / 60., Input::default());
        }
        assert!(!stream.has_cell(1));
        stream.set_hidden(1, 2, true)?;
        let inventory = br#"{"keys":2,"quest":"north pier"}"#;
        checkpoint::save(&scene, &game, Some(&stream), inventory)?
    };
    let scene = level()?;
    let mut fresh = regions()?;
    let restored = checkpoint::restore(&scene, &[], Some(&mut fresh), &saved)?;
    assert!(!fresh.has_cell(1));
    let mut game = restored.game;
    println!(
        "{} bytes, time {:.3} s, player at {:.2} m, crate velocity {:.2} m/s",
        saved.len(),
        game.state.time,
        game.player.feet.y,
        game.physics.bodies[1].velocity.y
    );
    println!("Inventory {}", String::from_utf8_lossy(&restored.user));
    fresh.update(X * 768.);
    game.sync_partition(&fresh);
    assert_eq!(fresh.active_cells(), [1]);
    assert_eq!(fresh.actors().len(), 1);
    assert_eq!(fresh.actors()[0].id, 1);
    println!("Region 1 loaded. Its floor is present and the hidden crate is gone.");
    Ok(())
}
