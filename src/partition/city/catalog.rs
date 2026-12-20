//! Little-endian, independently compressed sections. Only the directory and
//! the skyline mesh are necessary to display a world.
use super::*;
use crate::level::Level;

pub const MAX_DIRECTORY: usize = 64 << 20;
pub const MAX_ENCODED: usize = 24 << 20;
const MAX_RESOURCES: usize = 262_144;
const MAX_REFERENCES: usize = 4_000_000;
pub const MAX_PAGE: usize = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub offset: u64,
    pub length: u32,
    pub decoded: u32,
    pub checksum: u32,
}
impl Range {
    pub fn valid_payload(&self, bytes: &[u8]) -> bool {
        bytes.len() == self.decoded as usize && checksum(bytes) == self.checksum
    }

    /// The last compressed range is always the directory. All offsets are
    /// absolute and stay exact across the JS number / Wasm32 boundary.
    pub fn directory(header: &[u8], file_len: u64) -> Result<Self, &'static str> {
        if header.len() != 32
            || &header[..8] != b"SCCITY\0\x01"
            || header[28..] != [0; 4]
            || file_len > (1u64 << 53) - 1
        {
            return Err("Invalid city header");
        }
        let dir = Reader(&header[8..]).page(file_len)?;
        if dir.offset + dir.length as u64 != file_len || dir.decoded as usize > MAX_DIRECTORY {
            return Err("Invalid city directory range");
        }
        Ok(dir)
    }
}

/// A mesh uses a compact local material table. Each cell likewise uses
/// local model numbers, independent of which slots are free on the GPU.
pub(super) struct Cell {
    pub bounds: Bounds,
    pub meshes: Box<[usize]>,
    pub proxies: Box<[[f32; 8]]>,
}
impl Bounded for Cell {
    fn bounds(&self) -> Bounds {
        self.bounds
    }
}
pub(super) struct Catalog {
    pub side: usize,
    pub pinned: usize,
    pub skyline: BTreeSet<usize>,
    pub layers: usize,
    pub materials: Vec<[f32; 12]>,
    pub meshes: Vec<Box<[usize]>>,
    pub cells: Vec<Cell>,
    pub pages: Vec<Range>,
    pub index: Index,
}
pub(super) fn texture_bytes(side: usize) -> usize {
    // All three RGBA8 planes, each with a complete mip pyramid down to 1x1.
    (4 * side * side - 1) * 4
}
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], &'static str> {
        let (chunk, tail) = self
            .0
            .split_at_checked(n)
            .ok_or("Truncated city directory")?;
        self.0 = tail;
        Ok(chunk)
    }
    fn word(&mut self) -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self, min: usize, max: usize) -> Result<usize, &'static str> {
        let n = self.word()? as usize;
        if !(min..=max).contains(&n) {
            return Err("City collection size or reference out of bounds");
        }
        Ok(n)
    }
    fn floats<const N: usize>(&mut self) -> Result<[f32; N], &'static str> {
        let mut a = [0.; N];
        for v in &mut a {
            *v = f32::from_bits(self.word()?);
            if !v.is_finite() || v.abs() > 1e6 {
                return Err("Invalid city value");
            }
        }
        Ok(a)
    }
    fn page(&mut self, end: u64) -> Result<Range, &'static str> {
        let r = Range {
            offset: u64::from_le_bytes(self.take(8)?.try_into().unwrap()),
            length: self.word()?,
            decoded: self.word()?,
            checksum: self.word()?,
        };
        if !(32..end).contains(&r.offset)
            || !(1..=MAX_ENCODED).contains(&(r.length as usize))
            || !(1..=MAX_PAGE).contains(&(r.decoded as usize))
            || r.length as u64 > end - r.offset
        {
            return Err("Invalid city page range");
        }
        Ok(r)
    }
    fn refs(
        &mut self,
        max: usize,
        limit: usize,
        left: &mut usize,
    ) -> Result<Box<[usize]>, &'static str> {
        let n = self.count(1, limit.min(*left))?;
        *left -= n;
        (0..n).map(|_| self.count(0, max - 1)).collect()
    }
}

impl Catalog {
    pub fn parse(directory: Range, bytes: &[u8]) -> Result<(Self, Level), &'static str> {
        if bytes.len() > MAX_DIRECTORY
            || !directory.valid_payload(bytes)
            || directory.offset > (1u64 << 53) - 1
        {
            return Err("Bad city directory checksum or size");
        }
        let mut r = Reader(bytes);
        if r.take(8)? != b"SCDIR\0\0\x01" {
            return Err("Unknown city directory version");
        }
        let side = r.count(4, 1024)?;
        if !side.is_power_of_two() {
            return Err("Texture dimension must be a power of two");
        }
        let layers = r.count(0, MAX_RESOURCES)?;
        let material_count = r.count(1, MAX_RESOURCES)?;
        let mesh_count = r.count(1, MAX_RESOURCES)?;
        let cell_count = r.count(1, super::super::MAX_CELLS)?;
        let base_len = r.count(212, 512 << 10)?;
        let base = Level::decode(r.take(base_len)?).map_err(|_| "Invalid skyline base")?;
        let pinned = base.meshes.len();
        if !(1..=16).contains(&pinned)
            || !base.scene.actors.is_empty()
            || !base.scene.ground.strokes.is_empty()
        {
            return Err("Expected 1 to 16 skyline meshes without actors");
        }
        // Solid vertices carry RGB. Textured vertices carry secondary UVs
        // and a signed tangent angle. Their styles reference the catalogue
        // until Stream::open assigns permanent material slots.
        let mut skyline = BTreeSet::new();
        for v in base.meshes.iter().flat_map(|m| &m.verts) {
            if v.p.abs().max_component() > 1. {
                return Err("Invalid skyline vertex");
            }
            if v.style == 0. {
                if v.tint.min_component() < 0. || v.tint.max_component() > 4. {
                    return Err("Invalid skyline colour");
                }
            } else {
                let id = v.style - 32.;
                if id.fract() != 0.
                    || !(0.0..material_count as f32).contains(&id)
                    || v.tint.abs().max_component() > 1e6
                {
                    return Err("Invalid skyline material");
                }
                skyline.insert(id as usize);
                if skyline.len() > 16 {
                    return Err("Too many skyline materials");
                }
            }
        }
        let count = layers + mesh_count + cell_count;
        if r.0.len() < count * 20 + material_count * 48 {
            return Err("Truncated page index");
        }
        let pages = (0..count)
            .map(|_| r.page(directory.offset))
            .collect::<Result<Vec<_>, _>>()?;
        let mut spans: Vec<_> = pages.iter().map(|p| (p.offset, p.length)).collect();
        spans.sort_unstable();
        let mut next = 32;
        for (off, size) in spans {
            if next != off {
                return Err("Overlapping or missing city pages");
            }
            next += size as u64;
        }
        if next != directory.offset
            || pages[..layers]
                .iter()
                .any(|p| p.decoded as usize != texture_bytes(side))
        {
            return Err("Invalid city texture size or final offset");
        }
        let mut materials = Vec::with_capacity(material_count);
        for _ in 0..material_count {
            let m = r.floats::<12>()?;
            if !(-1.0..layers as f32).contains(&m[3])
                || m[3].fract() != 0.
                || !(0.0..1024.).contains(&m[8])
                || m[8].fract() != 0.
            {
                return Err("Invalid surface layer or material flags");
            }
            materials.push(m);
        }
        let mut refs = MAX_REFERENCES;
        let mut meshes = Vec::with_capacity(mesh_count);
        for p in &pages[layers..layers + mesh_count] {
            if p.decoded < 212 + 3 * 48 + 12 {
                return Err("Invalid city mesh size");
            }
            meshes.push(r.refs(material_count, 1023, &mut refs)?);
        }
        let mut cells = Vec::with_capacity(cell_count);
        let mut remaining = 1_048_576;
        for p in &pages[layers + mesh_count..] {
            if !p.decoded.is_multiple_of(64) || p.decoded / 64 > 4096 {
                return Err("Invalid city placement size");
            }
            let coords = r.floats::<6>()?;
            let bounds = Bounds {
                min: V3::from(&coords),
                max: V3::from(&coords[3..]),
            };
            let ids = r.refs(mesh_count, 255, &mut refs)?;
            if !bounds.valid() || ids.windows(2).any(|a| a[0] >= a[1]) {
                return Err("Invalid city bounds or repeated model");
            }
            let n = r.count(1, 256.min(remaining))?;
            remaining -= n;
            let mut proxies = Vec::with_capacity(n);
            for _ in 0..n {
                let item = r.floats::<8>()?;
                if !item[3..6].iter().all(|x| (0.00001..=10000.).contains(x))
                    || !(0.0..=4.).contains(&item[6])
                    || !(0.0..pinned as f32).contains(&item[7])
                    || item[7].fract() != 0.
                {
                    return Err("Invalid city skyline instance");
                }
                proxies.push(item);
            }
            cells.push(Cell {
                bounds,
                meshes: ids,
                proxies: proxies.into_boxed_slice(),
            });
        }
        if !r.0.is_empty() {
            return Err("Unexpected data after city catalog");
        }
        let index = Index::new(&cells);
        Ok((
            Self {
                side,
                pinned,
                skyline,
                layers,
                materials,
                meshes,
                cells,
                pages,
                index,
            },
            base,
        ))
    }
    pub fn first_cell(&self) -> usize {
        self.layers + self.meshes.len()
    }
}
