//! Native file ranges and compile-time world attachments.
use super::{Config, Engine};
use schwartz::partition::{Asset, Budget};

pub const HELP: &str = "\
  --partition file.scpart         Stream world cells from a local file
  --cell-near metres              Detail radius
  --cell-far metres               Outer proxy radius
  --cell-limit count              Maximum resident detail cells
  --cell-requests count           Maximum local reads per update";

#[derive(Default)]
pub struct Options {
    path: Option<String>,
    pub budget: Budget,
}

impl Options {
    pub fn set(&mut self, flag: &str, value: String) -> Result<(), String> {
        let invalid = || format!("Invalid value for {flag}");
        match flag {
            "--partition" => {
                if self.path.is_some() || value.is_empty() {
                    return Err("Specify a single partition file".into());
                }
                self.path = Some(value);
            }
            "--cell-near" => self.budget.near = value.parse().map_err(|_| invalid())?,
            "--cell-far" => self.budget.far = value.parse().map_err(|_| invalid())?,
            "--cell-limit" => self.budget.cells = value.parse().map_err(|_| invalid())?,
            "--cell-requests" => self.budget.requests = value.parse().map_err(|_| invalid())?,
            _ => return Err(format!("Unknown option {flag}")),
        }
        Ok(())
    }
}

impl Config {
    pub fn mount_partition(&self, engine: &mut Engine) -> Result<(), String> {
        let load = |path: &std::path::Path| {
            Asset::open(path).map_err(|e| format!("{} {e}", path.display()))
        };
        if let Some(path) = &self.partition.path {
            engine.mount_partition_with_budget(load(path.as_ref())?, self.partition.budget)?;
            return Ok(());
        }
        // A replaced level owns a different mesh table. Only use a bundled
        // partition when its own base scene was selected.
        #[cfg(feature = "levels")]
        if self.asset.is_none() && self.scene.is_none() {
            if let Some((bytes, filename)) = schwartz::BUNDLED_PARTITION {
                let asset = match bytes {
                    Some(data) => Asset::embedded(data)?,
                    None => {
                        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                        load(&exe.with_file_name(filename))?
                    }
                };
                engine.mount_partition_with_budget(asset, self.partition.budget)?;
            }
        }
        Ok(())
    }
}

pub fn report(engine: &Engine) {
    if let Some(stream) = engine.partition() {
        let s = stream.stats();
        println!(
            "Partition {}/{} cells, {}/{} actors, {} proxies, {} fallbacks, {} limited",
            s.resident, s.cells, s.actors, s.source_actors, s.proxies, s.fallbacks, s.limited
        );
        println!(
            "World {} detail bytes, {} bytes read, {} evictions, {} faults, {} requests",
            s.bytes, s.total_read, s.total_evictions, s.total_faults, s.total_requests
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;

    #[test]
    fn overrides_are_checked_together() {
        let config = |args: &str| parse(args.split_whitespace().map(str::to_owned));
        let c = config(
            "--cell-far 60 --cell-near 48 --cell-limit 7 --cell-requests 2 --partition city.scpart",
        )
        .unwrap();
        assert_eq!(c.partition.path.as_deref(), Some("city.scpart"));
        let b = c.partition.budget;
        assert_eq!((b.near, b.far, b.cells, b.requests), (48., 60., 7, 2));
        for args in [
            "--partition",
            "--partition a --partition b",
            "--cell-near NaN",
            "--cell-far 20",
            "--cell-limit 0",
            "--cell-requests 129",
        ] {
            assert!(config(args).is_err(), "{args}");
        }
    }
}
