use super::{plan::Plan, Asset, Catalog, PAGE_BYTES};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// Physical atlas slots, including the permanently pinned root.
    pub slots: u32,
    /// Maximum new page installs and new requests per update.
    pub uploads: u32,
    /// Maximum outstanding requests and staged replies combined.
    pub pending: u32,
    /// Maximum encoded bytes requested per update.
    pub transfer_bytes: u32,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            slots: 64,
            uploads: 4,
            pending: 12,
            transfer_bytes: 4 * PAGE_BYTES as u32,
        }
    }
}
impl Budget {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=1024).contains(&self.slots)
            || !(1..=128).contains(&self.uploads)
            || !(1..=128).contains(&self.pending)
            || !(PAGE_BYTES as u32..=64 << 20).contains(&self.transfer_bytes)
        {
            return Err("Invalid texture streaming budget".into());
        }
        Ok(())
    }
}

/// A half-open rectangle in normalized texture coordinates. Equal endpoints
/// sample one point. Repeating rectangles can span negative UVs or many turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Demand {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub mip: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub generation: u32,
    pub ticket: u32,
    pub page: u32,
    pub offset: u32,
    pub length: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upload<'a> {
    pub slot: u32,
    pub page: u32,
    pub bytes: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub slot: u32,
    pub page: u32,
    pub mip: u32,
}

/// Frame counters cover the interval since the preceding update. Pending and
/// ready counts include replies received between updates. Byte counters refer
/// to raw page data. Total read also includes the prefix and the root.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub pages: u32,
    pub resident: u32,
    pub bytes: u32,
    pub demanded: u32,
    pub wanted: u32,
    pub pending: u32,
    pub ready: u32,
    pub requested: u32,
    pub uploads: u32,
    pub evicted: u32,
    pub canceled: u32,
    pub limited: u32,
    pub fallbacks: u32,
    pub faults: u32,
    pub bytes_read: u32,
    pub total_read: u64,
    pub total_requests: u64,
    pub total_uploads: u64,
    pub total_evictions: u64,
    pub total_faults: u64,
}

#[derive(Default)]
struct Events {
    canceled: u32,
    faults: u32,
    bytes_read: u32,
    evicted: u32,
}

static GENERATION: AtomicU32 = AtomicU32::new(1);
fn generation() -> u32 {
    loop {
        let n = GENERATION.fetch_add(1, Ordering::Relaxed);
        if n != 0 {
            return n;
        }
    }
}
struct Slot {
    page: u32,
    touched: u64,
    bytes: Box<[u8]>,
    dirty: bool,
}

/// One resident atlas and one tile source. CPU copies allow a host to replay
/// uploads after a graphics context reset without reading the archive again.
pub struct Cache {
    #[cfg(feature = "stream_budget")]
    pub(crate) stream: Option<crate::stream_budget::Grant>,
    asset: Asset,
    budget: Budget,
    generation: u32,
    ticket: u32,
    tick: u64,
    slots: Vec<Slot>,
    /// Exact resident slot per virtual page, or NONE.
    resident: Vec<u32>,
    /// Resolved physical slot per page, including parent fallbacks.
    resolved: Vec<u32>,
    table: Vec<u8>,
    changed: bool,
    plan: Plan,
    pending: BTreeMap<u32, Request>,
    outgoing: Vec<Request>,
    ready: BTreeMap<u32, Box<[u8]>>,
    retry: Vec<u64>,
    stats: Stats,
    events: Events,
}
impl Cache {
    pub fn new(asset: Asset) -> Self {
        Self::with_budget(asset, Budget::default()).expect("valid default tile budget")
    }
    pub fn with_budget(mut asset: Asset, budget: Budget) -> Result<Self, String> {
        budget.validate()?;
        let root = Slot {
            page: 0,
            touched: 0,
            bytes: std::mem::take(&mut asset.root),
            dirty: true,
        };
        let c = asset.catalog();
        let stats = Stats {
            pages: c.pages,
            wanted: 1,
            total_read: (c.directory_bytes + PAGE_BYTES) as u64,
            total_uploads: 1,
            ..Stats::default()
        };
        let mut resident = vec![NONE; c.pages as usize];
        resident[0] = 0;
        let level = c.levels[0];
        let mut cache = Self {
            #[cfg(feature = "stream_budget")]
            stream: None,
            plan: Plan::new(c),
            budget,
            stats,
            generation: generation(),
            ticket: 0,
            tick: 0,
            slots: vec![root],
            resident,
            resolved: vec![0; c.pages as usize],
            table: vec![0; (level.w * level.h * (c.max_mip + 1) * 4) as usize],
            changed: true,
            pending: BTreeMap::new(),
            outgoing: Vec::new(),
            ready: BTreeMap::new(),
            retry: vec![0; c.pages as usize],
            events: Events::default(),
            asset,
        };
        cache.rebuild();
        Ok(cache)
    }
    pub fn catalog(&self) -> &Catalog {
        self.asset.catalog()
    }
    pub fn generation(&self) -> u32 {
        self.generation
    }
    pub fn budget(&self) -> Budget {
        self.budget
    }
    pub fn stats(&self) -> Stats {
        Stats {
            resident: self.slots.len() as u32,
            bytes: (self.slots.len() * PAGE_BYTES) as u32,
            pending: self.pending.len() as u32,
            ready: self.ready.len() as u32,
            ..self.stats
        }
    }
    #[cfg(feature = "stream_budget")]
    pub fn cpu_page_bytes(&self) -> u32 {
        PAGE_BYTES as u32
    }
    #[cfg(feature = "stream_budget")]
    pub fn gpu_page_bytes(&self) -> u32 {
        #[cfg(feature = "material_tiles")]
        if self.catalog().materials != 0 && !crate::gpu::tile_bc3() {
            return 4 * PAGE_BYTES as u32;
        }
        PAGE_BYTES as u32
    }
    #[cfg(feature = "stream_budget")]
    pub fn range_bytes(&self) -> u32 {
        PAGE_BYTES as u32
    }

    pub(crate) fn effective_budget(&self) -> Budget {
        #[cfg(feature = "stream_budget")]
        if let Some(g) = self.stream {
            return Budget {
                slots: self.budget.slots.min(g.resident),
                pending: self.budget.pending.min(g.pending),
                uploads: self.budget.uploads.min(g.work),
                transfer_bytes: self.budget.transfer_bytes.min(g.network),
            };
        }
        self.budget
    }
    #[cfg(feature = "stream_budget")]
    pub(crate) fn grant(&mut self, next: Option<crate::stream_budget::Grant>) {
        let old = self.effective_budget();
        self.stream = next;
        self.resize(old, self.effective_budget());
    }
    /// Slot numbers are stable across a resize. Shrinking drops slots beyond
    /// the new bound. Replay the surviving slots if the atlas itself moved.
    pub fn set_budget(&mut self, budget: Budget) -> Result<(), String> {
        budget.validate()?;
        let old = self.effective_budget();
        self.budget = budget;
        self.resize(old, self.effective_budget());
        Ok(())
    }
    fn resize(&mut self, old: Budget, budget: Budget) {
        if old.slots == budget.slots && old.pending == budget.pending {
            return;
        }
        if self.slots.len() > budget.slots as usize {
            let removed = self.slots.len() as u32 - budget.slots;
            for slot in self.slots.drain(budget.slots as usize..) {
                self.resident[slot.page as usize] = NONE;
            }
            self.events.evicted += removed;
            self.stats.total_evictions += u64::from(removed);
            self.rebuild();
        }
        if old.slots != budget.slots {
            self.plan.resize(self.asset.catalog(), budget.slots);
            self.reconcile();
            self.coverage();
        }
        let limit = budget.pending as usize;
        while self.pending.len() + self.ready.len() > limit {
            if self.pending.pop_last().is_none() {
                self.ready.pop_last();
            }
            self.events.canceled += 1;
        }
        self.outgoing
            .retain(|r| self.pending.get(&r.page) == Some(r));
    }
    /// Mark every resident tile for upload, including the pinned root.
    pub fn replay(&mut self) {
        for slot in &mut self.slots {
            slot.dirty = true;
        }
        self.changed = true;
    }
    /// Drain the latest contents of each dirty slot in slot order.
    /// No earlier write to that slot needs to be issued.
    pub fn take_uploads(&mut self) -> Vec<Upload<'_>> {
        let mut out = Vec::new();
        for (i, s) in self.slots.iter_mut().enumerate() {
            if std::mem::take(&mut s.dirty) {
                out.push(Upload {
                    slot: i as u32,
                    page: s.page,
                    bytes: &s.bytes,
                });
            }
        }
        out
    }
    pub fn table_size(&self) -> [u32; 2] {
        let c = self.asset.catalog();
        let [w, h] = c.tile_count(0);
        [w, h * (c.max_mip + 1)]
    }
    /// Nearest-filtered RGBA8. Texel (x, y + mip * base_rows) stores
    /// [slot low, slot high, resident mip, 255]. Unused band space is zero.
    pub fn page_table(&self) -> &[u8] {
        &self.table
    }
    pub fn tile(&self, slot: u32) -> Option<&[u8]> {
        self.slots.get(slot as usize).map(|s| s.bytes.as_ref())
    }
    pub fn lookup(&self, mip: u32, x: u32, y: u32) -> Option<Mapping> {
        let id = self.catalog().page(mip, x, y)?;
        let slot = self.resolved[id as usize];
        let page = self.slots[slot as usize].page;
        Some(Mapping {
            slot,
            page,
            mip: self.catalog().coordinates(page)?[0],
        })
    }
    fn rebuild(&mut self) {
        let c = self.asset.catalog();
        let base = c.levels[0];
        // Coarse first. A missing child inherits an already-resolved parent.
        for mip in (0..=c.max_mip).rev() {
            let level = c.levels[mip as usize];
            for y in 0..level.h {
                for x in 0..level.w {
                    let id = (level.first + y * level.w + x) as usize;
                    let exact = self.resident[id];
                    let (slot, source_mip) = if exact != NONE {
                        (exact, mip as u8)
                    } else {
                        let parent = c.levels[mip as usize + 1];
                        let k = parent.first + y / 2 * parent.w + x / 2;
                        let offset = ((mip + 1) * base.h + y / 2) * base.w + x / 2;
                        (
                            self.resolved[k as usize],
                            self.table[offset as usize * 4 + 2],
                        )
                    };
                    self.resolved[id] = slot;
                    let offset = (((mip * base.h + y) * base.w + x) * 4) as usize;
                    self.table[offset..offset + 4].copy_from_slice(&[
                        slot as u8,
                        (slot >> 8) as u8,
                        source_mip,
                        255,
                    ]);
                }
            }
        }
        self.changed = true;
    }

    fn install(&mut self, page: u32, bytes: Box<[u8]>) {
        debug_assert!(page > 0 && self.plan.selected(page) && self.resident[page as usize] == NONE);
        let new = Slot {
            page,
            bytes,
            touched: self.tick,
            dirty: true,
        };
        let slot = if self.slots.len() < self.effective_budget().slots as usize {
            self.slots.push(new);
            self.slots.len() - 1
        } else {
            // The plan always fits. Its resident members and the root are
            // protected, so a target miss guarantees a replaceable slot.
            let (i, old) = self
                .slots
                .iter_mut()
                .enumerate()
                .skip(1)
                .filter(|(_, s)| !self.plan.selected(s.page))
                .min_by_key(|(_, s)| s.touched)
                .expect("target set fits physical slots");
            self.resident[old.page as usize] = NONE;
            *old = new;
            self.stats.total_evictions += 1;
            self.events.evicted += 1;
            i
        };
        self.resident[page as usize] = slot as u32;
        self.stats.uploads += 1;
        self.stats.total_uploads += 1;
    }

    fn reconcile(&mut self) {
        let before = self.pending.len() + self.ready.len();
        self.pending.retain(|&id, _| self.plan.selected(id));
        self.ready.retain(|&id, _| self.plan.selected(id));
        self.outgoing
            .retain(|r| self.pending.get(&r.page) == Some(r));
        self.events.canceled += (before - self.pending.len() - self.ready.len()) as u32;
        self.stats.wanted = 1 + self.plan.targets.len() as u32;
        self.stats.limited = self.plan.limited;
        self.stats.demanded = self.plan.exact.len() as u32;
    }
    fn coverage(&mut self) {
        self.stats.fallbacks = self
            .plan
            .exact
            .iter()
            .filter(|&&id| self.resident[id as usize] == NONE)
            .count() as u32;
    }
    fn issue(&mut self, page: u32) {
        self.ticket = self.ticket.wrapping_add(1);
        if self.ticket == 0 {
            self.generation = generation();
            self.ticket = 1;
        }
        let range = self.catalog().range(page).unwrap();
        let r = Request {
            generation: self.generation,
            ticket: self.ticket,
            page,
            offset: range.start as u32,
            length: PAGE_BYTES as u32,
        };
        self.pending.insert(page, r);
        self.outgoing.push(r);
    }
    fn fault(&mut self, page: u32) {
        self.retry[page as usize] = self.tick.saturating_add(30);
        self.stats.total_faults += 1;
        self.events.faults += 1;
    }
    fn consumed(&mut self, n: usize) {
        let size = n.min(PAGE_BYTES) as u32;
        self.stats.total_read += u64::from(size);
        self.events.bytes_read += size;
    }

    /// Submit the union of visible UV footprints once per frame. Returns true
    /// when the host needs to publish the table after uploading dirty tiles.
    pub fn update(&mut self, demands: &[Demand]) -> bool {
        self.tick = self.tick.saturating_add(1);
        self.stats.requested = 0;
        self.stats.uploads = 0;
        let budget = self.effective_budget();
        if self
            .plan
            .update(self.asset.catalog(), demands, budget.slots)
        {
            self.reconcile();
        }
        for &id in &self.plan.exact {
            self.slots[self.resolved[id as usize] as usize].touched = self.tick;
        }
        // Completed replies wait for this point so many network completions
        // cannot burst past the physical page upload allowance.
        while self.stats.uploads < budget.uploads {
            let Some((id, data)) = self.ready.pop_first() else {
                break;
            };
            self.install(id, data);
        }
        let external = self.asset.is_external();
        #[cfg(feature = "stream_budget")]
        let ticket = self.range_bytes();
        #[cfg(not(feature = "stream_budget"))]
        let ticket = PAGE_BYTES as u32;
        let limit = budget.uploads.min(budget.transfer_bytes / ticket);
        for i in 0..self.plan.targets.len() {
            if self.stats.requested >= limit
                || (external && self.pending.len() + self.ready.len() >= budget.pending as usize)
            {
                break;
            }
            let page = self.plan.targets[i];
            if self.resident[page as usize] != NONE
                || self.retry[page as usize] > self.tick
                || self.pending.contains_key(&page)
                || self.ready.contains_key(&page)
            {
                continue;
            }
            self.stats.requested += 1;
            #[cfg(feature = "stream_budget")]
            if let Some(g) = self.stream.as_mut() {
                g.used += ticket;
            }
            self.stats.total_requests += 1;
            if external {
                self.issue(page);
            } else {
                match self.asset.read(page) {
                    Ok(bytes) => {
                        self.consumed(bytes.len());
                        self.install(page, bytes);
                    }
                    Err(n) => {
                        self.consumed(n);
                        self.fault(page);
                    }
                }
            }
        }
        if self.stats.uploads > 0 {
            self.rebuild();
        }
        self.coverage();
        let events = std::mem::take(&mut self.events);
        self.stats.evicted = events.evicted;
        self.stats.faults = events.faults;
        self.stats.canceled = events.canceled;
        self.stats.bytes_read = events.bytes_read;
        std::mem::take(&mut self.changed)
    }
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.outgoing)
    }
    pub fn pending(&self, r: Request) -> bool {
        self.pending.get(&r.page) == Some(&r)
    }
    fn remove(&mut self, r: Request) -> bool {
        if !self.pending(r) {
            return false;
        }
        self.pending.remove(&r.page);
        self.outgoing.retain(|x| *x != r);
        true
    }
    /// Verify the complete range before staging it. A duplicate, canceled or
    /// previous-generation transfer is ignored without validating its bytes.
    pub fn finish_request(&mut self, r: Request, payload: &[u8]) -> Result<bool, String> {
        if !self.remove(r) {
            return Ok(false);
        }
        self.consumed(payload.len());
        if let Err(e) = self.catalog().validate(r.page, payload) {
            self.fault(r.page);
            return Err(e);
        }
        self.ready.insert(r.page, payload.into());
        Ok(true)
    }
    pub fn fail_request(&mut self, r: Request) -> bool {
        if !self.remove(r) {
            return false;
        }
        self.fault(r.page);
        true
    }
    pub fn cancel_request(&mut self, r: Request) -> bool {
        if !self.remove(r) {
            return false;
        }
        self.events.canceled += 1;
        true
    }
}
