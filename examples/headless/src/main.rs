use schwartz_bowling::{bowl, STEPS};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: schwartz-bowling [offset_mm [--trace]]",
        )
    };
    let offset = args
        .next()
        .as_deref()
        .unwrap_or("0")
        .parse::<i32>()
        .map_err(|_| usage())?;
    let trace = match args.next().as_deref() {
        None => false,
        Some("--trace") if args.next().is_none() => true,
        _ => return Err(usage()),
    };
    let report = bowl(offset, trace);
    if trace {
        let mut out = io::BufWriter::new(io::stdout().lock());
        for word in report.trace {
            out.write_all(&word.to_le_bytes())?;
        }
        out.flush()
    } else {
        println!(
            r#"{{"modules":"{}","offset_mm":{},"ticks":{},"pins_down":{},"contacts":{}}}"#,
            schwartz::MODULES,
            offset.clamp(-1000, 1000),
            STEPS,
            report.pins_down,
            report.contacts
        );
        Ok(())
    }
}
