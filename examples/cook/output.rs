//! Write only new files in a directory exclusively claimed by this run.
//! The manifest appears last. On failure, unlink just our own files.
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

pub struct Output<'a> {
    root: &'a Path,
    created: Vec<PathBuf>,
    committed: bool,
}
impl<'a> Output<'a> {
    pub fn new(root: &'a Path) -> Result<Self, String> {
        if let Some(parent) = root.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::create_dir(root)
            .map_err(|e| format!("Expected a new output directory at {}: {e}", root.display()))?;
        Ok(Self {
            root,
            created: vec![],
            committed: false,
        })
    }

    fn file(&mut self, name: &str) -> Result<File, String> {
        let path = self.root.join(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.created.push(path);
        Ok(file)
    }
    pub fn emit(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.file(name)?
            .write_all(bytes)
            .map_err(|e| format!("{name}: {e}"))
    }
    pub fn finish(mut self, manifest: &str) -> Result<(), String> {
        self.emit("game.toml", manifest.as_bytes())?;
        self.committed = true;
        Ok(())
    }

    // One tile of temporary memory even for a 16K source. Validate the very
    // bytes being copied so a late truncation never yields a usable manifest.
    #[cfg(feature = "texture_stream")]
    pub fn texture(&mut self, path: &Path) -> Result<usize, String> {
        use schwartz::texture_stream::{Catalog, HEADER_BYTES, PAGE_BYTES};
        use std::io::Read;
        let err = |e: std::io::Error| format!("Packing {}: {e}", path.display());
        let mut source = File::open(path).map_err(err)?;
        let mut prefix = vec![0; HEADER_BYTES];
        source.read_exact(&mut prefix).map_err(err)?;
        prefix.resize(Catalog::prefix_len(&prefix)?, 0);
        source
            .read_exact(&mut prefix[HEADER_BYTES..])
            .map_err(err)?;
        let catalog = Catalog::parse(&prefix)?;
        if source.metadata().map_err(err)?.len() != catalog.file_len as u64 {
            return Err("Wrong SCTILE file length".into());
        }
        let mut dst = self.file("material.sctex")?;
        dst.write_all(&prefix).map_err(err)?;
        let mut bytes = vec![0; PAGE_BYTES];
        for i in 0..catalog.pages {
            source.read_exact(&mut bytes).map_err(err)?;
            catalog.validate(i, &bytes)?;
            dst.write_all(&bytes).map_err(err)?;
        }
        Ok(catalog.file_len)
    }
}
impl Drop for Output<'_> {
    fn drop(&mut self) {
        if !self.committed {
            for path in &self.created {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_dir(self.root);
        }
    }
}
