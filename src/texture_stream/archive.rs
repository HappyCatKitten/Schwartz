//! Fixed-size pages need no per-tile offsets or codec state. The resident
//! directory stores one CRC per page and a checksum for the complete prefix.
use super::{GUTTER, HEADER_BYTES, PAGE_BYTES, TILE};
use std::ops::Range;

const MAGIC: &[u8; 8] = b"SCTILE\0\x01";
#[cfg(feature = "material_tiles")]
const MATERIALS: &[u8; 8] = b"SCTILE\0\x02";
const CHECKSUM: usize = 48;
const MAX_AXIS: u32 = TILE * 128;
const MAX_LEVELS: usize = 8;

// Slice eight bytes at once. The additional 8 KiB table is initialized
// lazily so the WebAssembly binary need not store 8 KiB of constants.
fn crc(bytes: &[u8], mut seed: u32) -> u32 {
    static TABLES: std::sync::OnceLock<[[u32; 256]; 8]> = std::sync::OnceLock::new();
    let t = TABLES.get_or_init(|| {
        let mut t = [[0; 256]; 8];
        for i in 0..256 {
            let mut v = i as u32;
            for row in &mut t {
                for _ in 0..8 {
                    v = (v >> 1) ^ ((v & 1).wrapping_neg() & 0xedb88320);
                }
                row[i] = v;
            }
        }
        t
    });
    let (words, tail) = bytes.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in words {
        let [a, b, c, d] = (seed ^ u32::from_le_bytes([a, b, c, d])).to_le_bytes();
        seed = t[7][a as usize]
            ^ t[6][b as usize]
            ^ t[5][c as usize]
            ^ t[4][d as usize]
            ^ t[3][e as usize]
            ^ t[2][f as usize]
            ^ t[1][g as usize]
            ^ t[0][h as usize];
    }
    for &byte in tail {
        seed = (seed >> 8) ^ t[0][(seed as u8 ^ byte) as usize];
    }
    seed
}

pub(super) fn checksum(bytes: &[u8]) -> u32 {
    !crc(bytes, !0)
}

fn prefix_crc(prefix: &[u8]) -> u32 {
    !crc(&prefix[CHECKSUM + 4..], crc(&prefix[..CHECKSUM], !0))
}

fn read(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Level {
    pub first: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Wrap both axes. With false, extend the closest edge pixel.
    pub repeat: bool,
    /// Average sRGB color in linear light. Alpha is always a linear scalar.
    pub srgb: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            repeat: true,
            srgb: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Catalog {
    /// Zero for legacy colour pages, otherwise the number of synchronized materials.
    #[cfg(feature = "material_tiles")]
    pub materials: u32,
    pub width: u32,
    pub height: u32,
    pub max_mip: u32,
    pub pages: u32,
    pub repeat: bool,
    pub srgb: bool,
    pub directory_bytes: usize,
    pub file_len: usize,
    pub(super) levels: [Level; MAX_LEVELS],
    pub(super) checks: Vec<u32>,
}

impl Catalog {
    /// Number of material cells across a square archive, including spare cells.
    #[cfg(feature = "material_tiles")]
    pub fn material_grid(&self) -> u32 {
        1 << self.materials.next_power_of_two().ilog2().div_ceil(2)
    }

    pub(super) fn layout(width: u32, height: u32, options: Options) -> Result<Self, String> {
        if ![width, height]
            .iter()
            .all(|n| (TILE..=MAX_AXIS).contains(n) && n.is_power_of_two())
        {
            return Err("Texture dimensions must be powers of two from 128 to 16384".into());
        }
        let max_mip = (width.max(height) / TILE).ilog2();
        let mut levels = [Level::default(); MAX_LEVELS];
        let mut pages = 0;
        for mip in (0..=max_mip).rev() {
            let w = ((width / TILE) >> mip).max(1);
            let h = ((height / TILE) >> mip).max(1);
            levels[mip as usize] = Level { first: pages, w, h };
            pages += w * h;
        }
        // The largest permitted layout is 21,845 pages and fits a signed
        // 32-bit file offset. No size is derived from unchecked file counts.
        let directory_bytes = HEADER_BYTES + pages as usize * 4;
        let file_len = directory_bytes + pages as usize * PAGE_BYTES;
        Ok(Self {
            #[cfg(feature = "material_tiles")]
            materials: 0,
            width,
            height,
            max_mip,
            pages,
            repeat: options.repeat,
            srgb: options.srgb,
            directory_bytes,
            file_len,
            levels,
            checks: vec![],
        })
    }
    fn header(b: &[u8]) -> Result<Self, String> {
        if b.len() < HEADER_BYTES {
            return Err("Missing SCTILE header".into());
        }
        let legacy = &b[..8] == MAGIC;
        #[cfg(feature = "material_tiles")]
        let valid = legacy || &b[..8] == MATERIALS;
        #[cfg(not(feature = "material_tiles"))]
        let valid = legacy;
        if !valid {
            return Err("Invalid SCTILE header".into());
        }
        let flags = read(b, 28);
        let c = Self::layout(
            read(b, 16),
            read(b, 20),
            Options {
                repeat: flags & 1 != 0,
                srgb: flags & 2 != 0,
            },
        )?;
        #[cfg(feature = "material_tiles")]
        let c = {
            let mut c = c;
            if !legacy {
                c.materials = read(b, 52);
                if !(1..=super::MAX_MATERIALS).contains(&c.materials)
                    || c.width != c.height
                    || c.width < TILE * c.material_grid()
                    || flags != 2
                {
                    return Err("Invalid SCTILE material grid".into());
                }
            }
            c
        };
        if read(b, 8) as usize != c.directory_bytes
            || read(b, 12) as usize != c.file_len
            || read(b, 24) != c.max_mip
            || flags > 3
            || read(b, 32) != c.pages
            || read(b, 36) != TILE
            || read(b, 40) != GUTTER
            || read(b, 44) as usize != PAGE_BYTES
            || (legacy && read(b, 52) != 0)
            || b[56..HEADER_BYTES].iter().any(|&v| v != 0)
        {
            return Err("Inconsistent SCTILE header fields".into());
        }
        Ok(c)
    }
    /// Validate the fixed header before requesting any more bytes.
    pub fn prefix_len(header: &[u8]) -> Result<usize, String> {
        Ok(Self::header(header)?.directory_bytes)
    }
    /// Accept either exactly the directory or the complete archive. Payloads
    /// are checked independently on demand, including for memory sources.
    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let mut c = Self::header(b)?;
        if b.len() != c.directory_bytes && b.len() != c.file_len {
            return Err("Wrong SCTILE length".into());
        }
        let d = &b[..c.directory_bytes];
        if read(d, CHECKSUM) != prefix_crc(d) {
            return Err("Damaged SCTILE directory".into());
        }
        c.checks = d[HEADER_BYTES..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| u32::from_le_bytes(*w))
            .collect();
        Ok(c)
    }
    pub(super) fn write_directory(&self, b: &mut [u8]) {
        let d = &mut b[..self.directory_bytes];
        d[..8].copy_from_slice(MAGIC);
        #[cfg(feature = "material_tiles")]
        if self.materials != 0 {
            d[..8].copy_from_slice(MATERIALS);
            d[52..56].copy_from_slice(&self.materials.to_le_bytes());
        }
        let flags = u32::from(self.repeat) | (u32::from(self.srgb) << 1);
        for (row, value) in d[8..].as_chunks_mut::<4>().0.iter_mut().zip([
            self.directory_bytes as u32,
            self.file_len as u32,
            self.width,
            self.height,
            self.max_mip,
            flags,
            self.pages,
            TILE,
            GUTTER,
            PAGE_BYTES as u32,
        ]) {
            *row = value.to_le_bytes();
        }
        for (row, crc) in d[HEADER_BYTES..]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&self.checks)
        {
            *row = crc.to_le_bytes();
        }
        let sum = prefix_crc(d);
        d[CHECKSUM..CHECKSUM + 4].copy_from_slice(&sum.to_le_bytes());
    }
    /// Width and height in tiles at mip zero (full resolution) or coarser.
    /// Invalid mips have zero extent.
    pub fn tile_count(&self, mip: u32) -> [u32; 2] {
        self.levels.get(mip as usize).map_or([0, 0], |l| [l.w, l.h])
    }
    pub fn page(&self, mip: u32, x: u32, y: u32) -> Option<u32> {
        let level = self.levels.get(mip as usize)?;
        (x < level.w && y < level.h).then(|| level.first + x + y * level.w)
    }
    /// Return [mip, x, y] for a page ID. Page zero is always the root.
    pub fn coordinates(&self, page: u32) -> Option<[u32; 3]> {
        self.levels.iter().enumerate().find_map(|(m, l)| {
            if page < l.first || page >= l.first + l.w * l.h {
                return None;
            }
            let i = page - l.first;
            Some([m as u32, i % l.w, i / l.w])
        })
    }
    pub fn range(&self, page: u32) -> Option<Range<usize>> {
        if page >= self.pages {
            return None;
        }
        let start = self
            .directory_bytes
            .checked_add((page as usize).checked_mul(PAGE_BYTES)?)?;
        Some(start..start.checked_add(PAGE_BYTES)?)
    }
    pub fn validate(&self, page: u32, payload: &[u8]) -> Result<(), String> {
        let Some(&sum) = self.checks.get(page as usize) else {
            return Err("Unknown SCTILE page".into());
        };
        if payload.len() != PAGE_BYTES || checksum(payload) != sum {
            return Err(format!("Invalid SCTILE page {page}"));
        }
        Ok(())
    }
}

enum Source {
    Bytes(Vec<u8>),
    Static(&'static [u8]),
    External,
    #[cfg(not(target_arch = "wasm32"))]
    File(std::fs::File),
}

/// A checked texture directory and a validated root tile. Only memory-backed
/// sources keep a complete archive. File sources hold an open seekable file.
pub struct Asset {
    catalog: Catalog,
    source: Source,
    pub(super) root: Box<[u8]>,
}
impl Asset {
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn is_external(&self) -> bool {
        matches!(self.source, Source::External)
    }
    pub fn embedded(data: &'static [u8]) -> Result<Self, String> {
        let (catalog, root) = Self::complete(data)?;
        Ok(Self {
            catalog,
            root,
            source: Source::Static(data),
        })
    }
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let (catalog, root) = Self::complete(&data)?;
        Ok(Self {
            catalog,
            root,
            source: Source::Bytes(data),
        })
    }
    fn complete(data: &[u8]) -> Result<(Catalog, Box<[u8]>), String> {
        let c = Catalog::parse(data)?;
        if data.len() != c.file_len {
            return Err("Expected complete SCTILE archive".into());
        }
        let root = &data[c.directory_bytes..c.directory_bytes + PAGE_BYTES];
        c.validate(0, root)?;
        Ok((c, root.into()))
    }
    pub fn external(directory: &[u8], root: &[u8]) -> Result<Self, String> {
        let catalog = Catalog::parse(directory)?;
        if directory.len() != catalog.directory_bytes {
            return Err("Expected only the SCTILE directory".into());
        }
        catalog.validate(0, root)?;
        Ok(Self {
            catalog,
            root: root.into(),
            source: Source::External,
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        use std::{fs::File, io::Read};
        let io = |e: std::io::Error| e.to_string();
        let mut file = File::open(path).map_err(io)?;
        let mut prefix = vec![0; HEADER_BYTES];
        file.read_exact(&mut prefix).map_err(io)?;
        let len = Catalog::prefix_len(&prefix)?;
        if file.metadata().map_err(io)?.len() != u64::from(read(&prefix, 12)) {
            return Err("Wrong SCTILE file length".into());
        }
        prefix.resize(len, 0);
        file.read_exact(&mut prefix[HEADER_BYTES..]).map_err(io)?;
        let catalog = Catalog::parse(&prefix)?;
        let mut root = vec![0; PAGE_BYTES].into_boxed_slice();
        file.read_exact(&mut root).map_err(io)?;
        catalog.validate(0, &root)?;
        Ok(Self {
            catalog,
            root,
            source: Source::File(file),
        })
    }
    // Failure carries the actual byte count, including short reads after
    // a file was truncated. A damaged page must never reach the atlas.
    pub(super) fn read(&mut self, page: u32) -> Result<Box<[u8]>, usize> {
        let range = self.catalog.range(page).ok_or(0usize)?;
        let data = match &mut self.source {
            Source::Bytes(b) => &b[range],
            Source::Static(b) => &b[range],
            Source::External => return Err(0),
            #[cfg(not(target_arch = "wasm32"))]
            Source::File(file) => {
                use std::io::{Read, Seek, SeekFrom};
                let mut bytes = vec![0; PAGE_BYTES].into_boxed_slice();
                file.seek(SeekFrom::Start(range.start as u64))
                    .map_err(|_| 0usize)?;
                let mut n = 0;
                while n < PAGE_BYTES {
                    match file.read(&mut bytes[n..]) {
                        Ok(0) => return Err(n),
                        Ok(k) => n += k,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => return Err(n),
                    }
                }
                self.catalog.validate(page, &bytes).map_err(|_| n)?;
                return Ok(bytes);
            }
        };
        self.catalog.validate(page, data).map_err(|_| data.len())?;
        Ok(data.into())
    }
}
