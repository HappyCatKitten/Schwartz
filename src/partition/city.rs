//! Static districts with independently paged geometry, materials and placements.
//! The CPU owns the working set. A host reads exact ranges, decompresses them
//! and uploads a resource only while its reservation is still current.
use super::{
    bounds::{Bounded, Bounds, Index},
    codec::checksum,
};
use crate::{level::Level, math::V3, mesh::Mesh};
use std::collections::{BTreeMap, BTreeSet};

mod catalog;
mod plan;
#[cfg(test)]
mod tests;

use catalog::{texture_bytes, Catalog};
pub use catalog::{Range, MAX_DIRECTORY, MAX_ENCODED, MAX_PAGE};

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub near: f32,
    pub far: f32,
    pub lookahead: f32,
    pub cells: usize,
    pub meshes: usize,
    pub layers: usize,
    pub geometry_bytes: usize,
    pub texture_bytes: usize,
    pub instances: usize,
    pub proxies: usize,
    pub pending: usize,
    pub staging_bytes: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            near: 175.,
            far: 1500.,
            lookahead: 80.,
            cells: 24,
            meshes: 192,
            layers: 96,
            geometry_bytes: 64 << 20,
            texture_bytes: 96 << 20,
            instances: 65_536,
            proxies: 24_576,
            pending: 12,
            staging_bytes: 32 << 20,
        }
    }
}
impl Budget {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1.0..=50_000.).contains(&self.near)
            || !(self.near..=100_000.).contains(&self.far)
            || !(0.0..=10_000.).contains(&self.lookahead)
            || !(1..=4096).contains(&self.cells)
            || !(1..=255).contains(&self.meshes)
            || !(1..=256).contains(&self.layers)
            || !(1..=512 << 20).contains(&self.geometry_bytes)
            || !(1..=512 << 20).contains(&self.texture_bytes)
            || !(1..=262_143).contains(&self.instances)
            || !(1..=262_143).contains(&self.proxies)
            || self.instances + self.proxies > 262_144
            || !(1..=64).contains(&self.pending)
            || !(1..=256 << 20).contains(&self.staging_bytes)
        {
            return Err("Invalid city residency budget");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Layer,
    Mesh,
    Placements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub key: usize,
    pub ticket: u32,
    pub range: Range,
    pub kind: Kind,
}

/// The texture is three consecutive RGBA planes with full mip chains.
/// A mesh already has its vertex styles translated to physical material slots.
pub enum Upload<'a> {
    Layer(u32, &'a [u8]),
    Mesh(u32, Mesh),
}

#[derive(Default, Clone, Debug)]
pub struct Stats {
    /// Live game-provided placements that resolved to resident source meshes.
    pub moving: usize,
    pub selected: usize,
    pub detailed: usize,
    pub visible: usize,
    pub proxies: usize,
    pub limited: usize,
    pub omitted: usize,
    pub instances: usize,
    pub meshes: usize,
    pub layers: usize,
    pub materials: usize,
    pub geometry_bytes: usize,
    pub texture_bytes: usize,
    pub staging_bytes: usize,
    pub pending: usize,
    pub evicted: u64,
    pub canceled: u64,
    pub faults: u64,
    pub bytes_read: u64,
    pub uploaded: u64,
}

#[derive(Default)]
struct Entry {
    slot: u32,
    revision: u32,
    ready: bool,
    rows: Vec<f32>,
    ticket: u32,
    retry: u64,
}

/// Revision zero identifies the immutable skyline of a given cell. The
/// transfer ticket changes on each reload of detailed placement records.
pub(crate) enum Batch<'a> {
    Detail(u32, &'a [f32]),
    Skyline(&'a [[f32; 8]]),
}

impl Batch<'_> {
    pub fn revision(&self) -> u32 {
        match self {
            Self::Detail(ticket, _) => *ticket,
            Self::Skyline(_) => 0,
        }
    }

    pub fn append(&self, out: &mut Vec<f32>) {
        match self {
            Self::Detail(_, rows) => out.extend_from_slice(rows),
            Self::Skyline(rows) => {
                for &[x, y, z, sx, sy, sz, tint, model] in *rows {
                    out.extend_from_slice(&[
                        model, 0., 0., 1e6, x, y, z, 0., 0., 0., 1., sx, sy, sz, tint, 0.,
                    ]);
                }
            }
        }
    }
}

pub struct Stream {
    catalog: Catalog,
    budget: Budget,
    skyline_layers: BTreeSet<usize>,
    entries: BTreeMap<usize, Entry>,
    materials: BTreeMap<usize, usize>,
    active: Vec<usize>,
    visible: Vec<usize>,
    priority: Vec<usize>,
    frame: u64,
    serial: u32,
    last_view: Option<(V3, V3)>,
    skyline_center: Option<V3>,
    dirty: bool,
    readiness_changed: bool,
    table_dirty: bool,
    moving: Vec<f32>,
    movers_changed: bool,
    stats: Stats,
    releases: Vec<u32>,
}
impl Stream {
    /// Returns the new persistent level separately, so a malformed archive
    /// can be rejected without tearing down the currently rendered world.
    pub fn open(
        dir: Range,
        bytes: &[u8],
        mut budget: Budget,
    ) -> Result<(Self, Level), &'static str> {
        budget.validate()?;
        let (mut catalog, mut level) = Catalog::parse(dir, bytes)?;
        budget.meshes = budget.meshes.min(256 - catalog.pinned);
        let cost = texture_bytes(catalog.side);
        budget.layers = budget
            .layers
            .min(catalog.layers)
            .min(budget.texture_bytes / cost);
        if catalog.layers != 0 && budget.layers == 0 {
            return Err("No room for a single surface layer");
        }
        // Shared distant materials are always charged to the same budget.
        // Leave at least one layer available for nearby detail. Tiny budgets
        // fall back to a solid proxy rather than blocking a detailed cell.
        let cap = budget
            .layers
            .div_ceil(4)
            .min(budget.layers.saturating_sub(1));
        let mut skyline_layers = BTreeSet::new();
        catalog.skyline.retain(|&id| {
            let layer = catalog.materials[id][3];
            if layer < 0. {
                return true;
            }
            let key = layer as usize;
            if skyline_layers.contains(&key) {
                return true;
            }
            let page = catalog.pages[key];
            if skyline_layers.len() == cap
                || page.length as usize + page.decoded as usize > budget.staging_bytes
            {
                return false;
            }
            skyline_layers.insert(key);
            true
        });
        let materials: BTreeMap<_, _> = catalog
            .skyline
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i + 1))
            .collect();
        for v in level.meshes.iter_mut().flat_map(|m| &mut m.verts) {
            if v.style == 0. {
                continue;
            }
            if let Some(&slot) = materials.get(&((v.style - 32.) as usize)) {
                v.style = 32. + slot as f32;
            } else {
                v.style = 0.;
                v.tint = crate::math::v(0.15, 0.20, 0.24);
            }
        }
        let entries = skyline_layers
            .iter()
            .enumerate()
            .map(|(slot, &key)| {
                (
                    key,
                    Entry {
                        slot: slot as u32,
                        ..Entry::default()
                    },
                )
            })
            .collect();
        let stats = Stats {
            texture_bytes: cost * budget.layers,
            ..Stats::default()
        };
        Ok((
            Self {
                catalog,
                budget,
                skyline_layers,
                entries,
                materials,
                active: vec![],
                visible: vec![],
                priority: vec![],
                frame: 0,
                serial: 0,
                last_view: None,
                skyline_center: None,
                dirty: true,
                readiness_changed: false,
                table_dirty: true,
                moving: vec![],
                movers_changed: false,
                stats,
                releases: vec![],
            },
            level,
        ))
    }
    pub fn stats(&self) -> &Stats {
        &self.stats
    }
    /// Set a frame of moving objects using the 16-float instance layout.
    /// The first field indexes a source mesh in the file. No transient slot
    /// numbers escape to gameplay. Moving objects never pin or request pages.
    pub fn set_moving(&mut self, data: &[f32]) -> Result<(), &'static str> {
        let cap = 4096.min(262_144 - self.budget.instances - self.budget.proxies);
        if !data.len().is_multiple_of(16) || data.len() > cap * 16 {
            return Err("Invalid moving instance count");
        }
        if self.moving == data {
            return Ok(());
        }
        for &row in data.as_chunks::<16>().0 {
            let mut item = row;
            if item[0].fract() != 0. || !(0.0..self.catalog.meshes.len() as f32).contains(&item[0])
            {
                return Err("Unknown city source mesh");
            }
            item[0] = 0.;
            crate::visibility::validate_placement(&item)?;
        }
        self.moving.clear();
        self.moving.extend_from_slice(data);
        self.movers_changed = true;
        Ok(())
    }
    /// Resolve material dependencies again whenever an owner changes. A
    /// released slot can immediately belong to an entirely different mesh.
    pub fn moving_instances(&self) -> impl Iterator<Item = [f32; 16]> + '_ {
        let c = &self.catalog;
        self.moving
            .as_chunks::<16>()
            .0
            .iter()
            .filter_map(|&record| {
                let mut a = record;
                let source = a[0] as usize;
                let entry = self.entries.get(&(c.layers + source))?;
                if !entry.ready || !self.materials_ready(source) {
                    return None;
                }
                a[0] = entry.slot as f32;
                Some(a)
            })
    }
    fn materials_ready(&self, source: usize) -> bool {
        self.catalog.meshes[source].iter().all(|&id| {
            let layer = self.catalog.materials[id][3];
            layer < 0. || self.entries.get(&(layer as usize)).is_some_and(|e| e.ready)
        })
    }
    pub(crate) fn update_moving(
        &mut self,
        write: impl FnOnce(&[f32]) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.movers_changed
            || (!self.moving.is_empty() && (self.dirty || self.readiness_changed))
        {
            let mapped: Vec<_> = self.moving_instances().flatten().collect();
            write(&mapped)?;
            self.stats.moving = mapped.len() / 16;
            self.movers_changed = false;
        }
        Ok(())
    }
    pub fn counts(&self) -> [usize; 3] {
        [
            self.catalog.cells.len(),
            self.catalog.meshes.len(),
            self.catalog.layers,
        ]
    }
    pub fn texture_shape(&self) -> [usize; 2] {
        [self.catalog.side, self.budget.layers]
    }
    fn kind(&self, key: usize) -> Kind {
        if key < self.catalog.layers {
            Kind::Layer
        } else if key < self.catalog.first_cell() {
            Kind::Mesh
        } else {
            Kind::Placements
        }
    }
    fn cost(&self, key: usize) -> usize {
        let p = self.catalog.pages[key];
        p.length as usize + p.decoded as usize
    }
    pub fn requests(&mut self, max: usize) -> Vec<Request> {
        let mut out = vec![];
        for &key in &self.priority {
            if out.len() >= max || self.stats.pending >= self.budget.pending {
                break;
            }
            let cost = self.cost(key);
            if cost + self.stats.staging_bytes > self.budget.staging_bytes {
                continue;
            }
            let entry = self.entries.get_mut(&key).unwrap();
            if entry.ready || entry.ticket != 0 || self.frame < entry.retry {
                continue;
            }
            self.serial = self.serial.wrapping_add(1).max(1);
            entry.ticket = self.serial;
            self.stats.pending += 1;
            self.stats.staging_bytes += cost;
            out.push(Request {
                key,
                ticket: self.serial,
                range: self.catalog.pages[key],
                kind: self.kind(key),
            });
        }
        out
    }
    pub fn pending(&self, key: usize, ticket: u32) -> bool {
        ticket != 0 && self.entries.get(&key).is_some_and(|e| e.ticket == ticket)
    }
    fn retire(&mut self, key: usize) {
        self.stats.pending -= 1;
        self.stats.staging_bytes -= self.cost(key);
        self.entries.get_mut(&key).unwrap().ticket = 0;
    }
    pub fn fail(&mut self, key: usize, ticket: u32) -> bool {
        if !self.pending(key, ticket) {
            return false;
        }
        self.retire(key);
        self.entries.get_mut(&key).unwrap().retry = self.frame + 30;
        self.stats.faults += 1;
        true
    }
    /// The callback is synchronous. A failed transfer never promotes an
    /// incomplete district, even if all its other dependencies arrived.
    pub fn finish(
        &mut self,
        key: usize,
        ticket: u32,
        bytes: &[u8],
        upload: impl FnOnce(Upload<'_>) -> bool,
    ) -> Result<bool, &'static str> {
        if !self.pending(key, ticket) {
            return Ok(false);
        }
        let page = self.catalog.pages[key];
        let result = if page.valid_payload(bytes) {
            self.receive(key, bytes, upload)
        } else {
            Err("Bad city page length or checksum")
        };
        if let Err(e) = result {
            self.fail(key, ticket);
            return Err(e);
        }
        self.retire(key);
        let entry = self.entries.get_mut(&key).unwrap();
        entry.ready = true;
        entry.revision = ticket;
        self.table_dirty |= self.skyline_layers.contains(&key);
        self.stats.bytes_read += page.length as u64;
        if self.kind(key) != Kind::Placements {
            self.stats.uploaded += page.decoded as u64;
        }
        self.readiness_changed = true;
        Ok(true)
    }
    fn receive(
        &mut self,
        key: usize,
        bytes: &[u8],
        upload: impl FnOnce(Upload<'_>) -> bool,
    ) -> Result<(), &'static str> {
        let page_slot = self.entries[&key].slot;
        match self.kind(key) {
            Kind::Layer => {
                if !upload(Upload::Layer(page_slot, bytes)) {
                    return Err("Layer upload failed");
                }
            }
            Kind::Mesh => {
                let mut level = Level::decode(bytes).map_err(|_| "Invalid mesh page")?;
                if !level.scene.actors.is_empty()
                    || level.meshes.len() != 1
                    || !level.scene.ground.strokes.is_empty()
                {
                    return Err("Expected one static city mesh");
                }
                let refs = &self.catalog.meshes[key - self.catalog.layers];
                let mappings: Vec<_> = refs
                    .iter()
                    .map(|m| (32 + self.materials[m]) as f32)
                    .collect();
                let mut mesh = level.meshes.pop().unwrap();
                for v in &mut mesh.verts {
                    let style = v.style - 32.;
                    if style.fract() != 0. || !(0.0..mappings.len() as f32).contains(&style) {
                        return Err("Invalid local surface index");
                    }
                    v.style = mappings[style as usize];
                }
                if !upload(Upload::Mesh(page_slot, mesh)) {
                    return Err("Mesh upload failed");
                }
            }
            Kind::Placements => {
                let cell = &self.catalog.cells[key - self.catalog.first_cell()];
                let mut rows = Vec::with_capacity(bytes.len() / 4);
                for chunk in bytes.as_chunks::<64>().0 {
                    let mut row = [0f32; 16];
                    for (dst, src) in row.iter_mut().zip(chunk.as_chunks::<4>().0) {
                        *dst = f32::from_le_bytes(*src);
                    }
                    if row[0].fract() != 0. || !(0.0..cell.meshes.len() as f32).contains(&row[0]) {
                        return Err("Invalid local city mesh index");
                    }
                    let model = cell.meshes[row[0] as usize];
                    row[0] = self.entries[&(self.catalog.layers + model)].slot as f32;
                    crate::visibility::validate_placement(&row)?;
                    rows.extend_from_slice(&row);
                }
                self.entries.get_mut(&key).unwrap().rows = rows;
            }
        }
        Ok(())
    }
    pub fn take_releases(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.releases)
    }

    /// Build the same validated material table used by ordinary loaded scenes.
    /// Slot zero is reserved. Shared skyline materials never move.
    pub fn take_table(&mut self) -> Option<Vec<f32>> {
        if !self.table_dirty {
            return None;
        }
        let mut data = vec![0.; 8 + 1024 * 12];
        data[0] = 1024.;
        data[3] = self.budget.layers as f32;
        for record in data[8..].as_chunks_mut::<12>().0 {
            record.copy_from_slice(&[0.26, 0.31, 0.36, -1., 1., 0.76, 0., 0., 0., 0., 1., 1.]);
        }
        for (&material, &slot) in &self.materials {
            let mut m = self.catalog.materials[material];
            if m[3] >= 0. {
                let key = m[3] as usize;
                let entry = &self.entries[&key];
                if !entry.ready && self.skyline_layers.contains(&key) {
                    // A skyline may draw immediately, before its layer is ready.
                    // Never sample the previous contents of an array slot.
                    m = [0.15, 0.20, 0.24, -1., 1., 0.7, 0., 0., 0., 0., 1., 1.];
                } else {
                    m[3] = entry.slot as f32;
                }
            }
            data[8 + slot * 12..20 + slot * 12].copy_from_slice(&m);
        }
        self.table_dirty = false;
        crate::surfaces::table(&data)
    }
}
