//! Output only relative paths and stable values. No time, user or source
//! directory is recorded in a shipped project.
use super::{
    args::Options,
    cells::{Layout, Place},
    pages::MeshInfo,
    Source,
};
use schwartz::scene::{self, field, kind};
use std::fmt::Write;

// JSON and TOML share this subset of basic-string escapes.
fn quote(s: &str) -> String {
    let mut result = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c.is_control() => write!(&mut result, "\\u{:04x}", c as u32).unwrap(),
            _ => result.push(ch),
        }
    }
    result.push('"');
    result
}

pub fn modules(s: &scene::Scene) -> Vec<&'static str> {
    let mut out = vec![];
    let actors = &s.actors;
    if actors
        .iter()
        .any(|a| a.action != scene::STILL || a.kind == kind::SPAWN || a.body == scene::DYNAMIC)
    {
        out.push("gameplay");
    }
    if actors.iter().any(|a| a.mat.texture >= 0) {
        out.push("textures");
    }
    if actors.iter().any(|a| (-5..=-2).contains(&a.mat.texture)) {
        out.push("finishes");
    }
    if s.settings[field::WATER_ON] > 0.5 {
        out.push("water");
    }
    if s.settings[field::FOREST] > 0. || s.settings[field::MEADOW] > 0. {
        out.push("flora");
    }
    if s.settings[field::SCREE] > 0. {
        out.push("scans");
    }
    out
}

pub fn project(o: &Options, features: &[&str], slots: &[MeshInfo], world: &Layout) -> String {
    let mut out = format!(
        "[game]\ntitle = {}\nlevel = \"game.scw\"\n",
        quote(&o.title)
    );
    if let Some(text) = &o.objective {
        writeln!(out, "objective = {}", quote(text)).unwrap();
    }
    if world.cells > 0 {
        out.push_str("partition = \"world.scpart\"\n");
    }
    if o.texture.is_some() {
        out.push_str("texture = \"material.sctex\"\n");
    }
    let list = features
        .iter()
        .map(|name| quote(name))
        .collect::<Vec<_>>()
        .join(", ");
    writeln!(out, "\n[engine]\nmodules = [{list}]").unwrap();
    if slots.iter().any(|m| m.pages > 0) {
        out.push_str("\n[geometry]\n");
        for m in slots.iter().filter(|m| m.pages > 0) {
            writeln!(out, "{} = {}", m.slot, quote(&m.file())).unwrap();
        }
    }
    out
}

pub fn report(
    o: &Options,
    source: &Source,
    slots: &[MeshInfo],
    world: &Layout,
    level_bytes: usize,
    texture_bytes: usize,
) -> String {
    let mut s = format!("{{\n  \"version\": 1,\n  \"title\": {},\n", quote(&o.title));
    writeln!(
        s,
        "  \"source\": {{\"format\": {}, \"bytes\": {}, \"canonicalized\": {}}},",
        quote(source.kind),
        source.bytes,
        source.canonicalized
    )
    .unwrap();
    if let Some((c, k)) = source.transform {
        writeln!(
            s,
            "  \"model\": {{\"center\": [{}, {}, {}], \"scale\": {k}}},",
            c.x, c.y, c.z
        )
        .unwrap();
    }
    writeln!(
        s,
        "  \"base\": {{\"bytes\": {level_bytes}, \"actors\": {}}},",
        world.actors.len() - world.details as usize
    )
    .unwrap();
    writeln!(s, "  \"textureBytes\": {texture_bytes},").unwrap();
    writeln!(s,"  \"partition\": {{\"pitch\": {}, \"cells\": {}, \"details\": {}, \"proxies\": {}, \"bytes\": {}, \"directoryBytes\": {}}},",
        o.pitch.map_or_else(||"null".to_string(),|x|x.to_string()),world.cells,world.details,world.proxies,world.archive.len(),world.directory).unwrap();
    writeln!(
        s,
        "  \"leafTarget\": {}, \"compact\": {},",
        o.leaf, o.compact
    )
    .unwrap();
    s.push_str("  \"meshes\": [");
    for (i, m) in slots.iter().enumerate() {
        if i != 0 {
            s.push(',');
        }
        let file = if m.pages == 0 {
            "null".to_string()
        } else {
            quote(&m.file())
        };
        write!(s,"\n    {{\"slot\": {}, \"file\": {file}, \"triangles\": {}, \"baseTriangles\": {}, \"pages\": {}, \"bytes\": {}, \"initialBytes\": {}}}",
            m.slot,m.source,m.base,m.pages,m.bytes,m.initial).unwrap();
    }
    s.push_str("\n  ],\n  \"actors\": [");
    for (i, (id, place)) in world.actors.iter().enumerate() {
        if i != 0 {
            s.push(',');
        }
        write!(s, "\n    {{\"id\": {id}, ").unwrap();
        match place {
            Place::Base(reason) => {
                write!(s, "\"base\": true, \"reason\": {}", quote(reason)).unwrap()
            }
            Place::Cell {
                cell,
                x,
                z,
                local,
                proxy,
            } => {
                let kind = proxy.map_or_else(|| "null".to_string(), |k| k.to_string());
                write!(s,"\"base\": false, \"cell\": {cell}, \"x\": {x}, \"z\": {z}, \"local\": {local}, \"proxyKind\": {kind}").unwrap();
            }
        }
        s.push('}');
    }
    s.push_str("\n  ]\n}\n");
    s
}
