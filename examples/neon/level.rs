//! Preserve the circuit rig. Only the body and shared wheel meshes gain
//! replacement pages. Glass, trim, point lamps and their order stay intact.
use schwartz::{
    cluster::{build_compact, BuildOptions, Catalog},
    level::{Level, MAX_BYTES},
    scene::kind::{CUSTOM, POINT},
};
use std::fs;
use std::io::Read;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn check_rig(level: &Level) -> Result<()> {
    for i in 0..11 {
        let expected = if i < 7 {
            (49001 + i, CUSTOM + i.min(3))
        } else {
            (49101 + i - 7, POINT)
        };
        if level.scene.actors.get(i as usize).map(|a| (a.id, a.kind)) != Some(expected) {
            return Err(
                "Expected Nightshift's car, wheels and four lights. Build slipstream with --night."
                    .into(),
            );
        }
    }
    Ok(())
}

fn prepare(level: &mut Level) -> Result<Vec<(usize, Vec<u8>)>> {
    check_rig(level)?;
    let mut files = Vec::new();
    for slot in [0, 3] {
        let mesh = level.meshes.get_mut(slot).ok_or("Missing vehicle mesh")?;
        // Broad leaves suit a single close-up subject. The four rotating
        // wheels share one set of pages, with instanced draws for each leaf.
        let data = build_compact(
            mesh,
            BuildOptions {
                leaf_triangles: 4096,
                weld: true,
            },
        )?;
        let catalog = Catalog::parse(&data)?;
        *mesh = catalog.mesh(0, &data)?;
        for page in 1..catalog.nodes.len() {
            catalog.mesh(page as u32, &data)?;
        }
        println!(
            "Slot {slot}  {} source triangles, {} coarse triangles, {} pages, {} bytes",
            catalog.source_triangles,
            catalog.nodes[0].triangles,
            catalog.nodes.len(),
            data.len()
        );
        files.push((slot, data));
    }
    Ok(files)
}

pub(super) fn cook(input: &Path, directory: &Path) -> Result<()> {
    let mut src = Vec::new();
    fs::File::open(input)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut src)?;
    let mut level = Level::decode(&src)?;
    let files = prepare(&mut level)?;
    let bytes = level.encode()?;
    let destination = directory.join("night.scw");
    if destination.exists() && fs::canonicalize(input)? == fs::canonicalize(&destination)? {
        return Err("Choose a separate output directory to keep the full-detail source.".into());
    }
    fs::create_dir_all(directory)?;
    for (slot, data) in files {
        fs::write(directory.join(format!("slot{slot}.scmesh")), data)?;
    }
    fs::write(destination, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::{
        math::{ONE, ZERO},
        mesh::{Mesh, BASE},
        scene::Actor,
        terrain::VOID,
    };

    #[test]
    fn cooking_keeps_the_circuit_actor_stream_and_requires_the_lamps() {
        let mut level = Level::new(VOID, 2);
        for _ in 0..4 {
            let mut mesh = Mesh::default();
            mesh.cuboid(ZERO, ONE, BASE);
            level.register(mesh).unwrap();
        }
        for i in 0..7 {
            let mut car = Actor::new(CUSTOM + i.min(3), ZERO);
            car.id = 49001 + i;
            level.scene.spawn(car).unwrap();
        }
        assert!(prepare(&mut level).is_err());
        for i in 0..4 {
            let mut lamp = Actor::new(POINT, ONE);
            lamp.id = 49101 + i;
            level.scene.spawn(lamp).unwrap();
        }
        let actors: Vec<_> = level.scene.actors.iter().map(Actor::encode).collect();
        let packs = prepare(&mut level).unwrap();
        let decoded = Level::decode(&level.encode().unwrap()).unwrap();
        assert_eq!(
            actors,
            decoded
                .scene
                .actors
                .iter()
                .map(Actor::encode)
                .collect::<Vec<_>>()
        );
        assert_eq!(packs.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 3]);
        for (slot, bytes) in packs {
            let root = Catalog::parse(&bytes).unwrap().mesh(0, &bytes).unwrap();
            assert_eq!(root.indices, decoded.meshes[slot].indices);
        }
    }
}
