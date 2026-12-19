//! Parse cooker options before opening a file or creating a directory.
use std::{collections::BTreeSet, ffi::OsString, path::PathBuf};

pub const HELP: &str = r#"cook INPUT.{scw,obj,glb} --out NEW_DIRECTORY [options]

  --pages auto|all|none|0,3     Referenced custom mesh slots to page
                                (auto selects meshes larger than a leaf)
  --leaf COUNT                  Target triangles per leaf, 32..4096 (768)
  --compact                     Quantize positions and normals in pages
  --cells METRES                Move eligible static scenery into cells
                                of this width, 1..8192 (off by default)
  --keep ID,ID                  Keep listed actor IDs in the base level
  --texture FILE.sctex          Tile archive for the model or existing
                                streamed material (needs texture_stream)
  --title TEXT                  Game title (defaults to input stem)
  --objective TEXT              Message for the player

Creates game.toml, game.scw, cook.json and any required attachments.
The output directory must be new. For mountain levels or height edits,
include terrain in the Cargo features. See docs/cook.md for examples."#;

#[derive(Debug)]
pub enum Pages {
    Auto,
    All,
    None,
    Slots(BTreeSet<u32>),
}

pub struct Options {
    pub input: PathBuf,
    pub out: PathBuf,
    pub pages: Pages,
    pub leaf: u32,
    pub compact: bool,
    pub pitch: Option<f32>,
    pub keep: BTreeSet<u32>,
    pub texture: Option<PathBuf>,
    pub title: String,
    pub objective: Option<String>,
}

fn ids(s: &str, lo: u32, hi: u32) -> Result<BTreeSet<u32>, String> {
    let mut result = BTreeSet::new();
    for piece in s.split(',') {
        let id = piece
            .parse::<u32>()
            .ok()
            .filter(|n| (lo..=hi).contains(n))
            .ok_or_else(|| {
                format!("Expected comma-separated integers {lo}..{hi}, found {piece:?}")
            })?;
        if !result.insert(id) {
            return Err(format!("Duplicate ID {id}"));
        }
    }
    Ok(result)
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Options>, String> {
    let mut args = args.into_iter();
    let mut input = None;
    let mut out = None;
    let mut pages = Pages::Auto;
    let mut leaf = 768;
    let mut compact = false;
    let mut pitch = None;
    let mut keep = BTreeSet::new();
    let mut texture = None;
    let mut title = None;
    let mut objective = None;
    let mut seen = BTreeSet::new();
    while let Some(arg) = args.next() {
        if !arg.as_encoded_bytes().starts_with(b"-") {
            if input.replace(PathBuf::from(arg)).is_some() {
                return Err("Expected one input file".into());
            }
            continue;
        }
        let flag = arg.to_str().ok_or("Expected a UTF-8 option name")?;
        if !seen.insert(arg.clone()) {
            return Err(format!("Repeated option {flag}"));
        }
        let mut next = || {
            args.next()
                .filter(|value| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"--"))
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        let mut text = || {
            next()?
                .into_string()
                .map_err(|_| format!("Expected UTF-8 text after {flag}"))
        };
        match flag {
            "-h" | "--help" => return Ok(None),
            "--out" => out = Some(PathBuf::from(next()?)),
            "--title" => title = Some(text()?),
            "--objective" => objective = Some(text()?),
            "--texture" => texture = Some(PathBuf::from(next()?)),
            "--compact" => compact = true,
            "--keep" => keep = ids(&text()?, 1, 60000)?,
            "--cells" => {
                pitch = Some(
                    text()?
                        .parse::<f32>()
                        .ok()
                        .filter(|x| (1.0..=8192.).contains(x))
                        .ok_or("Expected --cells METRES between 1 and 8192")?,
                )
            }
            "--leaf" => {
                leaf = text()?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (32..=4096).contains(n))
                    .ok_or("Expected --leaf COUNT between 32 and 4096")?
            }
            "--pages" => {
                pages = match text()?.as_str() {
                    "auto" => Pages::Auto,
                    "all" => Pages::All,
                    "none" => Pages::None,
                    list => Pages::Slots(ids(list, 0, 255)?),
                }
            }
            _ => return Err(format!("Unknown option {flag}")),
        }
    }
    let input = input.ok_or("Expected a .scw, .obj or .glb input")?;
    let out = out.ok_or("Expected --out NEW_DIRECTORY")?;
    if out.file_name().is_none() {
        return Err("Select a new output directory".into());
    }
    if texture.is_some() && !cfg!(feature = "texture_stream") {
        return Err("Add texture_stream to the cooker Cargo features to attach an .sctex".into());
    }
    if pitch.is_none() && !keep.is_empty() {
        return Err("--keep requires --cells".into());
    }
    if matches!(pages, Pages::None) && (compact || seen.contains(std::ffi::OsStr::new("--leaf"))) {
        return Err("--compact and --leaf require mesh pages".into());
    }
    let title = title.unwrap_or_else(|| {
        input
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    if title.trim().is_empty() {
        return Err("Expected a nonempty title".into());
    }
    Ok(Some(Options {
        input,
        out,
        pages,
        leaf,
        compact,
        pitch,
        keep,
        texture,
        title,
        objective,
    }))
}
