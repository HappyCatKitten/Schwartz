//! Run with cargo test --release --features desktop,storm_sky,ocean --test storm_native -- --ignored.
#![cfg(all(
    feature = "desktop",
    feature = "storm_sky",
    feature = "ocean",
    not(target_arch = "wasm32")
))]
#[allow(dead_code)]
#[path = "../native/window.rs"]
mod window;
use schwartz::{
    engine::Engine,
    gpu::host,
    math::v,
    scene::{field, Camera, Scene},
    terrain::VOID,
    weather::Conditions,
};

#[test]
#[ignore = "Requires a headless OpenGL context"]
fn scripted_storm_and_rewind() -> Result<(), String> {
    let _display = window::Headless::new(512, 288)?;
    host::init(512, 288);
    let mut scene = Scene::blank(VOID, 0);
    scene.settings[field::WATER_ON] = 3.;
    scene.settings[field::WATER] = 4.;
    scene.settings[field::MOTES] = 0.;
    scene.settings[field::SUN_AZ] = -21.;
    scene.settings[field::SUN_EL] = 18.;
    scene.settings[field::SUN_POWER] = 1.8;
    scene.camera = Camera::new(v(0., 6.45, 8.), v(0., 7.5, 0.), 56.);
    let mut engine = Engine::new(scene);
    engine.options.width = 512;
    engine.options.height = 288;
    engine.options.quality = 3;
    engine.options.taa = false;
    let mut capture = |clouds, age| {
        engine.renderer.weather.set(Conditions {
            clouds,
            ..Conditions::CLEAR
        });
        engine.renderer.weather.set_lightning(11., age, 1.);
        engine.rewind_effects();
        engine.draw();
        let (_, _, image) = host::readback();
        assert_eq!(host::check(), 0);
        image
    };
    let clear = capture(0.38, 2.);
    let dark = capture(0.96, 2.);
    let lit = capture(0.96, 0.04);
    let brightness =
        |image: &[u8]| image.chunks_exact(4).map(|p| p[2] as f32).sum::<f32>() / (512. * 288.);
    assert!(brightness(&dark) < 0.9 * brightness(&clear));
    assert!(brightness(&lit) > brightness(&dark) + 10.);
    assert!(capture(0.96, 1.2) == dark);
    Ok(())
}
