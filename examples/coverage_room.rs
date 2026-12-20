//! Opposed emissive faces plus a brighter, hidden pair competing for the
//! same card budget. All positions are in metres, all surface colors linear primaries.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
use schwartz::{
    level::Level,
    math::{v, ONE, V3, X, Y, Z, ZERO},
    mesh::{Finish, Mesh},
    radiance::cards::{cook_coverage, cook_layered, CaptureView, Config},
    scene::{Actor, Camera},
    terrain::VOID,
};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
fn panel(
    level: &mut Level,
    z: f32,
    positive: bool,
    color: V3,
    glow: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut m = Mesh::default();
    let p = v(-3., 97., z);
    let (a, b) = if positive {
        (X * 6., Y * 6.)
    } else {
        (Y * 6., X * 6.)
    };
    m.panel([p, p + a, p + a + b, p + b], Finish(ONE, 0.));
    let mut actor = Actor::new(level.register(m)?, ZERO);
    actor.mat.color = color;
    actor.mat.glow = glow;
    actor.mat.metal = 0.;
    level.scene.spawn(actor)?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass an output directory")?,
    );
    std::fs::create_dir_all(&dir)?;
    const PAIRS: usize = 48 * 48;
    let config = Config {
        center: v(0., 100., 1.625),
        pitch: 0.125,
        dims: [48, 48, 35],
    };
    let views = [0.1, 3.65].map(|z| CaptureView {
        camera: Camera::new(v(0., 100., z), v(0., 100., 1.875), 124.),
        size: [256, 256],
    });
    let gain = 2_f32.powf(8. * 24. / 255.) - 1.;
    for (name, offset, swap, dark) in [
        ("pair", 0.03125, false, false),
        ("swapped", 0.03125, true, false),
        ("coincident", 0., false, false),
        ("dark", 0.03125, false, true),
    ] {
        let mut level = Level::new(VOID, 0);
        // The extra source at -0.5 m is fully behind the lower receiver.
        // Screen-visible light on either receiver must never contain green.
        for (z, forward) in [(-0.55, false), (-0.45, true)] {
            panel(&mut level, z, forward, ONE, 3.)?;
        }
        panel(&mut level, 0., true, ONE, 0.)?;
        panel(&mut level, 3.75, false, ONE, 0.)?;
        for positive in [swap, !swap] {
            let z = if positive {
                1.875 + offset
            } else {
                1.875 - offset
            };
            let mat = if !positive {
                X
            } else if dark {
                ZERO
            } else {
                Z
            };
            panel(&mut level, z, positive, mat, gain)?;
        }
        let (data, stats) = cook_coverage(&level, &[], config, false, PAIRS, &views)?;
        assert_eq!(stats.thin, PAIRS);
        assert_eq!(stats.emissive, PAIRS);
        if name == "pair" {
            let old = cook_layered(&level, &[], config, false, PAIRS)?;
            assert_eq!(old.len(), data.len());
            std::fs::write(dir.join("legacy.bin"), old)?;
            std::fs::write(dir.join("room.scw"), level.encode()?)?;
        }
        std::fs::write(dir.join(format!("{name}.bin")), data)?;
        println!("{name} {stats:?}");
    }
    Ok(())
}
