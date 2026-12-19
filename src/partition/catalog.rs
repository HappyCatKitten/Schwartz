//! Checked directory and seekable backing stores. No payload reads at mount.
use super::{bounds::*, codec::*, *};
use crate::{
    math::V3,
    scene::{Actor, GHOST, NO_SHADOW},
};

/// Public range descriptor. The cell ID is its index in Catalog::cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellInfo {
    pub x: i32,
    pub z: i32,
    pub min: V3,
    pub max: V3,
    pub actors: u32,
    pub proxies: u32,
    pub offset: u32,
    pub length: u32,
    first: u32,
    checksum: u32,
}
impl CellInfo {
    pub fn range(self) -> std::ops::Range<usize> {
        self.offset as usize..self.offset as usize + self.length as usize
    }
    pub fn decoded_bytes(self) -> u32 {
        self.actors * std::mem::size_of::<Actor>() as u32
    }
}

pub struct Catalog {
    pub cell_size: f32,
    pub file_len: usize,
    pub directory_bytes: usize,
    pub actors: u32,
    pub proxies: u32,
    cells: Vec<CellInfo>,
    slots: Vec<u32>,
    meshes: Vec<MeshInfo>,
    proxy_bytes: Box<[u8]>,
    primitives: u32,
    id: u32,
    index: Index,
}
impl Catalog {
    /// Return the total resident prefix length from just the fixed header.
    /// All allocation bounds are checked before a caller fetches that prefix.
    pub fn prefix_len(header: &[u8]) -> Result<usize, String> {
        if header.len() < HEADER_BYTES || &header[..8] != MAGIC {
            return Err("Missing or unsupported SCPART header".into());
        }
        let count = u32_at(header, 16) as usize;
        let proxies = u32_at(header, 24) as usize;
        let actors = u32_at(header, 28) as usize;
        let meshes = u32_at(header, 32) as usize;
        if !(1..=MAX_CELLS).contains(&count)
            || !(count..=MAX_PROXIES).contains(&proxies)
            || !(count..=count * MAX_DETAILS).contains(&actors)
            || proxies > count * MAX_CELL_PROXIES
            || !(1.0..=8192.).contains(&scalar(header, 20))
            || meshes > 256
            || u32_at(header, 36) as usize != ACTOR_BYTES
            || u32_at(header, 40) as usize != CELL_BYTES
            || u32_at(header, 44) as usize != MESH_BYTES
            || u32_at(header, 52) & !VALID_PRIMITIVES != 0
            || header[56..HEADER_BYTES].iter().any(|b| *b != 0)
        {
            return Err("Invalid partition header fields".into());
        }
        let prefix =
            HEADER_BYTES + meshes * MESH_BYTES + count * CELL_BYTES + proxies * ACTOR_BYTES;
        let total = prefix as u64 + actors as u64 * ACTOR_BYTES as u64;
        if u32_at(header, 8) as usize != prefix
            || total > MAX_FILE
            || u32_at(header, 12) as u64 != total
        {
            return Err("Invalid partition directory or file length".into());
        }
        Ok(prefix)
    }
    /// Validate either the complete file or its independently available
    /// directory. Payloads are validated only as each cell comes into use.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let directory_bytes = Self::prefix_len(bytes)?;
        let file_len = u32_at(bytes, 12) as usize;
        if bytes.len() != directory_bytes && bytes.len() != file_len {
            return Err("Expected complete partition directory or file".into());
        }
        let id = u32_at(bytes, CHECKSUM);
        if excluding(&bytes[..directory_bytes], CHECKSUM) != id {
            return Err("Partition directory checksum mismatch".into());
        }
        let count = u32_at(bytes, 16) as usize;
        let proxies = u32_at(bytes, 24);
        let primitives = u32_at(bytes, 52);
        let mesh_count = u32_at(bytes, 32) as usize;
        let mut meshes = Vec::with_capacity(mesh_count);
        let mut slots = Vec::with_capacity(mesh_count);
        let cell_base = HEADER_BYTES + mesh_count * MESH_BYTES;
        for chunk in bytes[HEADER_BYTES..cell_base].as_chunks::<MESH_BYTES>().0 {
            let item = MeshInfo {
                slot: u32_at(chunk, 0),
                center: vec3(chunk, 4),
                half: vec3(chunk, 16),
                tag: u32_at(chunk, 28),
            };
            if !item.valid() || slots.last().is_some_and(|s| *s >= item.slot) {
                return Err("Invalid partition mesh manifest".into());
            }
            slots.push(item.slot);
            meshes.push(item);
        }
        let proxy_base = cell_base + count * CELL_BYTES;
        let raw = &bytes[proxy_base..directory_bytes];
        let mut cells = Vec::with_capacity(count);
        let mut next = directory_bytes;
        let mut proxy_start = 0u32;
        let mut last = None;
        for data in bytes[cell_base..proxy_base].as_chunks::<CELL_BYTES>().0 {
            let c = CellInfo {
                x: u32_at(data, 0) as i32,
                z: u32_at(data, 4) as i32,
                min: vec3(data, 8),
                max: vec3(data, 20),
                offset: u32_at(data, 32),
                length: u32_at(data, 36),
                actors: u32_at(data, 40),
                first: u32_at(data, 44),
                proxies: u32_at(data, 48),
                checksum: u32_at(data, 52),
            };
            let bounds = Bounds::of(&c);
            if !(1..=MAX_DETAILS as u32).contains(&c.actors)
                || !(1..=MAX_CELL_PROXIES as u32).contains(&c.proxies)
                || c.offset as usize != next
                || c.length != c.actors * ACTOR_BYTES as u32
                || c.first != proxy_start
                || c.proxies > proxies - proxy_start
                || !bounds.valid()
                || last.is_some_and(|v| v >= (c.z, c.x))
                || data[56..].iter().any(|&v| v != 0)
            {
                return Err("Invalid partition cell bounds, grid address or range".into());
            }
            next += c.length as usize;
            if next > file_len {
                return Err("Cell range exceeds partition file".into());
            }
            last = Some((c.z, c.x));
            proxy_start += c.proxies;
            let source = &raw[c.first as usize * ACTOR_BYTES..proxy_start as usize * ACTOR_BYTES];
            for record in source.as_chunks::<ACTOR_BYTES>().0 {
                let a = decode_actor(record)?;
                if a.id > c.actors
                    || !declared(primitives, a.kind)
                    || a.body != GHOST
                    || a.flags & NO_SHADOW == 0
                    || !bounds.contains(Bounds::actor(&a, &meshes)?)
                {
                    return Err("Invalid partition proxy target, body or bounds".into());
                }
            }
            cells.push(c);
        }
        if next != file_len || proxy_start != proxies {
            return Err("Partition directory has unclaimed records".into());
        }
        let index = Index::new(&cells);
        Ok(Self {
            cell_size: scalar(bytes, 20),
            file_len,
            directory_bytes,
            actors: u32_at(bytes, 28),
            proxies,
            cells,
            slots,
            meshes,
            proxy_bytes: raw.into(),
            primitives,
            id,
            index,
        })
    }
    pub fn cells(&self) -> &[CellInfo] {
        &self.cells
    }
    pub fn custom_slots(&self) -> &[u32] {
        &self.slots
    }
    /// All built-in kinds used in either detail cells or their proxies.
    pub fn primitive_mask(&self) -> u32 {
        self.primitives
    }
    pub fn mesh_tag(&self, slot: u32) -> Option<u32> {
        self.slots
            .binary_search(&slot)
            .ok()
            .map(|n| self.meshes[n].tag)
    }
    /// Stable content fingerprint used to prevent applying saves to another pack.
    pub fn fingerprint(&self) -> u32 {
        self.id
    }
    pub fn find(&self, x: i32, z: i32) -> Option<u32> {
        self.cells
            .binary_search_by_key(&(z, x), |c| (c.z, c.x))
            .ok()
            .map(|n| n as u32)
    }
    pub fn cell(&self, id: u32) -> Option<&CellInfo> {
        self.cells.get(id as usize)
    }
    /// Visit only intersecting horizontal bounds, in spatial index order.
    /// The second callback argument is squared distance in square metres.
    pub fn visit(&self, eye: V3, radius: f32, on_hit: impl FnMut(u32, f32)) {
        if eye.finite() && radius.is_finite() && radius >= 0. {
            self.index.visit(&self.cells, eye, radius, on_hit);
        }
    }
    #[cfg(feature = "levels")]
    pub fn validate_level(&self, level: &crate::level::Level) -> Result<(), String> {
        for mesh in &self.meshes {
            if MeshInfo::of(mesh.slot, level)? != *mesh {
                return Err(format!(
                    "Level geometry differs at partition mesh slot {}",
                    mesh.slot
                ));
            }
        }
        Ok(())
    }
    /// Decode exactly the indicated range, atomically rejecting damaged input.
    pub fn decode(&self, id: u32, payload: &[u8]) -> Result<Vec<Actor>, String> {
        let c = self.cell(id).ok_or("Unknown partition cell")?;
        if payload.len() != c.length as usize || checksum(payload) != c.checksum {
            return Err("Partition cell length or checksum mismatch".into());
        }
        let bounds = Bounds::of(c);
        let mut actors = Vec::with_capacity(c.actors as usize);
        for data in payload.as_chunks::<ACTOR_BYTES>().0 {
            let a = decode_actor(data)?;
            if a.id != actors.len() as u32 + 1
                || !declared(self.primitives, a.kind)
                || !bounds.contains(Bounds::actor(&a, &self.meshes)?)
            {
                return Err("Invalid partition actor ID or bounds".into());
            }
            actors.push(a);
        }
        Ok(actors)
    }
    /// Packed coarse actors are always available, even without the payload file.
    pub fn proxies(&self, id: u32) -> impl Iterator<Item = Actor> + '_ {
        let bytes = self
            .cell(id)
            .map(|c| {
                &self.proxy_bytes
                    [c.first as usize * ACTOR_BYTES..(c.first + c.proxies) as usize * ACTOR_BYTES]
            })
            .unwrap_or_default();
        bytes
            .as_chunks::<ACTOR_BYTES>()
            .0
            .iter()
            .map(|data| decode_actor(data).expect("Already validated partition proxy"))
    }
}

enum Source {
    Embedded(&'static [u8]),
    Memory(Vec<u8>),
    External,
    #[cfg(not(target_arch = "wasm32"))]
    File(std::fs::File),
}

/// A world pack paired with a byte-range source.
pub struct Asset {
    catalog: Catalog,
    source: Source,
}
impl Asset {
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn is_external(&self) -> bool {
        matches!(self.source, Source::External)
    }
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let catalog = Catalog::parse(&data)?;
        if data.len() != catalog.file_len {
            return Err("Expected a complete partition file".into());
        }
        Ok(Self {
            catalog,
            source: Source::Memory(data),
        })
    }
    pub fn embedded(data: &'static [u8]) -> Result<Self, String> {
        let catalog = Catalog::parse(data)?;
        if data.len() != catalog.file_len {
            return Err("Expected a complete embedded partition".into());
        }
        Ok(Self {
            catalog,
            source: Source::Embedded(data),
        })
    }
    pub fn external(directory: &[u8]) -> Result<Self, String> {
        let catalog = Catalog::parse(directory)?;
        if directory.len() != catalog.directory_bytes {
            return Err("Expected just the SCPART directory".into());
        }
        Ok(Self {
            catalog,
            source: Source::External,
        })
    }
    /// Open a local pack without mapping or copying its cell payloads.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        use std::{fs::File, io::Read};
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let mut prefix = vec![0; HEADER_BYTES];
        file.read_exact(&mut prefix).map_err(|e| e.to_string())?;
        let bytes = Catalog::prefix_len(&prefix)?;
        if file.metadata().map_err(|e| e.to_string())?.len() != u32_at(&prefix, 12) as u64 {
            return Err("File length disagrees with partition header".into());
        }
        prefix.resize(bytes, 0);
        file.read_exact(&mut prefix[HEADER_BYTES..])
            .map_err(|e| e.to_string())?;
        Ok(Self {
            catalog: Catalog::parse(&prefix)?,
            source: Source::File(file),
        })
    }
    pub fn read(&mut self, id: u32) -> Result<Vec<Actor>, String> {
        let info = *self.catalog.cell(id).ok_or("Unknown partition cell")?;
        match &mut self.source {
            Source::Embedded(bytes) => self.catalog.decode(id, &bytes[info.range()]),
            Source::Memory(bytes) => self.catalog.decode(id, &bytes[info.range()]),
            Source::External => Err("External partition requires a host range reader".into()),
            #[cfg(not(target_arch = "wasm32"))]
            Source::File(file) => {
                use std::io::{Read, Seek, SeekFrom};
                let mut payload = vec![0; info.length as usize];
                file.seek(SeekFrom::Start(info.offset as u64))
                    .map_err(|e| e.to_string())?;
                file.read_exact(&mut payload).map_err(|e| e.to_string())?;
                self.catalog.decode(id, &payload)
            }
        }
    }
}
use crate::scene::kind;
const VALID_PRIMITIVES: u32 =
    ((1 << (kind::BARREL + 1)) - 1) & !((1 << kind::POINT) | (1 << kind::SPAWN));
fn declared(mask: u32, kind: u32) -> bool {
    kind >= kind::CUSTOM || mask & (1 << kind) != 0
}
