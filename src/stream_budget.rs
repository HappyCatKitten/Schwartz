//! Joint admission for streamed payloads. Pinned data is charged before
//! optional detail. Byte limits apply to cache payloads and physical atlases,
//! not to the heap allocator, encoded source files or general frame targets.

pub const CELLS: usize = 0;
pub const GEOMETRY: usize = 1;
pub const TILES: usize = 2;
pub const LIGHTING: usize = 3;
pub const SHADOWS: usize = 4;
pub const CLIENTS: usize = 5;
pub type Shares = [u32; CLIENTS];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Budget {
    /// Stream directories, decoded cells, cached tiles, live lighting data
    /// and a reservation for all outstanding encoded ticket payloads.
    pub cpu_bytes: u32,
    /// Mesh pages, physical tile array, page table, light and shadow atlases.
    pub gpu_bytes: u32,
    /// Hard ceiling for outstanding encoded detail ranges and new bytes per tick.
    pub network_bytes: u32,
    /// Weighted admission slots per tick. See docs/stream_budget.md.
    pub work: u32,
    pub priorities: Shares,
}

impl Budget {
    pub const CONSTRAINED: Self = Self {
        cpu_bytes: 3 << 20,
        gpu_bytes: 6 << 20,
        network_bytes: 192 << 10,
        work: 3,
        priorities: [5, 3, 5, 2, 2],
    };
    pub const BALANCED: Self = Self {
        cpu_bytes: 12 << 20,
        gpu_bytes: 28 << 20,
        network_bytes: 1 << 20,
        work: 12,
        priorities: [5, 5, 4, 3, 3],
    };
    pub const QUALITY: Self = Self {
        cpu_bytes: 32 << 20,
        gpu_bytes: 96 << 20,
        network_bytes: 4 << 20,
        work: 48,
        priorities: [6, 8, 6, 4, 5],
    };
    pub fn validate(self) -> Result<(), &'static str> {
        if self.cpu_bytes == 0
            || self.gpu_bytes == 0
            || self.network_bytes > self.cpu_bytes
            || !(1..=512).contains(&self.work)
            || !self.priorities.iter().all(|n| (1..=256).contains(n))
        {
            return Err("Invalid shared streaming budget");
        }
        Ok(())
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self::BALANCED
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub cpu: Shares,
    pub gpu: Shares,
    pub work: Shares,
    pub transfer: Shares,
    pub pending: Shares,
}
impl Usage {
    pub fn cpu_bytes(self) -> u32 {
        self.cpu.iter().sum::<u32>() + self.pending.iter().sum::<u32>()
    }
    pub fn gpu_bytes(self) -> u32 {
        self.gpu.iter().sum()
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub frames: u64,
    pub usage: Usage,
    pub admitted: Usage,
    pub pinned_cpu: Shares,
    pub pinned_gpu: Shares,
    pub peak_cpu: u32,
    pub peak_gpu: u32,
    pub peak_pending: u32,
    pub peak_transfer: u32,
    pub peak_work: u32,
    pub deferred: Shares,
    pub shadow_quality: u32,
    pub tile_slots: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Grant {
    pub resident: u32,
    pub pending: u32,
    pub work: u32,
    pub network: u32,
    #[cfg(any(
        feature = "partition",
        feature = "texture_stream",
        feature = "virtual_geometry"
    ))]
    pub used: u32,
    #[cfg(feature = "virtual_geometry")]
    pub issued: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Demand {
    /// Fixed charge including coarse assets, followed by optional payloads.
    pub cpu: Shares,
    pub gpu: Shares,
    pub detail_cpu: Shares,
    pub detail_gpu: Shares,
    pub work: Shares,
    pub transfer: Shares,
    pub outstanding: Shares,
    pub tile_cpu: u32,
    pub tile_gpu: u32,
    pub tile_slots: u32,
    pub tile_pending: u32,
    pub shadow_bytes: [u32; 4],
}

#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct Plan {
    pub grants: [Grant; CLIENTS],
    pub reserved: Usage,
    pub shadow_quality: u32,
}

fn headroom(limit: u32, costs: Shares) -> Option<u32> {
    costs.into_iter().try_fold(limit, u32::checked_sub)
}

// Integer weighted water filling. Remove clients whose need is met, then
// redistribute their unused share. The last round loses at most four bytes.
fn split(mut total: u32, demand: Shares, weights: Shares) -> Shares {
    let mut allocation = [0; CLIENTS];
    loop {
        let weight: u64 = (0..CLIENTS)
            .filter(|&i| allocation[i] < demand[i])
            .map(|i| u64::from(weights[i]))
            .sum();
        if total == 0 || weight == 0 {
            return allocation;
        }
        let previous = total;
        let mut capped = false;
        for i in 0..CLIENTS {
            if allocation[i] == demand[i] {
                continue;
            }
            let amount = (u64::from(weights[i]) * u64::from(previous) / weight) as u32;
            let share = amount.min(demand[i] - allocation[i]);
            allocation[i] += share;
            total -= share;
            capped |= amount > share;
        }
        if !capped || previous == total {
            return allocation;
        }
    }
}

impl Budget {
    pub(crate) fn reserve(self, d: Demand) -> Result<Plan, &'static str> {
        self.validate()?;
        let cpu = headroom(self.cpu_bytes, d.cpu)
            .and_then(|n| n.checked_sub(self.network_bytes))
            .ok_or("CPU budget cannot pin the coarse data and transfer window")?;
        let gpu = headroom(self.gpu_bytes, d.gpu)
            .ok_or("GPU budget cannot pin the coarse data and atlases")?;
        if headroom(self.network_bytes, d.outstanding).is_none() {
            return Err("Pending detail exceeds the new network ceiling");
        }
        let mut p = Plan::default();
        p.reserved.cpu = d.cpu;
        p.reserved.gpu = d.gpu;
        let cpu_extra = split(cpu, d.detail_cpu, self.priorities);
        let mut need = d.detail_gpu;
        let cpu_room = cpu_extra[TILES].checked_div(d.tile_cpu);
        if let Some(room) = cpu_room {
            need[TILES] = need[TILES].min(room.saturating_mul(d.tile_gpu));
        }
        let gpu_extra = split(gpu, need, self.priorities);
        // Keep the entire physical array in the envelope, including unused
        // slots in the last array layer for the >256 and >512 layouts.
        if let (Some(room), Some(extra)) = (cpu_room, gpu_extra[TILES].checked_div(d.tile_gpu)) {
            let capacity = 1 + extra;
            let pending = d
                .tile_pending
                .min(room.div_ceil(4))
                .min(capacity.saturating_sub(1));
            let mut slots = d.tile_slots.min(capacity).min(1 + room - pending);
            let pack = if slots > 512 {
                4
            } else if slots > 256 {
                2
            } else {
                1
            };
            if slots.next_multiple_of(pack) > capacity {
                slots = capacity / pack * pack;
            }
            let tiles = &mut p.grants[TILES];
            tiles.resident = slots;
            tiles.pending = pending;
            p.reserved.cpu[TILES] += (slots - 1 + pending) * d.tile_cpu;
            p.reserved.gpu[TILES] += (slots.next_multiple_of(pack) - 1) * d.tile_gpu;
        }
        if d.gpu[SHADOWS] > 0 {
            let allowance = d.gpu[SHADOWS] + gpu_extra[SHADOWS];
            let quality = d
                .shadow_bytes
                .iter()
                .rposition(|&n| n <= allowance)
                .unwrap_or(0);
            p.reserved.gpu[SHADOWS] = d.shadow_bytes[quality];
            p.shadow_quality = quality as u32;
        }
        // Reclaim fractional pages and shadow tier slack for cells and meshes.
        let free_cpu = headroom(self.cpu_bytes - self.network_bytes, p.reserved.cpu).unwrap();
        let free_gpu = headroom(self.gpu_bytes, p.reserved.gpu).unwrap();
        p.grants[CELLS].resident = d.detail_cpu[CELLS].min(free_cpu);
        p.grants[GEOMETRY].resident = d.gpu[GEOMETRY] + d.detail_gpu[GEOMETRY].min(free_gpu);
        p.reserved.cpu[CELLS] += p.grants[CELLS].resident;
        p.reserved.gpu[GEOMETRY] = p.grants[GEOMETRY].resident;
        Ok(p)
    }
}

/// Smooth weighted round-robin gives even a one-slot frame eventual progress.
/// Saturated clients stop earning credits until they have capacity again.
#[derive(Clone, Copy, Default)]
struct Fair([i64; CLIENTS]);
impl Fair {
    fn next(&mut self, weights: Shares, mut eligible: impl FnMut(usize) -> bool) -> Option<usize> {
        let mut total = 0;
        let mut best = None;
        for (i, &priority) in weights.iter().enumerate() {
            if !eligible(i) {
                continue;
            }
            self.0[i] += i64::from(priority);
            total += i64::from(priority);
            if best.is_none_or(|j| self.0[i] > self.0[j]) {
                best = Some(i);
            }
        }
        if let Some(i) = best {
            self.0[i] -= total;
        }
        best
    }
}

#[derive(Default)]
pub(crate) struct Pool {
    pub budget: Option<Budget>,
    pub stats: Stats,
    pub advanced: bool,
    jobs: Fair,
    ranges: Fair,
}
impl Pool {
    pub fn grant(&mut self, d: Demand) -> Option<Plan> {
        let b = self.budget?;
        let mut p = b
            .reserve(d)
            .expect("Mounted stream roots must fit the accepted budget");
        for _ in 0..b.work {
            let Some(i) = self
                .jobs
                .next(b.priorities, |i| p.grants[i].work < d.work[i])
            else {
                break;
            };
            p.grants[i].work += 1;
        }
        let mut remaining = headroom(b.network_bytes, d.outstanding).unwrap();
        // Allocate whole ranges in priority order. A large page can use the
        // full window when its turn arrives, avoiding permanently undersized
        // fractional quotas. Unused capacity passes to the next client.
        while remaining > 0 {
            let Some(i) = self.ranges.next(b.priorities, |i| {
                d.transfer[i] > 0 && p.grants[i].work > 0 && p.grants[i].network == 0
            }) else {
                break;
            };
            p.grants[i].network = remaining.min(d.transfer[i]);
            remaining -= p.grants[i].network;
        }
        for i in 0..CLIENTS {
            p.reserved.work[i] = p.grants[i].work;
            p.reserved.transfer[i] = p.grants[i].network;
            if d.work[i] > 0
                && (p.grants[i].work == 0 || (d.transfer[i] > 0 && p.grants[i].network == 0))
            {
                self.stats.deferred[i] = self.stats.deferred[i].saturating_add(1);
            }
        }
        self.stats.admitted = p.reserved;
        self.stats.pinned_cpu = d.cpu;
        self.stats.pinned_gpu = d.gpu;
        self.stats.shadow_quality = p.shadow_quality;
        self.stats.tile_slots = p.grants[TILES].resident;
        self.advanced = true;
        Some(p)
    }
    pub fn record(&mut self, usage: Usage) {
        let s = &mut self.stats;
        s.frames += 1;
        s.usage = usage;
        s.peak_cpu = s.peak_cpu.max(usage.cpu_bytes());
        s.peak_gpu = s.peak_gpu.max(usage.gpu_bytes());
        s.peak_transfer = s.peak_transfer.max(usage.transfer.iter().sum());
        s.peak_pending = s.peak_pending.max(usage.pending.iter().sum());
        s.peak_work = s.peak_work.max(usage.work.iter().sum());
        self.advanced = false;
    }
}

#[cfg(test)]
mod tests;
