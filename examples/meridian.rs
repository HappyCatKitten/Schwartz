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

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Expected a base .scw path followed by a .scpart path";
    let level_path = args.next().ok_or(usage)?;
    let partition_path = args.next().ok_or(usage)?;
    if args.next().is_some() || level_path == partition_path {
        return Err(usage.into());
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
