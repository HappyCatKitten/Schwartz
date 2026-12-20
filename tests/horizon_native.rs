//! Run with cargo test --release --features desktop,horizon_ao --test horizon_native -- --ignored.
#![cfg(all(
    feature = "desktop",
    feature = "horizon_ao",
    not(target_arch = "wasm32")
))]
#[allow(dead_code)]
#[path = "../native/window.rs"]
mod window;
use schwartz::{
    engine::Engine,
    gpu::host,
    math::v,
    render::horizon::HorizonAO,
    scene::{field, kind, Actor, Camera, Scene},
    terrain::VOID,
};

#[test]
#[ignore = "Requires a headless OpenGL context"]
fn wall_contact() -> Result<(), String> {
    let _display = window::Headless::new(512, 288)?;
    host::init(512, 288);
    let mut scene = Scene::blank(VOID, 0);
    scene.settings[field::AO] = 1.;
    scene.settings[field::BOUNCE] = 0.;
    scene.camera = Camera::new(v(0., 100., 4.), v(0., 100., 0.), 50.);
    let mut wall = Actor::new(kind::BOX, v(0., 100., -0.05));
    wall.size = v(16., 12., 0.1);
    scene.spawn(wall)?;
    let mut step = Actor::new(kind::BOX, v(1.5, 100., 0.225));
    step.size = v(3., 9., 0.45);
    scene.spawn(step)?;
    let mut engine = Engine::new(scene);
    engine.options.width = 512;
    engine.options.height = 288;
    engine.options.quality = 2;
    engine.options.debug = 3;
    engine.options.taa = false;
    let mut capture = |option| {
        engine.set_horizon_ao(option).unwrap();
        engine.rewind_effects();
        engine.draw();
        let (_, _, image) = host::readback();
        assert_eq!(host::check(), 0);
        image
    };
    let before = capture(None);
    for full in [false, true] {
        let image = capture(Some(HorizonAO {
            full,
            ..Default::default()
        }));
        let value = |x: usize| {
            (72..216)
                .map(|y| image[4 * (y * 512 + x)] as f32)
                .sum::<f32>()
                / 144.
        };
        assert!(value(112) > 250. && value(253) < value(112) - 25.);
        assert!(before != image);
    }
    assert!(capture(None) == before);
    Ok(())
}
