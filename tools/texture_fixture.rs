//! Diagnostic UV panel for tests/texture_web.mjs. Run from the repository root.
//!     cargo build --features levels,texture_stream --lib
//!     rustc --edition 2021 tools/texture_fixture.rs --extern schwartz=target/debug/libschwartz.rlib -o target/texture-fixture
//!     target/texture-fixture target/panel.scw target/panel.sctex
//! For other Cargo target directories substitute the actual target path.
use schwartz::{
    level::Level,
    math::{v, ONE},
    mesh::{Mesh, BASE},
    scene::{field, finish::STREAMED, Actor, Camera, Surface, GHOST},
    terrain::VOID,
    texture_stream::cook,
};

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [level, image] = args.as_slice() else {
        return Err("Usage: texture-fixture panel.scw panel.sctex".into());
    };
    if level == image {
        return Err("Choose separate paths for the level and the texture".into());
    }
    let mut scene = Level::new(VOID, 42);
    // One front-facing sheet lets the cache probe derive the exact visible
    // rectangle analytically, without demand from hidden sides or a back face.
    let center = v(0., 2., 0.05);
    let mut quad = Mesh::default();
    quad.panel(
        [
            v(-2., -2., 0.),
            v(2., -2., 0.),
            v(2., 2., 0.),
            v(-2., 2., 0.),
        ],
        BASE,
    );
    let mut panel = Actor::new(scene.register(quad)?, center);
    panel.body = GHOST;
    panel.size = ONE;
    panel.mat = Surface {
        color: ONE,
        texture: STREAMED,
        rough: 0.69,
        ..Default::default()
    };
    scene.scene.settings[field::AMBIENT] = 0.98;
    scene.scene.settings[field::SUN_POWER] = 4.;
    scene.scene.settings[field::FOG] = 0.;
    scene.scene.spawn(panel)?;
    scene.scene.camera = Camera::new(v(0., 2., 3.8), center, 54.);
    // The tight checker averages to a flat color at the coarsest level.
    // The broader green diagonal also makes transposed tiles easy to spot.
    let mut rgba = Vec::with_capacity(1024 * 1024 * 4);
    for y in 0..1024 {
        for x in 0..1024 {
            let c = if ((x / 4 + y / 4) & 1) == 0 {
                235u8
            } else {
                12u8
            };
            rgba.extend([c, ((y / 2 + x / 9) % 236 + 9) as u8, 255 - c, 255]);
        }
    }
    let bytes = cook(1024, 1024, &rgba)?;
    std::fs::write(level, scene.encode()?).map_err(|e| e.to_string())?;
    std::fs::write(image, bytes).map_err(|e| e.to_string())
}
