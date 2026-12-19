//! Command-line asset pipeline. Every format is handled by the same
//! validators as the runtime. No file handling is linked into the engine.
#[path = "args.rs"]
mod args;
#[path = "cells.rs"]
mod cells;
#[path = "manifest.rs"]
mod manifest;
#[path = "output.rs"]
mod output;
#[path = "pages.rs"]
mod pages;

use args::Options;
use output::Output;
use schwartz::{
    level::{Level, MAX_BYTES},
    math::V3,
    model,
    scene::finish,
};
use std::{ffi::OsString, fs::File, io::Read, path::Path};

struct Source {
    kind: &'static str,
    bytes: usize,
    canonicalized: bool,
    transform: Option<(V3, f32)>,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let f = File::open(path).map_err(err)?;
    let meta = f.metadata().map_err(err)?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES as u64 {
        return Err("Supply a nonempty file of at most 64 MiB".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    f.take(meta.len() + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 != meta.len() {
        return Err("Input length changed while cooking".into());
    }
    Ok(bytes)
}

// Missing OBJ/GLB coordinates are represented as (0,0). A single sample
// across an entire model would make a successful texture mount look broken.
fn has_uv_triangle(mesh: &schwartz::mesh::Mesh) -> bool {
    mesh.indices.as_chunks::<3>().0.iter().any(|tri| {
        let [a, b, c] = tri.map(|i| mesh.verts[i as usize].uv.map(f64::from));
        (b[0] - a[0]) * (c[1] - a[1]) != (b[1] - a[1]) * (c[0] - a[0])
    })
}

fn source(o: &Options) -> Result<(Level, Source), String> {
    let bytes = read(&o.input)?;
    let ext = o
        .input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut info = Source {
        kind: "scw",
        bytes: bytes.len(),
        canonicalized: false,
        transform: None,
    };
    let mut level = match ext.as_str() {
        "scw" => {
            let level = Level::decode(&bytes)?;
            info.canonicalized = level.encode()? != bytes;
            level
        }
        "obj" | "glb" => {
            let mesh = if ext == "obj" {
                info.kind = "obj";
                model::from_obj(
                    std::str::from_utf8(&bytes).map_err(|_| "Expected UTF-8 OBJ data")?,
                )?
            } else {
                info.kind = "glb";
                model::from_glb(&bytes)?
            };
            if o.texture.is_some() && !has_uv_triangle(&mesh) {
                return Err("Model has no triangle with usable UVs. Export vt or TEXCOORD_0 before attaching --texture".into());
            }
            let (center, half) = mesh.bounds();
            let level = Level::showcase(mesh)?;
            info.transform = Some((center, 1.86 / half.max_component()));
            level
        }
        _ => return Err("Expected an input ending in .scw, .obj or .glb".into()),
    };
    if info.kind != "scw" && o.texture.is_some() {
        level.scene.actors[0].mat.texture = finish::STREAMED;
    }
    let streamed = level
        .scene
        .actors
        .iter()
        .any(|a| a.mat.texture == finish::STREAMED);
    if streamed != o.texture.is_some() {
        return Err(if streamed {
            "Level uses a streamed material. Supply its --texture FILE.sctex".into()
        } else {
            "No level actor uses texture -6. Assign a streamed material before specifying --texture"
                .into()
        });
    }
    Ok((level, info))
}

pub fn run(args: impl IntoIterator<Item = OsString>) -> Result<String, String> {
    let Some(o) = args::parse(args)? else {
        return Ok(args::HELP.into());
    };
    let (mut level, source) = source(&o)?;
    let original = level.scene.actors.len();
    let features = manifest::modules(&level.scene);
    let mut output = Output::new(&o.out)?;
    let slots = pages::prepare(&mut level, &o, |name, bytes| output.emit(name, bytes))?;
    let world = cells::split(&mut level, &o, &slots)?;
    if world.actors.len() != original
        || level.scene.actors.len() + world.details as usize != original
    {
        return Err("Actor count changed while splitting the world".into());
    }

    let stage = level.encode()?;
    // Check the emitted form, including all decoded root meshes.
    let verified = Level::decode(&stage)?;
    if verified.encode()? != stage {
        return Err("Level failed canonical round trip".into());
    }
    output.emit("game.scw", &stage)?;
    if !world.archive.is_empty() {
        output.emit("world.scpart", &world.archive)?;
    }
    #[cfg(not(feature = "texture_stream"))]
    let texture_bytes = 0;
    #[cfg(feature = "texture_stream")]
    let texture_bytes = if let Some(path) = &o.texture {
        output.texture(path)?
    } else {
        0
    };
    let report = manifest::report(&o, &source, &slots, &world, stage.len(), texture_bytes);
    output.emit("cook.json", report.as_bytes())?;
    output.finish(&manifest::project(&o, &features, &slots, &world))?;
    let archives = slots.iter().filter(|m| m.pages > 0).count();
    let pages: usize = slots.iter().map(|m| m.pages).sum();
    let streamable = archives > 0 || world.cells > 0 || texture_bytes > 0;
    let mut summary = format!(
        "{}\n{} persistent actors, {} details in {} cells, {archives} mesh archive(s) with {pages} page(s), {texture_bytes} texture bytes.",
        o.out.join("game.toml").display(),
        level.scene.actors.len(),
        world.details,
        world.cells,
    );
    if source.canonicalized {
        summary.push_str(
            "\nThe source contained noncanonical fields. Output uses the runtime decoder's values.",
        );
    }
    if o.pitch.is_some() && world.cells == 0 {
        summary.push_str("\nNo eligible scenery. All actor IDs remain in game.scw.");
    }
    if streamable {
        summary.push_str("\nBuild embedded or use --stream.");
    } else {
        summary.push_str("\nNo external attachments. Build without --stream.");
    }
    Ok(summary)
}
