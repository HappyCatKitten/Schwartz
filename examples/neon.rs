//! Derive the film's streamed vehicle from the unmodified Nightshift level.
//! cargo run --release --example slipstream --features levels -- night.scw --night
//! cargo run --release --example neon --features clusters,levels -- night.scw dist/neon
#[path = "neon/level.rs"]
mod level;

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("Usage: neon <Nightshift.scw> <output-directory>".into());
    };
    level::cook(Path::new(input), Path::new(output))
}
