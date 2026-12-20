//! Native offline surface-card and distance-field cooker.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use schwartz::{
        level::{Level, MAX_BYTES},
        math::v,
        radiance::cards::{cook_layered, Config},
    };
    use std::{env, fs, io::Read, path::Path};

    const HELP: &str =
        "surface_cards LEVEL.scw BOUNCE.bin CARDS.bin [--center X Y Z] [--pitch M] [--dims X Y Z] [--precise-emission] [--secondary-cards N]
Secondary projection budget 0–131072. SCCARDS2 needs the layered_cards runtime.
Use - as BOUNCE.bin for a procedural level with no imported materials.
Defaults cover Lower Sector at (-4, 6.75, 7) with 160 × 80 × 160 cells of 0.375 m.";

    fn read(path: &str, limit: usize) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    let mut args = env::args().skip(1);
    let input = args.next().ok_or(HELP)?;
    if matches!(input.as_str(), "--help" | "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let table = args.next().ok_or(HELP)?;
    let output = args.next().ok_or(HELP)?;
    let mut config = Config::default();
    let mut precise = false;
    let mut secondary = 0;
    while let Some(flag) = args.next() {
        let mut next = || args.next().ok_or(HELP);
        match flag.as_str() {
            "--center" => config.center = v(next()?.parse()?, next()?.parse()?, next()?.parse()?),
            "--precise-emission" => precise = true,
            "--secondary-cards" => secondary = next()?.parse()?,
            "--pitch" => config.pitch = next()?.parse()?,
            "--dims" => config.dims = [next()?.parse()?, next()?.parse()?, next()?.parse()?],
            _ => return Err(HELP.into()),
        }
    }
    if Path::new(&output).exists() {
        let dest = fs::canonicalize(&output)?;
        if dest == fs::canonicalize(&input)? || (table != "-" && dest == fs::canonicalize(&table)?)
        {
            return Err("Choose an output path distinct from both inputs".into());
        }
    }
    let level = Level::decode(&read(&input, MAX_BYTES)?)?;
    let maps = if table == "-" {
        Vec::new()
    } else {
        read(&table, 8 << 20)?
    };
    let data = cook_layered(&level, &maps, config, precise, secondary)?;
    let count = u32::from_le_bytes(data[20..24].try_into()?);
    let extras = u32::from_le_bytes(data[40..44].try_into()?);
    if secondary > 0 {
        println!(
            "{extras} secondary projections across {} occupied cells",
            count - extras
        );
    }
    fs::write(&output, &data)?;
    println!(
        "{count} cards in {:?} cells at {} m, {} bytes in {output}",
        config.dims,
        config.pitch,
        data.len()
    );
    Ok(())
}
