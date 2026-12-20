//! Distance selection, reservation, asynchronous ownership and active views.
mod environment;
use super::{state, Asset, Catalog};
use crate::{math::V3, scene::Actor};
pub use environment::{CellLevel, MAX_MOVERS};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// All limits apply to one mounted world. Near and far are measured against
/// the horizontal extent of each cell, not the location of its origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    pub near: f32,
    pub far: f32,
    pub hysteresis: f32,
    /// Maximum loaded and in-flight cells combined.
    pub cells: u32,
    /// Maximum loaded and in-flight detail actors combined.
    pub actors: u32,
    /// Maximum decoded detail bytes including in-flight reservations.
    pub bytes: u32,
    /// Maximum coarse actors in the active proxy view.
    pub proxies: u32,
    /// New requests or synchronous reads admitted per update.
    pub requests: u32,
    /// Outstanding asynchronous requests.
    pub pending: u32,
    /// Encoded bytes admitted per update, never split inside a cell.
    pub transfer_bytes: u32,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            near: 96.,
            far: 640.,
            hysteresis: 16.,
            cells: 24,
            actors: 8192,
            bytes: 4 << 20,
            proxies: 4096,
            requests: 4,
            pending: 12,
            transfer_bytes: 256 << 10,
        }
    }
}
impl Budget {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.0..=1_000_000.).contains(&self.near)
            || !(self.near..=2_000_000.).contains(&self.far)
            || !(0.0..=1_000_000.).contains(&self.hysteresis)
            || !(1..=4096).contains(&self.cells)
            || !(1..=262_144).contains(&self.actors)
            || !(1..=128 << 20).contains(&self.bytes)
            || !(1..=131_072).contains(&self.proxies)
            || !(1..=128).contains(&self.requests)
            || !(1..=128).contains(&self.pending)
            || !(1..=64 << 20).contains(&self.transfer_bytes)
        {
            return Err("Invalid partition budget".into());
        }
        Ok(())
    }
}

/// A range ticket. All five words are matched on completion. Cancelled or
/// replaced requests can never install data into a reused cell slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub generation: u32,
    pub ticket: u32,
    pub cell: u32,
    pub offset: u32,
    pub length: u32,
}

/// Frame counters cover activity since the preceding update. The resident
/// and pending counts also reflect replies already committed by the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub cells: u32,
    pub source_actors: u32,
    pub candidates: u32,
    pub wanted: u32,
    pub resident: u32,
    pub pending: u32,
    pub requested: u32,
    pub loaded: u32,
    pub evicted: u32,
    pub canceled: u32,
    pub faults: u32,
    pub limited: u32,
    /// Visible structural proxies participating in nearby lighting.
    pub promoted: u32,
    /// Visible authored collision supports among the promoted proxies.
    pub supports: u32,
    /// Visible placements charged to the separate MAX_MOVERS pool.
    pub movers: u32,
    /// Visible resident detail, excluding promoted supports and movers.
    pub actors: u32,
    /// Visible directory proxies, including supports.
    pub proxies: u32,
    pub proxy_cells: u32,
    /// Near cells currently represented by coarse geometry.
    pub fallbacks: u32,
    /// Decoded payload bytes, excluding the directory and flattened views.
    pub bytes: u32,
    pub bytes_read: u32,
    pub overrides: u32,
    /// Count of prefix and payload bytes consumed by the stream.
    pub total_read: u64,
    pub total_evictions: u64,
    pub total_requests: u64,
    pub total_faults: u64,
}
#[derive(Clone, Copy, Default)]
struct Events {
    loaded: u32,
    evicted: u32,
    canceled: u32,
    faults: u32,
    bytes_read: u32,
    requested: u32,
}
static GENERATION: AtomicU32 = AtomicU32::new(1);
fn generation() -> u32 {
    loop {
        let id = GENERATION.fetch_add(1, Ordering::Relaxed);
        if id != 0 {
            return id;
        }
    }
}
type Residents = BTreeMap<u32, Box<[Actor]>>;

#[derive(Default)]
struct View {
    cells: Vec<u32>,
    next: Vec<u32>,
    owners: Vec<u32>,
    actors: Vec<Actor>,
    #[cfg(feature = "renderer")]
    emitters: Vec<u32>,
    supports: u32,
    promoted: u32,
    movers: u32,
    dirty: bool,
}
impl View {
    fn add(&mut self, id: u32, mut a: Actor, changes: &state::Changes) -> bool {
        if let Some(edit) = changes.get(&(id, a.id)) {
            edit.apply(&mut a);
        }
        if a.is_visible() {
            self.owners.push(id);
            self.actors.push(a);
            true
        } else {
            false
        }
    }
    fn publish(
        &mut self,
        catalog: &Catalog,
        details: Option<&Residents>,
        changes: &state::Changes,
        env: &environment::Environment,
    ) -> bool {
        self.next.sort_unstable();
        if self.next == self.cells && !self.dirty {
            return false;
        }
        std::mem::swap(&mut self.cells, &mut self.next);
        self.dirty = false;
        self.actors.clear();
        self.owners.clear();
        for i in 0..self.cells.len() {
            let id = self.cells[i];
            if let Some(source) = details {
                for mut a in source[&id].iter().copied() {
                    if env.place(id, &mut a) {
                        self.add(id, a, changes);
                    }
                }
            } else {
                let (support, total) = env.range(id);
                for mut a in catalog.proxies(id).take(total).skip(support) {
                    if env.place(id, &mut a) {
                        self.add(id, a, changes);
                    }
                }
            }
        }
        if details.is_some() {
            env.append(self, catalog, changes);
        }
        #[cfg(feature = "renderer")]
        {
            self.emitters.clear();
            for (i, a) in self.actors.iter().enumerate() {
                if a.mat.glow > 0. && env.linked(self.owners[i], a.id) {
                    self.emitters.push(i as u32);
                }
            }
        }
        true
    }
}
#[derive(Clone, Copy)]
struct Candidate {
    id: u32,
    distance2: f32,
    score: f32,
    near: bool,
}

/// One independently budgeted working set. Mounting a fresh stream gives it
/// a distinct generation, so even late replies from a previous world are inert.
pub struct Stream {
    #[cfg(feature = "stream_budget")]
    pub(crate) stream: Option<crate::stream_budget::Grant>,
    asset: Asset,
    budget: Budget,
    generation: u32,
    ticket: u32,
    tick: u64,
    eye: Option<V3>,
    revision: u64,
    detail_revision: u64,
    reported: u64,
    stats: Stats,
    events: Events,
    candidates: Vec<Candidate>,
    wanted: Vec<u32>,
    selected: Vec<bool>,
    residents: Residents,
    pending: BTreeMap<u32, Request>,
    outgoing: Vec<Request>,
    retry: BTreeMap<u32, u64>,
    environment: environment::Environment,
    near: View,
    far: View,
    dirty: bool,
    pub(super) changes: state::Changes,
}
impl Stream {
    pub fn new(asset: Asset) -> Self {
        Self::with_budget(asset, Budget::default()).expect("Valid default partition budget")
    }
    pub fn with_budget(asset: Asset, budget: Budget) -> Result<Self, String> {
        budget.validate()?;
        let catalog = asset.catalog();
        let stats = Stats {
            cells: catalog.cells().len() as u32,
            source_actors: catalog.actors,
            total_read: catalog.directory_bytes as u64,
            ..Stats::default()
        };
        Ok(Self {
            #[cfg(feature = "stream_budget")]
            stream: None,
            asset,
            budget,
            generation: generation(),
            ticket: 0,
            tick: 0,
            eye: None,
            revision: 0,
            detail_revision: 0,
            reported: 0,
            stats,
            events: Events::default(),
            candidates: vec![],
            wanted: vec![],
            selected: vec![false; stats.cells as usize],
            residents: BTreeMap::new(),
            pending: BTreeMap::new(),
            outgoing: vec![],
            retry: BTreeMap::new(),
            environment: environment::Environment::default(),
            near: View::default(),
            far: View::default(),
            dirty: true,
            changes: BTreeMap::new(),
        })
    }
    pub fn catalog(&self) -> &Catalog {
        self.asset.catalog()
    }
    pub fn budget(&self) -> Budget {
        self.budget
    }
    pub fn generation(&self) -> u32 {
        self.generation
    }
    pub fn set_budget(&mut self, b: Budget) -> Result<(), String> {
        b.validate()?;
        if self.budget != b {
            self.budget = b;
            if let Some(eye) = self.eye {
                self.plan(eye);
                self.publish();
            }
        }
        Ok(())
    }
    /// Visible near records, then any supports and active movers. IDs are
    /// local to the source cell even after a moving actor crosses a boundary.
    pub fn actors(&self) -> &[Actor] {
        &self.near.actors
    }
    pub fn proxies(&self) -> &[Actor] {
        &self.far.actors
    }
    /// Parallel arrays, one cell ID per visible record.
    pub fn actor_cells(&self) -> &[u32] {
        &self.near.owners
    }
    pub fn proxy_cells(&self) -> &[u32] {
        &self.far.owners
    }
    /// One entry per near cell, including cells with all their records hidden.
    pub fn active_cells(&self) -> &[u32] {
        &self.near.cells
    }
    pub fn has_cell(&self, id: u32) -> bool {
        self.residents.contains_key(&id)
    }
    #[cfg(feature = "stream_budget")]
    pub(crate) fn pending_bytes(&self) -> u32 {
        self.pending
            .values()
            .fold(0u32, |n, req| n.saturating_add(req.length))
    }
    #[cfg(feature = "stream_budget")]
    pub(crate) fn grant(&mut self, next: Option<crate::stream_budget::Grant>) {
        let changed = self.stream.map(|g| g.resident) != next.map(|g| g.resident);
        self.stream = next;
        if changed {
            if let Some(eye) = self.eye {
                self.plan(eye);
                self.publish();
            }
        }
    }
    pub fn stats(&self) -> Stats {
        Stats {
            resident: self.residents.len() as u32,
            pending: self.pending.len() as u32,
            overrides: self.changes.len() as u32,
            ..self.stats
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn detail_revision(&self) -> u64 {
        self.detail_revision
    }

    /// Plan requests, perform bounded local reads and publish one coherent
    /// active view. Invalid camera positions preserve the last valid view.
    /// Returns true once per change to either view, including budget changes.
    pub fn update(&mut self, eye: V3) -> bool {
        if !eye.finite() {
            return false;
        }
        self.tick = self.tick.saturating_add(1);
        let eye = self.environment.world_eye(eye);
        if self.eye != Some(eye) {
            self.plan(eye);
            self.eye = Some(eye);
        }
        if self.residents.len() + self.pending.len() < self.wanted.len() {
            self.request();
        }
        if self.dirty {
            self.publish();
        }
        let events = std::mem::take(&mut self.events);
        self.stats.requested = events.requested;
        self.stats.loaded = events.loaded;
        self.stats.evicted = events.evicted;
        self.stats.canceled = events.canceled;
        self.stats.faults = events.faults;
        self.stats.bytes_read = events.bytes_read;
        let changed = self.reported != self.revision;
        self.reported = self.revision;
        changed
    }

    /// The desired set includes in-flight reservations. Even if every
    /// response arrives together, it will fit in the decoded memory limit.
    fn plan(&mut self, eye: V3) {
        let b = self.budget;
        #[cfg(feature = "stream_budget")]
        let b = Budget {
            bytes: self.stream.map_or(b.bytes, |g| g.resident.min(b.bytes)),
            ..b
        };
        let catalog = self.asset.catalog();
        self.candidates.clear();
        let candidates = &mut self.candidates;
        let selected = &self.selected;
        catalog.visit(eye, b.far, |id, d2| {
            let retained = selected[id as usize];
            let radius = b.near + if retained { b.hysteresis } else { 0. };
            // Give already selected cells a small tie advantage, while a
            // large camera movement still gives the nearest cells priority.
            let score = if retained { d2 * 0.9 } else { d2 };
            candidates.push(Candidate {
                id,
                score,
                distance2: d2,
                near: d2 <= radius * radius,
            });
        });
        candidates.sort_unstable_by(|a, b| a.score.total_cmp(&b.score).then(a.id.cmp(&b.id)));
        for &id in &self.wanted {
            self.selected[id as usize] = false
        }
        self.wanted.clear();
        let (mut actors, mut bytes) = (0u32, 0u32);
        self.stats.limited = 0;
        for c in &self.candidates {
            if !c.near {
                continue;
            }
            let info = catalog.cells()[c.id as usize];
            if self.wanted.len() >= b.cells as usize
                || actors + info.actors > b.actors
                || bytes + info.decoded_bytes() > b.bytes
                || info.length > b.transfer_bytes
            {
                self.stats.limited += 1;
                continue;
            }
            actors += info.actors;
            bytes += info.decoded_bytes();
            self.selected[c.id as usize] = true;
            self.wanted.push(c.id);
        }
        self.stats.candidates = self.candidates.len() as u32;
        self.stats.wanted = self.wanted.len() as u32;
        let selected = &self.selected;
        self.retry.retain(|&id, _| selected[id as usize]);
        let before = self.pending.len();
        self.pending.retain(|&id, _| selected[id as usize]);
        if self.pending.len() > b.pending as usize {
            let mut slots = b.pending;
            for id in &self.wanted {
                if self.pending.contains_key(id) {
                    if slots > 0 {
                        slots -= 1;
                    } else {
                        self.pending.remove(id);
                    }
                }
            }
        }
        self.events.canceled += (before - self.pending.len()) as u32;
        self.outgoing
            .retain(|r| self.pending.get(&r.cell) == Some(r));
        let before = self.residents.len();
        self.residents.retain(|&id, _| selected[id as usize]);
        let evicted = (before - self.residents.len()) as u32;
        self.events.evicted += evicted;
        self.stats.total_evictions += evicted as u64;
        self.stats.bytes = self
            .residents
            .keys()
            .map(|&id| catalog.cells()[id as usize].decoded_bytes())
            .sum();
        self.dirty = true;
    }
    fn request(&mut self) {
        let mut bytes = self.budget.transfer_bytes;
        #[cfg(feature = "stream_budget")]
        if let Some(g) = self.stream {
            bytes = bytes.min(g.network.saturating_sub(g.used));
        }
        let external = self.asset.is_external();
        for i in 0..self.wanted.len() {
            let id = self.wanted[i];
            #[cfg(feature = "stream_budget")]
            if self.stream.is_some_and(|g| self.events.requested >= g.work) {
                break;
            }
            if self.events.requested >= self.budget.requests
                || (external && self.pending.len() >= self.budget.pending as usize)
            {
                break;
            }
            if self.residents.contains_key(&id)
                || self.pending.contains_key(&id)
                || self.retry.get(&id).is_some_and(|&due| due > self.tick)
            {
                continue;
            }
            let info = self.catalog().cells()[id as usize];
            if info.length > bytes {
                continue;
            }
            bytes -= info.length;
            #[cfg(feature = "stream_budget")]
            if let Some(g) = self.stream.as_mut() {
                g.used += info.length;
            }
            self.events.requested += 1;
            self.stats.total_requests += 1;
            self.retry.remove(&id);
            if external {
                self.ticket = self.ticket.wrapping_add(1);
                if self.ticket == 0 {
                    self.generation = generation();
                    self.ticket = 1;
                }
                let req = Request {
                    generation: self.generation,
                    ticket: self.ticket,
                    cell: id,
                    offset: info.offset,
                    length: info.length,
                };
                self.pending.insert(id, req);
                self.outgoing.push(req);
            } else {
                let decoded = self.asset.read(id);
                self.consumed(info.length);
                match decoded {
                    Ok(actors) => self.commit(id, actors),
                    Err(_) => self.failed(id),
                }
            }
        }
    }
    fn consumed(&mut self, length: u32) {
        self.events.bytes_read = self.events.bytes_read.saturating_add(length);
        self.stats.total_read += length as u64;
    }
    fn commit(&mut self, id: u32, actors: Vec<Actor>) {
        self.stats.bytes += self.catalog().cells()[id as usize].decoded_bytes();
        self.residents.insert(id, actors.into_boxed_slice());
        self.events.loaded += 1;
        self.dirty = true;
    }
    fn failed(&mut self, id: u32) {
        self.retry.insert(id, self.tick.saturating_add(30));
        self.events.faults += 1;
        self.stats.total_faults += 1;
    }

    fn publish(&mut self) {
        self.near.next.clear();
        self.far.next.clear();
        let catalog = self.asset.catalog();
        let mut proxy_count = 0u32;
        let mut fallbacks = 0;
        for c in &self.candidates {
            if self.residents.contains_key(&c.id) {
                self.near.next.push(c.id);
            } else {
                let count = catalog.cells()[c.id as usize].proxies;
                if let Some(count) = self.environment.reserve(
                    *c,
                    count,
                    self.budget.proxies - proxy_count,
                    self.budget.hysteresis,
                ) {
                    self.far.next.push(c.id);
                    proxy_count += count;
                    fallbacks += u32::from(c.near);
                }
            }
        }
        self.environment
            .finish(self.eye, self.budget.far, &mut self.near, &mut self.far);
        let detail = self.near.publish(
            catalog,
            Some(&self.residents),
            &self.changes,
            &self.environment,
        );
        let proxy = self
            .far
            .publish(catalog, None, &self.changes, &self.environment);
        if detail {
            self.detail_revision += 1;
        }
        if detail || proxy {
            self.revision += 1;
        }
        self.stats.fallbacks = fallbacks;
        self.stats.proxy_cells = self.far.cells.len() as u32;
        self.stats.promoted = self.near.promoted;
        self.stats.supports = self.near.supports;
        self.stats.movers = self.near.movers;
        self.stats.actors = self.near.actors.len() as u32 - self.near.promoted - self.near.movers;
        self.stats.proxies = self.far.actors.len() as u32 + self.near.promoted;
        self.dirty = false;
    }
    pub(super) fn changed(&mut self, id: Option<u32>) {
        if id.is_some_and(|id| self.environment.affects_detail(id)) {
            self.near.dirty = true;
            self.dirty = true;
        }
        for view in [&mut self.near, &mut self.far] {
            if id.is_none_or(|id| view.cells.binary_search(&id).is_ok()) {
                view.dirty = true;
                self.dirty = true;
            }
        }
    }

    /// Drain new external reads. The host can test pending() during a long
    /// fetch and abort cancelled ranges without sending an error.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.outgoing)
    }
    pub fn pending(&self, r: Request) -> bool {
        self.pending.get(&r.cell) == Some(&r)
    }
    fn remove(&mut self, r: Request) -> bool {
        if !self.pending(r) {
            return false;
        }
        self.pending.remove(&r.cell);
        self.outgoing.retain(|item| *item != r);
        true
    }
    /// A valid reply is committed immediately. The next update publishes all
    /// completed cells in one batch. Stale or duplicate ranges return false.
    pub fn finish_request(&mut self, r: Request, bytes: &[u8]) -> Result<bool, String> {
        if !self.remove(r) {
            return Ok(false);
        }
        self.consumed(bytes.len().min(r.length as usize) as u32);
        match self.catalog().decode(r.cell, bytes) {
            Ok(actors) => {
                self.commit(r.cell, actors);
                Ok(true)
            }
            Err(error) => {
                self.failed(r.cell);
                Err(error)
            }
        }
    }
    /// Report a transfer failure. Retry after 30 updates while still wanted.
    pub fn fail_request(&mut self, r: Request) -> bool {
        if !self.remove(r) {
            return false;
        }
        self.failed(r.cell);
        true
    }
    /// Cancel a valid request with no penalty. It may be reissued next update.
    pub fn cancel_request(&mut self, r: Request) -> bool {
        if !self.remove(r) {
            return false;
        }
        self.events.canceled += 1;
        true
    }
}
