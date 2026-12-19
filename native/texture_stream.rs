//! Native SCTILE ranges. The optional bundle is independent of level loading.
use super::{Config, Engine};
use schwartz::texture_stream::{Asset, Budget, PAGE_BYTES};

include!(concat!(env!("OUT_DIR"), "/texture_bundle.rs"));

pub const HELP: &str = "\
  --texture file.sctex           Stream a tiled image for material texture -6
  --texture-pages count          Physical page slots including the root
  --texture-requests count       Maximum tile uploads per update";

#[derive(Default)]
pub struct Options {
    path: Option<String>,
    budget: Budget,
}

impl Options {
    pub fn set(&mut self, flag: &str, value: String) -> Result<(), String> {
        let invalid = || format!("Invalid value for {flag}");
        match flag {
            "--texture" => {
                if self.path.is_some() || value.is_empty() {
                    return Err("Specify a single texture file".into());
                }
                self.path = Some(value);
            }
            "--texture-pages" => self.budget.slots = value.parse().map_err(|_| invalid())?,
            "--texture-requests" => {
                let n: u32 = value.parse().map_err(|_| invalid())?;
                self.budget.uploads = n;
                self.budget.pending = Budget::default().pending.max(n);
                self.budget.transfer_bytes =
                    n.checked_mul(PAGE_BYTES as u32).ok_or_else(invalid)?;
            }
            _ => return Err(format!("Unknown option {flag}")),
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        self.budget.validate()
    }
}

impl Config {
    pub fn mount_texture(&self, engine: &mut Engine) -> Result<(), String> {
        let load = |path: &std::path::Path| {
            Asset::open(path).map_err(|e| format!("{} {e}", path.display()))
        };
        let asset = if let Some(path) = &self.texture.path {
            load(path.as_ref())?
        } else {
            // An explicit replacement scene owns its own materials.
            #[cfg(feature = "levels")]
            if self.asset.is_some() {
                return Ok(());
            }
            if self.scene.is_some() {
                return Ok(());
            }
            let Some((bytes, filename)) = BUNDLED_TEXTURE else {
                return Ok(());
            };
            if let Some(data) = bytes {
                Asset::embedded(data)?
            } else {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                load(&exe.with_file_name(filename))?
            }
        };
        engine.mount_texture(asset, self.texture.budget)?;
        Ok(())
    }
}

pub fn report(engine: &Engine) {
    if let Some(cache) = engine.texture() {
        let s = cache.stats();
        println!(
            "Texture {}/{} tiles, {} bytes resident, {} fallbacks, {} limited",
            s.resident, s.pages, s.bytes, s.fallbacks, s.limited
        );
        println!(
            "Texture {} bytes read, {} uploads, {} evictions, {} faults, {} requests",
            s.total_read, s.total_uploads, s.total_evictions, s.total_faults, s.total_requests
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{super::parse, PAGE_BYTES};
    #[test]
    fn texture_limits_and_input_are_checked_before_startup() {
        let config = |args: &str| parse(args.split_whitespace().map(str::to_owned));
        let c = config("--texture-pages 17 --texture-requests 3 --texture image.sctex").unwrap();
        assert_eq!(c.texture.path.as_deref(), Some("image.sctex"));
        let b = c.texture.budget;
        assert_eq!(
            (b.slots, b.uploads, b.transfer_bytes),
            (17, 3, 3 * PAGE_BYTES as u32)
        );
        for args in [
            "--texture",
            "--texture a --texture b",
            "--texture-pages 0",
            "--texture-pages 1025",
            "--texture-requests 0",
            "--texture-requests 129",
            "--texture-requests 4294967295",
        ] {
            assert!(config(args).is_err(), "{args}");
        }
    }
}
