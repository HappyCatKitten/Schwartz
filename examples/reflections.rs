//! Write a free-flight material study. The three stands share two meshes.
use schwartz::{
    level::Level,
    math::{v, ONE, Z},
    mesh::{Mesh, BASE},
    scene::{field, kind, Actor, Camera, Surface, GHOST},
    terrain::ALPINE,
};

fn build() -> Result<Level, String> {
    let mut level = Level::new(ALPINE, 0);
    let mut disk = Mesh::default();
    disk.rod(-Z * 0.085, Z * 0.085, 1.49, 104, BASE);
    let backing = level.register(disk)?;
    let mut ring = Mesh::default();
    ring.torus(Z * 0.095, 1.29, 0.020, 104, 8, BASE);
    let halo = level.register(ring)?;

    let scene = &mut level.scene;
    scene.settings[field::FLY] = 1.;
    scene.settings[field::SUN_AZ] = 44.;
    scene.settings[field::BLOOM] = 0.28;
    scene.settings[field::EXPOSURE] = -0.45;
    scene.camera = Camera::new(v(0., 4.3, 10.1), v(0., 2.24, -0.5), 40.);
    let mut place = |kind, at, size, color, metal, rough, glow| {
        let mut a = Actor::new(kind, at);
        a.size = size;
        a.mat = Surface {
            color,
            metal,
            rough,
            glow,
            texture: -1,
        };
        if glow > 0. {
            a.range = if kind == halo { 1.8 } else { 0.37 };
        }
        if kind == backing || kind == halo {
            a.body = GHOST;
        }
        scene.spawn(a)
    };

    let steel = v(0.13, 0.18, 0.24);
    // The foundation extends into the lake. Only the top slab is polished.
    place(
        kind::BOX,
        v(0., -0.8, 1.),
        v(11.6, 4.48, 11.6),
        steel,
        0.58,
        0.51,
        0.,
    )?;
    place(
        kind::BOX,
        v(0., 1.62, 1.),
        v(12., 0.36, 12.),
        v(0.37, 0.43, 0.48),
        0.96,
        0.19,
        0.,
    )?;

    // Hold size and metalness constant while changing tint and roughness.
    for (x, color, tint, rough) in [
        (-2.96, v(1., 0.74, 0.42), v(1., 0.55, 0.12), 0.10),
        (0., v(0.78, 0.85, 0.94), v(0.38, 0.88, 1.), 0.18),
        (2.96, v(0.92, 0.52, 0.35), v(1., 0.48, 0.16), 0.45),
    ] {
        for (y, diameter, height, paint, glow) in [
            (1.87, 2.21, 0.14, steel, 0.),
            (1.96, 2.02, 0.04, tint, 2.8),
            (2.06, 2.08, 0.16, steel, 0.),
            (2.185, 0.92, 0.09, steel, 0.),
        ] {
            let size = v(diameter, height, diameter);
            place(kind::CYLINDER, v(x, y, 0.), size, paint, 0.7, 0.36, glow)?;
        }
        place(
            kind::SPHERE,
            v(x, 3.04, 0.),
            ONE * 1.8,
            color,
            0.94,
            rough,
            0.,
        )?;
        let center = v(x * 1.10, 3.2, -1.);
        place(backing, center, ONE, steel, 0.46, 0.63, 0.)?;
        place(halo, center, ONE, tint, 0., 0.25, 3.6)?;
    }
    Ok(level)
}

fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "reflections.scw".into());
    let bytes = build()?.encode()?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    println!("Wrote {} ({} bytes)", path.to_string_lossy(), bytes.len());
    Ok(())
}

#[test]
fn shared_meshes_and_materials_survive_export() -> Result<(), String> {
    let bytes = build()?.encode()?;
    let restored = Level::decode(&bytes)?;
    assert_eq!(restored.meshes.len(), 2);
    let samples: Vec<_> = restored
        .scene
        .actors
        .iter()
        .filter(|a| a.kind == kind::SPHERE)
        .map(|a| (a.mat.metal, a.mat.rough))
        .collect();
    assert_eq!(samples, [(0.94, 0.10), (0.94, 0.18), (0.94, 0.45)]);
    assert_eq!(restored.encode()?, bytes);
    Ok(())
}
