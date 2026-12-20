//! Meridian, an original coastal city assembled from a kit of modular meshes.
//! Run with --features partition,levels and pass the base and partition paths.
use schwartz::{
    level::Level,
    math::{v, Quat, ONE, PI, TAU, V3, X, Y, Z, ZERO},
    mesh::{Finish, Mesh},
    partition::{cook_with_level, Cell},
    scene::{field, finish, Actor, Camera, Scene, Surface, GHOST},
    terrain::VOID,
};
#[path = "meridian/forms.rs"]
mod forms;
use forms::*;
#[path = "meridian/boulevard.rs"]
mod boulevard;
#[path = "meridian/city.rs"]
mod city;
#[path = "meridian/harbor.rs"]
mod harbor;
#[path = "meridian/street.rs"]
mod street;
#[path = "meridian/towers.rs"]
mod towers;
#[path = "meridian/waterfront.rs"]
mod waterfront;
use city::*;
#[cfg(all(feature = "clusters", feature = "texture_stream"))]
#[path = "meridian/tide.rs"]
mod tide;
#[cfg(feature = "clusters")]
#[path = "meridian/scale.rs"]
mod scale;

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Expected a base .scw path followed by a .scpart path";
    let level_path = args.next().ok_or(usage)?;
    let partition_path = args.next().ok_or(usage)?;
    if args.next().is_some() || level_path == partition_path {
        return Err(usage.into());
    }
    #[cfg(all(feature = "clusters", feature = "texture_stream"))]
    if level_path == "--tide" {
        return tide::write(std::path::Path::new(&partition_path));
    }
    #[cfg(feature = "clusters")]
    if level_path == "--scale" {
        return scale::write(std::path::Path::new(&partition_path));
    }
    let (level, cells) = build()?;
    let base = level.encode()?;
    let bundle = cook_with_level(PITCH, &cells, &level)?;
    let instances: usize = cells.iter().map(|c| c.actors.len()).sum();
    let proxies: usize = cells.iter().map(|c| c.proxies.len()).sum();
    std::fs::write(&level_path, &base).map_err(|e| e.to_string())?;
    std::fs::write(&partition_path, &bundle).map_err(|e| e.to_string())?;
    println!(
        "Meridian, {} cells, {instances} instances, {proxies} proxies, {} shared meshes",
        cells.len(),
        level.meshes.len()
    );
    println!(
        "{} bytes base, {} bytes partition",
        base.len(),
        bundle.len()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::partition::{Asset, Stream};

    #[test]
    fn tour_and_restore_landmarks() -> Result<(), String> {
        let (level, cells) = build()?;
        let base = Level::decode(&level.encode()?)?;
        let asset = Asset::from_bytes(cook_with_level(PITCH, &cells, &base)?)?;
        asset.catalog().validate_level(&base)?;
        let mut world = Stream::new(asset);
        let mut landmarks = Vec::new();
        for (x, z) in [(-1, 0), (0, 0), (0, 1), (1, 1)] {
            landmarks.push(world.catalog().find(x, z).ok_or("missing landmark")?);
        }
        let visible = |world: &Stream, target, close| {
            let (actors, owners) = if close {
                (world.actors(), world.actor_cells())
            } else {
                (world.proxies(), world.proxy_cells())
            };
            actors
                .iter()
                .zip(owners)
                .any(|(a, &cell)| cell == target && a.id == 1)
        };
        let harbor = v(0., 8., 48.);
        let offshore = v(0., 8., 330.);
        // The streaming budget allows four requests per update.
        for _ in 0..world.budget().cells {
            world.update(harbor);
            if world.stats().resident == world.stats().wanted {
                break;
            }
        }
        for &cell in &landmarks {
            assert!(visible(&world, cell, true));
            world.set_hidden(cell, 1, true)?;
        }
        for eye in [harbor, offshore] {
            world.update(eye);
            for &cell in &landmarks {
                assert!(!visible(&world, cell, true) && !visible(&world, cell, false));
            }
        }
        for &cell in &landmarks {
            world.clear_override(cell, 1)?;
        }
        world.update(offshore);
        for &cell in &landmarks {
            assert!(visible(&world, cell, false));
        }
        for eye in VIEWS
            .map(|view| view.0)
            .into_iter()
            .chain((0..=40).map(|k| v(0., 6., 128. - k as f32 * 32.)))
        {
            world.update(eye);
            let s = world.stats();
            assert!(s.proxies > 0 && s.proxies <= world.budget().proxies);
            assert!(s.actors <= world.budget().actors);
            assert_eq!(s.total_faults, 0);
        }
        assert!(world.stats().total_evictions > 0);
        Ok(())
    }
}
