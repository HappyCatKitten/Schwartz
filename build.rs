//! Specialize the shader sources for this crate's actual Cargo features.
//! No shader loader or feature interpreter is linked into the game.
use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn specialize(src: &str, modules: &BTreeSet<String>) -> String {
    let mut result = String::new();
    let mut active = true;
    let mut stack = Vec::new();
    for line in src.lines() {
        let directive = line.trim();
        if let Some(feature) = directive.strip_prefix("// @if ") {
            stack.push(active);
            active &= modules.contains(feature);
        } else if directive == "// @else" {
            active = *stack.last().expect("orphaned shader @else") && !active;
        } else if directive == "// @end" {
            active = stack.pop().expect("orphaned shader @end");
        } else if active {
            result.push_str(line);
            result.push('\n');
        }
    }
    assert!(stack.is_empty(), "unclosed shader directive");
    result
}

// Embedded packs keep their original byte ranges. External packs resolve
// relative to the installed executable even when launched from another dir.
fn attachment(spec: &str) -> String {
    if let Some(path) = spec.strip_prefix("embed:") {
        let path = PathBuf::from(path).canonicalize().expect("bundled pack");
        println!("cargo:rerun-if-changed={}", path.display());
        format!("Some(include_bytes!({path:?})),\"\"")
    } else {
        let filename = spec.strip_prefix("file:").expect("external pack path");
        assert_eq!(
            PathBuf::from(filename).file_name().and_then(|n| n.to_str()),
            Some(filename)
        );
        format!("None,{filename:?}")
    }
}

fn optional_attachment(name: &str) -> String {
    let key = format!("SCHWARTZ_{name}");
    println!("cargo:rerun-if-env-changed={key}");
    let source = env::var(&key).ok().filter(|s| !s.is_empty()).map_or_else(
        || "None".to_owned(),
        |s| format!("Some(({}))", attachment(&s)),
    );
    format!("pub const BUNDLED_{name}:Option<(Option<&[u8]>,&str)>={source};\n")
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let modules: BTreeSet<_> = env::vars_os()
        .filter_map(|(name, _)| {
            name.to_str()?
                .strip_prefix("CARGO_FEATURE_")
                .map(str::to_ascii_lowercase)
        })
        .filter(|f| f != "default")
        .collect();
    println!(
        "cargo:rustc-env=SCHWARTZ_MODULES={}",
        modules.iter().cloned().collect::<Vec<_>>().join(",")
    );
    if !modules.contains("renderer") {
        return;
    }
    println!("cargo:rerun-if-changed=shaders");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // A standalone renderer can stream a texture without pulling in levels.
    if modules.contains("desktop") && modules.contains("texture_stream") {
        fs::write(
            output.join("texture_bundle.rs"),
            optional_attachment("TEXTURE"),
        )
        .unwrap();
    }
    if modules.contains("desktop") && modules.contains("levels") {
        let mut bundle = String::new();
        for name in ["TITLE", "OBJECTIVE"] {
            let key = format!("SCHWARTZ_{name}");
            println!("cargo:rerun-if-env-changed={key}");
            let value = env::var(&key).unwrap_or_default();
            bundle += &format!("pub const BUNDLED_{name}: &str={value:?};\n");
        }
        let mut has_asset = false;
        for name in ["LEVEL", "MODEL"] {
            if name == "MODEL" && !modules.contains("models") {
                continue;
            }
            let key = format!("SCHWARTZ_{name}");
            println!("cargo:rerun-if-env-changed={key}");
            let init = match env::var(&key).ok().filter(|s| !s.is_empty()) {
                Some(path) => {
                    assert!(!has_asset, "Bundle one level or model at a time");
                    has_asset = true;
                    let file = PathBuf::from(path).canonicalize().expect("bundled asset");
                    assert!(
                        fs::metadata(&file).unwrap().len() <= 64 * 1024 * 1024,
                        "asset exceeds 64 MiB"
                    );
                    println!("cargo:rerun-if-changed={}", file.display());
                    format!("Some(include_bytes!({file:?}))")
                }
                None => "None".to_owned(),
            };
            bundle += &format!("pub const BUNDLED_{name}: Option<&[u8]>={init};\n");
        }
        if modules.contains("virtual_geometry") {
            println!("cargo:rerun-if-env-changed=SCHWARTZ_GEOMETRY");
            bundle += "pub const BUNDLED_VIRTUAL:&[(u32,Option<&[u8]>,&str)]=&[\n";
            for item in env::var("SCHWARTZ_GEOMETRY")
                .unwrap_or_default()
                .split(',')
                .filter(|s| !s.is_empty())
            {
                let index = item.parse::<u32>().expect("mesh slot");
                assert!(index < 256, "custom mesh out of range");
                let key = format!("SCHWARTZ_MESH_{index}");
                println!("cargo:rerun-if-env-changed={key}");
                let source = attachment(&env::var(key).expect("mesh attachment"));
                bundle += &format!("({index},{source}),\n");
            }
            bundle += "];\n";
        }
        if modules.contains("partition") {
            bundle += &optional_attachment("PARTITION");
        }
        fs::write(output.join("bundle.rs"), bundle).unwrap();
    }
    // The packager validates the structured graph and writes one immutable
    // generated artifact per graph. Direct Cargo builds use the base shaders.
    println!("cargo:rerun-if-env-changed=SCHWARTZ_MATERIAL_GRAPH");
    let graph = env::var_os("SCHWARTZ_MATERIAL_GRAPH").map(|path| {
        let path = PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", path.display());
        fs::read_to_string(path).expect("generated material graph")
    });
    println!("cargo:rerun-if-env-changed=SCHWARTZ_TEXTURE_LAYERS");
    let mut remap = String::new();
    if modules.contains("textures") {
        let ids = env::var("SCHWARTZ_TEXTURE_LAYERS").unwrap_or_else(|_| "0123456".into());
        assert!(!ids.is_empty() && ids.bytes().all(|i| (b'0'..=b'6').contains(&i)));
        assert!(ids.as_bytes().windows(2).all(|p| p[0] < p[1]));
        if ids.len() < 7 {
            assert!(
                !modules.contains("terrain"),
                "terrain requires all texture layers"
            );
            let lut = ('0'..='6')
                .map(|n| ids.find(n).unwrap_or(0).to_string())
                .collect::<Vec<_>>()
                .join(",");
            remap = format!("    layer = float(int[7]({lut})[int(layer)]);");
        }
        if modules.contains("desktop") {
            let array = |key| {
                ids.chars()
                    .map(|id| format!(r#"asset!("{key}{id}")"#))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let data = format!("([{}],[{}])", array("a"), array("n"));
            fs::write(output.join("texture_layers.rs"), data).unwrap();
        }
    }
    let mut flags = modules;
    if graph.is_some() {
        flags.insert("material_graph".to_owned());
    }
    for src in fs::read_dir("shaders").unwrap() {
        let entry = src.unwrap();
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let data = fs::read_to_string(entry.path()).unwrap();
        let mut shader = specialize(&data, &flags);
        if entry.file_name() == "geometry.frag" {
            if flags.contains("textures") {
                assert_eq!(shader.matches("    // @texture_layers").count(), 1);
                shader = shader.replace("    // @texture_layers", &remap);
            }
            if let Some(graph) = &graph {
                let (derivatives, cases) = graph.split_once('\n').expect("material shaders");
                for (marker, code) in [
                    ("    // @material_derivatives", derivatives),
                    ("    // @material_styles", cases),
                ] {
                    assert_eq!(
                        shader.matches(marker).count(),
                        1,
                        "{marker} in geometry.frag"
                    );
                    shader = shader.replace(marker, code);
                }
            }
        }
        fs::write(output.join(entry.file_name()), shader).unwrap();
    }
}
