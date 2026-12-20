//! Bind the policy to actual cache capacities and per-frame admission paths.
use super::Engine;
use crate::stream_budget::*;

#[cfg(feature = "partition")]
fn cells(d: &mut Demand, stream: &crate::partition::Stream) {
    let b = stream.budget();
    d.cpu[CELLS] = stream.catalog().directory_bytes as u32;
    d.detail_cpu[CELLS] = b.bytes;
    d.work[CELLS] = b.requests;
    d.transfer[CELLS] = b.transfer_bytes;
    d.outstanding[CELLS] = stream.pending_bytes();
}
#[cfg(feature = "texture_stream")]
fn tiles(d: &mut Demand, cache: &crate::texture_stream::Cache) {
    let b = cache.budget();
    let table = cache.page_table().len() as u32;
    d.tile_slots = b.slots.min(cache.catalog().pages);
    d.tile_pending = b.pending;
    d.tile_cpu = cache.cpu_page_bytes();
    d.tile_gpu = cache.gpu_page_bytes();
    d.cpu[TILES] = cache.catalog().directory_bytes as u32 + table + d.tile_cpu;
    d.gpu[TILES] = table + d.tile_gpu;
    let pack = if d.tile_slots > 512 {
        4
    } else if d.tile_slots > 256 {
        2
    } else {
        1
    };
    d.detail_cpu[TILES] = (d.tile_slots - 1 + b.pending) * d.tile_cpu;
    d.detail_gpu[TILES] = (d.tile_slots.next_multiple_of(pack) - 1) * d.tile_gpu;
    d.work[TILES] = b.uploads;
    d.transfer[TILES] = b.transfer_bytes;
    d.outstanding[TILES] = cache.stats().pending * cache.range_bytes();
}

impl Engine {
    fn stream_demand(&self) -> Demand {
        #[allow(unused_mut)]
        let mut d = Demand::default();
        #[cfg(feature = "partition")]
        if let Some(world) = self.partition() {
            cells(&mut d, world);
        }
        #[cfg(feature = "virtual_geometry")]
        self.renderer
            .visibility
            .virtual_geometry
            .stream_demand(&mut d, None);
        #[cfg(feature = "texture_stream")]
        if let Some(cache) = self.texture() {
            tiles(&mut d, cache);
        }
        #[cfg(feature = "radiance")]
        {
            // Reserve the complete atlas even when updates are deferred or
            // the field is temporarily empty.
            d.cpu[LIGHTING] = crate::radiance::ATLAS_BYTES as u32;
            d.gpu[LIGHTING] = d.cpu[LIGHTING];
            d.work[LIGHTING] = u32::from(self.renderer.radiance.enabled);
        }
        #[cfg(feature = "shadow_pages")]
        {
            d.cpu[SHADOWS] = std::mem::size_of::<crate::shadow_pages::PageTable>() as u32;
            d.shadow_bytes =
                std::array::from_fn(|q| crate::shadow_pages::atlas_size(q as u32).pow(2) * 4);
            d.gpu[SHADOWS] = d.shadow_bytes[0];
            let q = self.options.quality.min(3) as usize;
            d.detail_gpu[SHADOWS] = d.shadow_bytes[q] - d.shadow_bytes[0];
            d.work[SHADOWS] = if self.renderer.pages_enabled {
                q as u32 + 1
            } else {
                0
            };
        }
        d
    }

    /// A failed configuration leaves quotas, coarse assets and pending reads
    /// unchanged. Pass None to return to the independent per-client budgets.
    pub fn set_stream_budget(&mut self, budget: Option<Budget>) -> Result<(), &'static str> {
        let plan = budget
            .map(|b| b.reserve(self.stream_demand()))
            .transpose()?;
        self.streaming = Pool::default();
        self.streaming.budget = budget;
        self.install_grants(plan);
        Ok(())
    }
    pub fn stream_budget(&self) -> Option<Budget> {
        self.streaming.budget
    }
    pub fn stream_stats(&self) -> Stats {
        self.streaming.stats
    }

    #[cfg(feature = "partition")]
    pub(super) fn check_partition_mount(
        &self,
        stream: &crate::partition::Stream,
    ) -> Result<(), String> {
        if let Some(b) = self.streaming.budget {
            let mut d = self.stream_demand();
            cells(&mut d, stream);
            b.reserve(d)?;
        }
        Ok(())
    }
    #[cfg(feature = "texture_stream")]
    pub(crate) fn check_texture_mount(
        &self,
        cache: &crate::texture_stream::Cache,
    ) -> Result<(), String> {
        if let Some(b) = self.streaming.budget {
            let mut d = self.stream_demand();
            tiles(&mut d, cache);
            b.reserve(d)?;
        }
        Ok(())
    }
    #[cfg(feature = "virtual_geometry")]
    pub(super) fn check_geometry_mount(
        &self,
        slot: u32,
        asset: &crate::virtual_geometry::Asset,
    ) -> Result<(), String> {
        if let Some(b) = self.streaming.budget {
            let mut d = self.stream_demand();
            self.renderer
                .visibility
                .virtual_geometry
                .stream_demand(&mut d, Some((slot, asset)));
            b.reserve(d)?;
        }
        Ok(())
    }

    #[cfg(any(
        feature = "partition",
        feature = "texture_stream",
        feature = "virtual_geometry"
    ))]
    pub(crate) fn resize_streams(&mut self) {
        if let Some(b) = self.streaming.budget {
            // Checked against the candidate catalog before replacing the old
            // asset. A resize changes capacities without earning more tickets.
            let p = b.reserve(self.stream_demand()).expect("validated mount");
            self.install_grants(Some(p));
        }
    }

    fn install_grants(&mut self, plan: Option<Plan>) {
        #[cfg(feature = "partition")]
        if let Some(world) = self.partition_mut() {
            world.grant(plan.map(|p| p.grants[CELLS]));
        }
        #[cfg(feature = "virtual_geometry")]
        self.renderer
            .visibility
            .virtual_geometry
            .grant(plan.map(|p| p.grants[GEOMETRY]));
        #[cfg(feature = "texture_stream")]
        if let Some(cache) = self.texture_mut() {
            cache.grant(plan.map(|p| p.grants[TILES]));
        }
        #[cfg(feature = "radiance")]
        {
            self.renderer.radiance.defer = plan.is_some_and(|p| p.grants[LIGHTING].work == 0);
        }
        #[cfg(feature = "shadow_pages")]
        self.renderer
            .page_limits(plan.map(|p| (p.shadow_quality, p.grants[SHADOWS].work)));
        let _ = plan;
    }
    pub(super) fn begin_streams(&mut self) {
        if self.streaming.budget.is_some() {
            let p = self.streaming.grant(self.stream_demand());
            self.install_grants(p);
        }
    }
    pub(super) fn finish_streams(&mut self) {
        if self.streaming.budget.is_none() {
            return;
        }
        let d = self.stream_demand();
        #[allow(unused_mut)]
        let mut u = Usage {
            cpu: d.cpu,
            gpu: d.gpu,
            pending: d.outstanding,
            ..Usage::default()
        };
        #[cfg(feature = "partition")]
        if let Some(world) = self.partition() {
            let s = world.stats();
            u.cpu[CELLS] += s.bytes;
            u.work[CELLS] = s.requested;
            u.transfer[CELLS] = world.stream.map_or(0, |g| g.used);
        }
        #[cfg(feature = "virtual_geometry")]
        {
            let c = &self.renderer.visibility.virtual_geometry;
            u.gpu[GEOMETRY] = c.stats().gpu_bytes;
            if let Some(g) = c.stream {
                u.transfer[GEOMETRY] = g.used;
                u.work[GEOMETRY] = g.issued;
            }
        }
        #[cfg(feature = "texture_stream")]
        if let Some(c) = self.texture() {
            let s = c.stats();
            u.cpu[TILES] += (s.resident - 1 + s.ready) * d.tile_cpu;
            u.gpu[TILES] = self.streaming.stats.admitted.gpu[TILES];
            u.work[TILES] = s.uploads.max(s.requested);
            u.transfer[TILES] = c.stream.map_or(0, |g| g.used);
        }
        #[cfg(feature = "radiance")]
        {
            let s = self.renderer.radiance.stats;
            u.work[LIGHTING] = u32::from(s.updated);
        }
        #[cfg(feature = "shadow_pages")]
        {
            u.gpu[SHADOWS] = self.streaming.stats.admitted.gpu[SHADOWS];
            u.work[SHADOWS] = self.renderer.pages.stats.drawn;
        }
        self.streaming.record(u);
    }
}
