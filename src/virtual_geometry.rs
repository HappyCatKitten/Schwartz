//! A bounded working set of independently decodable, hierarchical mesh pages.
//! The resident root also serves non-primary passes. A replacement is committed
//! only once all visible children are ready. Each GPU slot has exactly one owner.
use crate::{
    cluster::{Catalog, Cut, View},
    gpu::{self, Draw, Instance},
    math::{Frustum, M4, V3},
    mesh::{Mesh, Vertex},
    scene::kind::CUSTOM,
    visibility::List,
};
use std::collections::{BTreeMap, BTreeSet};

mod draw;
#[cfg(feature = "geometry_views")]
mod views;
#[cfg(feature = "geometry_views")]
pub use views::ViewStats;
#[cfg(all(
    feature = "gpu_geometry",
    any(all(test, not(feature = "desktop")), target_arch = "wasm32")
))]
mod jobs;

const BASE: u32 = 2048; // Above custom meshes, skinned characters and terrain patches.
const MAX_SLOTS: u32 = 4096;
const MAX_IN_FLIGHT: usize = 32;
const MAX_MODEL_SLOTS: u32 = 256;
// Actor IDs fit in the low 16 bits. Painted rows all carry the same shader
// owner, so keep their temporal keys in a separate namespace.
#[cfg(feature = "instancing")]
const PAINTED: u32 = 1 << 31;

// A slot number addresses an actor's custom mesh, not a graphics API handle.
type Key = (u32, u32);
enum Source {
    Bytes(Vec<u8>),
    Embedded(&'static [u8]),
    External,
    #[cfg(not(target_arch = "wasm32"))]
    File(std::fs::File),
}

/// A checked directory and coarse mesh. Loading from disk initially reads just
/// the directory and first page. An external host can use range requests.
pub struct Asset {
    catalog: Catalog,
    root: Mesh,
    source: Source,
}
impl Asset {
    pub fn embedded(data: &'static [u8]) -> Result<Self, String> {
        let catalog = Catalog::parse(data).map_err(|e| e.to_string())?;
        if data.len() != catalog.file_len {
            return Err("Expected complete SCMESH bytes".into());
        }
        let root = catalog.mesh(0, data).map_err(|e| e.to_string())?;
        Ok(Self {
            catalog,
            root,
            source: Source::Embedded(data),
        })
    }
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let catalog = Catalog::parse(&data).map_err(|e| e.to_string())?;
        if data.len() != catalog.file_len {
            return Err("Expected complete SCMESH bytes".into());
        }
        let root = catalog.mesh(0, &data).map_err(|e| e.to_string())?;
        Ok(Self {
            catalog,
            root,
            source: Source::Bytes(data),
        })
    }
    pub fn external(directory: &[u8], root: &[u8]) -> Result<Self, String> {
        let catalog = Catalog::parse(directory).map_err(|e| e.to_string())?;
        let root = catalog.decode(0, root).map_err(|e| e.to_string())?;
        Ok(Self {
            catalog,
            root,
            source: Source::External,
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        use crate::cluster::HEADER_BYTES;
        use std::{
            fs::File,
            io::{Read, Seek, SeekFrom},
        };
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        let mut prefix = vec![0; HEADER_BYTES];
        f.read_exact(&mut prefix).map_err(|e| e.to_string())?;
        let size = Catalog::prefix_len(&prefix).map_err(|e| e.to_string())?;
        prefix.resize(size, 0);
        f.read_exact(&mut prefix[HEADER_BYTES..])
            .map_err(|e| e.to_string())?;
        let catalog = Catalog::parse(&prefix).map_err(|e| e.to_string())?;
        if f.metadata().map_err(|e| e.to_string())?.len() != catalog.file_len as u64 {
            return Err("File length disagrees with SCMESH directory".into());
        }
        let page = catalog.nodes[0];
        let mut data = vec![0; page.length as usize];
        f.seek(SeekFrom::Start(page.offset.into()))
            .map_err(|e| e.to_string())?;
        f.read_exact(&mut data).map_err(|e| e.to_string())?;
        let root = catalog.decode(0, &data).map_err(|e| e.to_string())?;
        Ok(Self {
            catalog,
            root,
            source: Source::File(f),
        })
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn root_mesh(&self) -> &Mesh {
        &self.root
    }
}

/// The root of every attached asset is always resident, even when off screen.
/// The triangle target is soft because cutting a visible root would make holes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    pub pages: u32,
    pub bytes: u32,
    pub triangles: u32,
    pub error_px: f32,
    pub uploads: u32,
    pub transfer_bytes: u32,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            pages: 384,
            bytes: 32 << 20,
            triangles: 280_000,
            error_px: 1.75,
            uploads: 16,
            transfer_bytes: 1 << 20,
        }
    }
}
impl Budget {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_SLOTS).contains(&self.pages)
            || !(1024..=1024 * 1024 * 1024).contains(&self.bytes)
            || !(1..=16_777_216).contains(&self.triangles)
            || !(0.0..=1024.).contains(&self.error_px)
            || !(1..=128).contains(&self.uploads)
            || !(1024..=64 * 1024 * 1024).contains(&self.transfer_bytes)
        {
            return Err("Invalid virtual geometry budget".into());
        }
        Ok(())
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub models: u32,
    pub instances: u32,
    pub source_triangles: u64,
    pub drawn_triangles: u32,
    pub draw_calls: u32,
    pub drawn_pages: u32,
    pub tested: u32,
    pub culled: u32,
    pub fallbacks: u32,
    pub limited: u32,
    pub resident: u32,
    pub gpu_bytes: u32,
    pub requested: u32,
    pub pending: u32,
    pub uploads: u32,
    pub evictions: u32,
    pub bytes_read: u32,
    pub total_read: u64,
    pub total_evictions: u64,
    pub faults: u32,
    pub worst_error_px: f32,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Request {
    pub slot: u32,
    pub generation: u32,
    pub page: u32,
    pub offset: u32,
    pub length: u32,
}

struct Model {
    catalog: Catalog,
    // Conservative cost above the pinned root. Computed once, even for
    // streamed archives whose page payloads have not arrived yet.
    detail_bytes: u64,
    detail_triangles: u64,
    source: Source,
    generation: u32,
    handles: Vec<u32>,
    #[cfg(feature = "instancing")]
    detail_only: bool,
    // One temporal cut per actively viewed instance. Limited to a small
    // number of histories on instanced scenery, unlike per-node geometry.
    histories: BTreeMap<u32, (u64, Cut)>,
    failures: BTreeMap<u32, u64>,
}
impl Model {
    fn request(&self, slot: u32, page: u32) -> Request {
        let n = self.catalog.nodes[page as usize];
        Request {
            slot,
            generation: self.generation,
            page,
            offset: n.offset,
            length: n.length,
        }
    }
    fn read(&mut self, req: Request) -> Result<Mesh, String> {
        match &mut self.source {
            Source::External => Err("External page needs a host response".into()),
            Source::Embedded(data) => self.catalog.mesh(req.page, data).map_err(|e| e.to_string()),
            Source::Bytes(data) => self.catalog.mesh(req.page, data).map_err(|e| e.to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            Source::File(file) => {
                use std::io::{Read, Seek, SeekFrom};
                let mut bytes = vec![0; req.length as usize];
                file.seek(SeekFrom::Start(req.offset.into()))
                    .map_err(|e| e.to_string())?;
                file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
                self.catalog
                    .decode(req.page, &bytes)
                    .map_err(|e| e.to_string())
            }
        }
    }
}

struct Resident {
    key: Key,
    last: u64,
    bytes: u32,
}
#[derive(Clone, Copy)]
struct Placement {
    slot: u32,
    object: u32,
    data: Instance,
    clip: M4,
    eye: V3,
    focal: f32,
    weight: f32,
}
#[derive(Clone, Copy)]
struct PageDraw {
    logical: u32,
    geometry: u32,
    triangles: u32,
    instance: u32,
    depth: u32,
}
impl PageDraw {
    fn new(index: usize, slot: u32, page: u32, geometry: u32, n: &crate::cluster::Node) -> Self {
        // An archive is limited to 262,143 nodes and there are 256 slots.
        Self {
            logical: (slot << 18) | page,
            geometry,
            triangles: n.triangles,
            instance: index as u32,
            depth: n.depth,
        }
    }
}
#[derive(Default)]
pub struct Cache {
    #[cfg(feature = "stream_budget")]
    pub(crate) stream: Option<crate::stream_budget::Grant>,
    budget: Budget,
    stats: Stats,
    serial: u32,
    stamp: u64,
    #[cfg(feature = "geometry_views")]
    views: views::ViewSet,
    #[cfg(any(feature = "geometry_views", feature = "instancing"))]
    secondary_dirty: Option<u64>,
    models: BTreeMap<u32, Model>,
    slots: Vec<Option<Resident>>,
    root_bytes: u32,
    extra_bytes: u32,
    occupied: u32,
    total_read: u64,
    total_evictions: u64,
    faults: u32,
    pending: BTreeMap<Key, Request>,
    outgoing: Vec<Request>,
    wanted: BTreeSet<Key>,
    work: Vec<Placement>,
    draws: Vec<PageDraw>,
    #[cfg(all(feature = "gpu_geometry", target_arch = "wasm32"))]
    jobs: jobs::Plan,
    todo: Vec<(f32, Key)>,
    active: bool,
    pub debug_clusters: bool,
    pub height: u32,
}
fn size_of_page(n: &crate::cluster::Node) -> u32 {
    n.vertices * size_of::<Vertex>() as u32 + n.triangles * 3 * size_of::<u32>() as u32
}
impl Cache {
    pub fn stats(&self) -> Stats {
        Stats {
            models: self.models.len() as u32,
            resident: self.occupied + self.models.len() as u32,
            gpu_bytes: self.root_bytes + self.extra_bytes,
            pending: self.pending.len() as u32,
            total_read: self.total_read,
            total_evictions: self.total_evictions,
            faults: self.faults,
            ..self.stats
        }
    }
    fn resident_limit(&self) -> u32 {
        #[cfg(feature = "stream_budget")]
        if let Some(g) = self.stream {
            return self.budget.bytes.min(g.resident.max(self.root_bytes));
        }
        self.budget.bytes
    }

    #[cfg(feature = "stream_budget")]
    pub(crate) fn grant(&mut self, next: Option<crate::stream_budget::Grant>) {
        self.stream = next;
        self.trim(0, 0, false);
    }

    #[cfg(feature = "stream_budget")]
    pub(crate) fn stream_demand(
        &self,
        d: &mut crate::stream_budget::Demand,
        replacement: Option<(u32, &Asset)>,
    ) {
        use crate::stream_budget::GEOMETRY;
        let mut root = 0u32;
        let mut directory = 0u32;
        let mut available = 0u64;
        for (&slot, m) in &self.models {
            if replacement.is_some_and(|(key, _)| key == slot) {
                continue;
            }
            let n = &m.catalog.nodes[0];
            root = root.saturating_add(size_of_page(n));
            directory = directory.saturating_add(n.offset);
            available = available.saturating_add(m.detail_bytes);
        }
        if let Some((_, asset)) = replacement {
            let n = &asset.catalog.nodes[0];
            root = root.saturating_add(size_of_page(n));
            directory = directory.saturating_add(n.offset);
            available = available.saturating_add(
                asset.catalog.nodes[1..]
                    .iter()
                    .map(crate::cluster::Node::gpu_bytes)
                    .sum::<u64>(),
            );
        }
        d.cpu[GEOMETRY] = directory;
        d.gpu[GEOMETRY] = root;
        d.detail_gpu[GEOMETRY] =
            available.min(u64::from(self.budget.bytes.saturating_sub(root))) as u32;
        d.outstanding[GEOMETRY] = self
            .pending
            .values()
            .fold(0u32, |n, r| n.saturating_add(r.length));
        if self.active && d.detail_gpu[GEOMETRY] > 0 {
            d.work[GEOMETRY] = self.budget.uploads;
            d.transfer[GEOMETRY] = self.budget.transfer_bytes;
        }
    }
    pub fn budget(&self) -> Budget {
        self.budget
    }
    pub fn set_budget(&mut self, b: Budget) -> Result<(), String> {
        b.validate()?;
        if b.pages < self.models.len() as u32 || b.bytes < self.root_bytes {
            return Err("Budget cannot hold attached roots".into());
        }
        self.budget = b;
        self.trim(0, 0, false);
        Ok(())
    }
    pub fn has(&self, slot: u32) -> bool {
        self.models.contains_key(&slot)
    }
    #[cfg(feature = "instancing")]
    pub(crate) fn detail_only(&self, slot: u32) -> bool {
        self.models
            .get(&slot)
            .is_some_and(|model| model.detail_only)
    }
    #[cfg(any(feature = "geometry_views", feature = "instancing"))]
    fn affects_views(&self, _slot: u32) -> bool {
        #[cfg(feature = "geometry_views")]
        if self.views_enabled() {
            return true;
        }
        #[cfg(feature = "instancing")]
        return self.detail_only(_slot);
        #[cfg(not(feature = "instancing"))]
        false
    }
    #[cfg(any(feature = "geometry_views", feature = "instancing"))]
    // Coalesce a wave of refinement into a single refresh. During
    // continuous motion, refresh at least once per eight dirty frames.
    pub(crate) fn secondary_changed(&mut self) -> bool {
        if self.secondary_dirty.is_some_and(|stamp| {
            self.stamp - stamp >= 8 || self.pending.is_empty() && self.todo.is_empty()
        }) {
            self.secondary_dirty = None;
            return true;
        }
        false
    }
    #[cfg(feature = "instancing")]
    pub(crate) fn clear_field_history(&mut self) {
        #[cfg(feature = "geometry_views")]
        self.views.reset();
        for model in self.models.values_mut() {
            model.histories.retain(|key, _| key & PAINTED == 0);
        }
    }
    #[cfg(feature = "instancing")]
    pub(crate) fn install_detail(
        &mut self,
        slot: u32,
        asset: Asset,
        handle: u32,
    ) -> Result<(u32, Mesh), String> {
        let mounted = self.install(slot, asset)?;
        let model = self.models.get_mut(&slot).unwrap();
        model.detail_only = true;
        model.handles[0] = handle;
        Ok(mounted)
    }
    pub fn enabled(&self) -> bool {
        self.active
    }
    pub fn set_enabled(&mut self, active: bool) {
        if !active {
            self.flush();
        }
        self.active = active;
    }
    pub fn catalog(&self, slot: u32) -> Option<&Catalog> {
        self.models.get(&slot).map(|m| &m.catalog)
    }
    /// Drop all optional detail. Root meshes stay available for budgeted views.
    pub fn flush(&mut self) {
        #[cfg(feature = "geometry_views")]
        self.views.reset();
        for i in 0..self.slots.len() {
            self.evict(i);
        }
        for model in self.models.values_mut() {
            model.histories.clear();
            model.failures.clear();
        }
        self.outgoing.clear();
        self.pending.clear();
        self.wanted.clear();
        self.work.clear();
        self.draws.clear();
        self.todo.clear();
        self.stats = Stats::default();
    }
    pub(crate) fn clear(&mut self) {
        self.flush();
        self.models.clear();
        self.root_bytes = 0;
        self.total_evictions = 0;
        self.faults = 0;
        self.total_read = 0;
    }
    pub(crate) fn remove(&mut self, slot: u32) {
        if !self.has(slot) {
            return;
        }
        #[cfg(feature = "geometry_views")]
        self.views.reset();
        for i in 0..self.slots.len() {
            if self.slots[i].as_ref().is_some_and(|s| s.key.0 == slot) {
                self.evict(i);
            }
        }
        if let Some(model) = self.models.remove(&slot) {
            self.root_bytes -= size_of_page(&model.catalog.nodes[0]);
        }
        self.pending.retain(|&(s, _), _| s != slot);
        self.wanted.retain(|&(s, _)| s != slot);
        self.outgoing.retain(|r| r.slot != slot);
    }
    pub(crate) fn install(&mut self, slot: u32, asset: Asset) -> Result<(u32, Mesh), String> {
        if slot >= MAX_MODEL_SLOTS {
            return Err("Virtual mesh slot must be in 0..256".into());
        }
        let Asset {
            catalog,
            root,
            source,
        } = asset;
        let old = self
            .models
            .get(&slot)
            .map_or(0, |m| size_of_page(&m.catalog.nodes[0]));
        let root_size = size_of_page(&catalog.nodes[0]);
        if self.root_bytes - old + root_size > self.budget.bytes
            || self.models.len() as u32 + u32::from(old == 0) > self.budget.pages
        {
            return Err("Geometry cache cannot hold this coarse mesh".into());
        }
        self.remove(slot);
        if self.models.is_empty() {
            self.active = true;
        }
        self.trim(1, root_size, false);
        self.serial = self.serial.wrapping_add(1).max(1);
        let mut handles = vec![0; catalog.nodes.len()];
        handles[0] = 1 + (CUSTOM + slot) * 3;
        self.total_read += catalog.nodes[0].range().end as u64;
        self.root_bytes += root_size;
        self.models.insert(
            slot,
            Model {
                detail_bytes: catalog.nodes[1..]
                    .iter()
                    .map(crate::cluster::Node::gpu_bytes)
                    .sum(),
                detail_triangles: catalog.nodes[1..]
                    .iter()
                    .map(|n| u64::from(n.triangles))
                    .sum(),
                catalog,
                generation: self.serial,
                source,
                handles,
                #[cfg(feature = "instancing")]
                detail_only: false,
                histories: BTreeMap::new(),
                failures: BTreeMap::new(),
            },
        );
        Ok((self.serial, root))
    }
    fn evict(&mut self, i: usize) {
        if let Some(item) = self.slots[i].take() {
            self.extra_bytes -= item.bytes;
            self.occupied -= 1;
            let (slot, page) = item.key;
            #[cfg(any(feature = "geometry_views", feature = "instancing"))]
            if self.affects_views(slot) {
                self.secondary_dirty.get_or_insert(self.stamp);
            }
            self.models.get_mut(&slot).unwrap().handles[page as usize] = 0;
            gpu::release(BASE + i as u32);
            self.total_evictions += 1;
            self.stats.evictions += 1;
        }
    }
    /// Pinned pages refer to the draw list currently being assembled. A
    /// decoder may never overwrite them, even on a camera teleport.
    fn trim(&mut self, pages: u32, bytes: u32, protect: bool) -> bool {
        while self.occupied + self.models.len() as u32 + pages > self.budget.pages
            || self.root_bytes + self.extra_bytes + bytes > self.resident_limit()
        {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, x)| {
                    x.as_ref()
                        .and_then(|r| (!protect || r.last != self.stamp).then_some((r.last, i)))
                })
                .min();
            let Some((_, i)) = victim else {
                return false;
            };
            self.evict(i);
        }
        true
    }
    fn make_room(&mut self, key: Key) -> bool {
        let n = &self.models[&key.0].catalog.nodes[key.1 as usize];
        let bytes = size_of_page(n);
        if bytes + self.root_bytes > self.resident_limit() {
            self.stats.limited += 1;
            return false;
        }
        self.trim(1, bytes, true)
    }
    fn upload(&mut self, key: Key, mesh: &Mesh) {
        #[cfg(any(feature = "geometry_views", feature = "instancing"))]
        if self.affects_views(key.0) {
            self.secondary_dirty.get_or_insert(self.stamp);
        }
        let page = self.models[&key.0].catalog.nodes[key.1 as usize];
        let i = self
            .slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.slots.len());
        let id = BASE + i as u32;
        gpu::mesh(id, mesh);
        let record = Resident {
            key,
            bytes: size_of_page(&page),
            last: self.stamp,
        };
        self.extra_bytes += record.bytes;
        self.occupied += 1;
        self.models.get_mut(&key.0).unwrap().handles[key.1 as usize] = id;
        if i == self.slots.len() {
            self.slots.push(Some(record));
        } else {
            self.slots[i] = Some(record);
        }
        self.stats.uploads += 1;
        self.stats.bytes_read += page.length;
        self.total_read += page.length as u64;
    }
    fn fault(&mut self, key: Key) {
        self.faults = self.faults.saturating_add(1);
        if let Some(m) = self.models.get_mut(&key.0) {
            m.failures.insert(key.1, self.stamp + 120);
        }
    }
    /// Drain the outstanding external page reads. The caller must respond
    /// once per ticket, including failures, with finish_request.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.outgoing)
    }
    pub fn finish_request(&mut self, r: Request, bytes: &[u8]) -> Result<bool, String> {
        self.finish_using(r, |catalog| catalog.decode(r.page, bytes))
    }
    #[cfg(all(feature = "delivery", any(test, target_arch = "wasm32")))]
    pub(crate) fn delivery_pending(&mut self, r: Request) -> Option<[u32; 11]> {
        let key = (r.slot, r.page);
        if self.pending.get(&key) != Some(&r) {
            return None;
        }
        if !self.wanted.contains(&key) {
            self.pending.remove(&key);
            return None;
        }
        Some(self.models[&r.slot].catalog.nodes[r.page as usize].delivery_descriptor())
    }
    #[cfg(all(feature = "delivery", any(test, target_arch = "wasm32")))]
    pub(crate) fn finish_delivery(&mut self, r: Request, packet: &[u8]) -> Result<bool, String> {
        self.finish_using(r, |catalog| {
            catalog.nodes[r.page as usize].delivery_mesh(packet)
        })
    }
    fn finish_using(
        &mut self,
        r: Request,
        decode: impl FnOnce(&Catalog) -> Result<Mesh, crate::cluster::Error>,
    ) -> Result<bool, String> {
        let key = (r.slot, r.page);
        if self.pending.get(&key) != Some(&r) {
            return Ok(false);
        }
        self.pending.remove(&key);
        if !self.wanted.contains(&key) {
            return Ok(false);
        }
        let mesh = match decode(&self.models[&key.0].catalog) {
            Ok(m) => m,
            Err(e) => {
                self.fault(key);
                return Err(e.to_string());
            }
        };
        if !self.make_room(key) {
            self.stats.limited += 1;
            return Ok(false);
        }
        self.upload(key, &mesh);
        Ok(true)
    }
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests;
