//! An exact key for reusing a previously accepted GPU page table.
//! The CPU still computes this frame's admissible cover and pins its pages.
use super::*;
use std::ops::Range;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "gpu")]
extern "C" {
    fn geometry_residency(views: *const u8, first: usize, count: usize) -> u32;
}

#[derive(Default)]
pub(super) struct Table {
    // The logical frontier identifies the complete ancestor closure. Record
    // order and physical handles too. A single eviction anywhere invalidates
    // the key, even if a terminal survived but an ancestor was replaced.
    leaves: Vec<[u32; 3]>,
    evictions: u64,
    error: u32,
}

fn leaf(d: &PageDraw) -> [u32; 3] {
    [d.logical, d.instance, d.geometry]
}

impl Table {
    pub(super) fn invalidate(&mut self) {
        self.leaves.clear();
    }
    pub(super) fn remember(&mut self, draws: &[PageDraw], evictions: u64, error: f32) {
        self.leaves.clear();
        if self.leaves.capacity() < draws.len() {
            self.leaves.reserve_exact(draws.len().next_power_of_two());
        }
        self.leaves.extend(draws.iter().map(leaf));
        self.evictions = evictions;
        self.error = error.to_bits();
    }
    fn matches(&self, draws: &[PageDraw], evictions: u64, error: f32) -> bool {
        !self.leaves.is_empty()
            && self.evictions == evictions
            && self.error == error.to_bits()
            && self.leaves.len() == draws.len()
            && self.leaves.iter().copied().eq(draws.iter().map(leaf))
    }
}

impl Plan {
    /// Update one contiguous dirty range. The instance stream and globals
    /// are uploaded normally, even when no placement data changed here.
    fn refit(
        &mut self,
        models: &BTreeMap<u32, Model>,
        work: &[Placement],
        first: u32,
        debug: bool,
    ) -> Option<Range<usize>> {
        if self.views.len() != work.len() {
            return None;
        }
        let (mut begin, mut end) = (work.len(), 0);
        for (i, (v, t)) in self.views.iter_mut().zip(work).enumerate() {
            if v.meta[1] != t.object || v.meta[2] != models.get(&t.slot)?.generation {
                return None;
            }
            let eye = t.eye.with(t.focal);
            let instance = first + i as u32;
            if v.eye_focal.map(f32::to_bits) != eye.map(f32::to_bits)
                || v.meta[0] != instance
                || v.meta[3] != debug as u32
            {
                v.eye_focal = eye;
                v.meta[0] = instance;
                v.meta[3] = debug as u32;
                begin = begin.min(i);
                end = i + 1;
            }
        }
        Some(begin.min(end)..end)
    }
}

#[cfg(target_arch = "wasm32")]
impl Cache {
    pub(super) fn reuse_jobs(&mut self, first: u32) -> bool {
        let p = &mut self.jobs;
        if !p
            .resident
            .matches(&self.draws, self.total_evictions, self.budget.error_px)
        {
            return false;
        }
        let Some(range) = p.refit(&self.models, &self.work, first, self.debug_clusters) else {
            return false;
        };
        // SAFETY: The import only copies this initialized, immutable range
        // synchronously. A rejected update retries the full stage this frame.
        unsafe {
            geometry_residency(
                p.views[range.clone()].as_ptr().cast(),
                range.start,
                range.len(),
            ) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtual_geometry::tests::{external, model, step};

    #[test]
    fn reuse_requires_identical_frontier_and_storage() {
        let bytes = model();
        let mut c = Cache::default();
        c.install(0, external(&bytes)).unwrap();
        step(&mut c, 3);
        let mut table = Table::default();
        assert!(!table.matches(&[], 0, 0.));
        table.remember(&c.draws, 0, 1.);
        assert!(table.matches(&c.draws, 0, 1.));
        assert!(!table.matches(&c.draws, 1, 1.));
        assert!(!table.matches(&c.draws, 0, 1.001));
        assert!(!table.matches(&c.draws[1..], 0, 1.));
        c.draws.swap(0, 1);
        assert!(!table.matches(&c.draws, 0, 1.));
        c.draws.swap(0, 1);
        c.draws[0].logical += 1;
        assert!(!table.matches(&c.draws, 0, 1.));
        c.draws[0].logical -= 1;
        c.draws[0].geometry += 1;
        assert!(!table.matches(&c.draws, 0, 1.));
        c.draws[0].geometry -= 1;
        table.invalidate();
        assert!(!table.matches(&c.draws, 0, 1.));
    }

    #[test]
    fn refit_only_changes_views_until_an_identity_changes() {
        let bytes = model();
        let mut c = Cache::default();
        c.install(0, external(&bytes)).unwrap();
        step(&mut c, 5);
        let mut p = Plan::default();
        assert!(p.build(&c.models, &c.work, &c.draws, 4, 0., false));
        assert_eq!(p.refit(&c.models, &c.work, 4, false), Some(0..0));
        c.work[3].focal += 1.;
        assert_eq!(p.refit(&c.models, &c.work, 4, false), Some(3..4));
        c.work[1].eye.x += 1.;
        c.work[4].eye.z += 1.;
        assert_eq!(p.refit(&c.models, &c.work, 4, false), Some(1..5));
        assert_eq!(p.refit(&c.models, &c.work, 7, false), Some(0..5));
        assert_eq!(p.refit(&c.models, &c.work, 7, true), Some(0..5));
        assert_eq!(p.refit(&c.models, &c.work, 7, true), Some(0..0));
        c.work.swap(2, 3);
        assert_eq!(p.refit(&c.models, &c.work, 7, true), None);
        c.work.swap(2, 3);
        c.install(0, external(&bytes)).unwrap();
        assert_eq!(p.refit(&c.models, &c.work, 7, true), None);
    }
}
