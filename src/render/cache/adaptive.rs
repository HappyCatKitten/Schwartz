//! Bound the number of extra screen probes, even under dense foliage.
//! A column of side probes covers every row. The last column can be partial.
use super::{gpu, Engine, HISTORY, RAW};

#[derive(Default, Clone, Copy)]
pub(super) struct Planner {
    budget: u32,
    capacity: u32,
    columns: u32,
    rays: u32,
    bytes: u32,
}

impl Planner {
    pub(super) fn detached(&self) -> Self {
        Self {
            budget: self.budget,
            ..Self::default()
        }
    }

    pub(super) fn idle(&mut self) {
        if self.columns > 0 {
            for id in RAW..=HISTORY + 1 {
                gpu::target(id, 1, 1, gpu::COLOR);
            }
            *self = self.detached();
        }
    }

    pub(super) fn layout(
        &mut self,
        [w, h]: [u32; 2],
        resized: bool,
        quality: u32,
        short_sequence: bool,
    ) -> [f32; 4] {
        let count = self.budget.min(w * h);
        let columns = count.div_ceil(h.max(1));
        if resized || columns != self.columns {
            gpu::target(RAW, w + columns, h, gpu::COLOR);
            // Each history stores an extra location and normal alongside
            // the filtered light. Both halves reproject independently.
            for id in HISTORY..=HISTORY + 1 {
                gpu::target(id, w + 2 * columns, h, gpu::COLOR);
            }
        }
        self.columns = columns;
        self.capacity = count;
        self.rays = count * [0, 4, 6, 8][quality as usize] * if short_sequence { 1 } else { 2 };
        self.bytes = columns * h * 5 * 8;
        [w as f32, columns as f32, count as f32, h as f32]
    }
}

impl Engine {
    /// Set a ceiling for extra probes per frame. Zero restores the standard grid.
    pub fn set_adaptive_probes(&mut self, budget: u32) -> Result<(), &'static str> {
        if budget > 262_144 {
            return Err("Adaptive probe limit exceeds 262144");
        }
        let cache = &mut self.renderer.cache;
        if cache.adaptive.budget != budget {
            cache.adaptive.budget = budget;
            cache.phase = 0;
            self.renderer.reset = true;
        }
        Ok(())
    }

    /// Maximum extra probes and rays this frame, then added RGBA16F bytes.
    /// No synchronous GPU readback is required to obtain these limits.
    pub fn adaptive_probe_stats(&self) -> [u32; 3] {
        let p = self.renderer.cache.adaptive;
        [p.capacity, p.rays, p.bytes]
    }
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests {
    use super::*;
    #[test]
    fn compact_partial_columns_and_cut_budget() {
        let mut p = Planner {
            budget: 240,
            ..Planner::default()
        };
        assert_eq!(p.layout([100, 61], true, 2, false), [100., 4., 240., 61.]);
        assert_eq!(p.bytes, 4 * 61 * 40);
        assert_eq!(p.rays, 240 * 12);
        p.layout([100, 61], false, 2, true);
        assert_eq!(p.rays, 240 * 6);
        p.layout([3, 5], true, 3, true);
        assert_eq!(p.capacity, 15);
        assert_eq!(p.bytes, 15 * 40);
        p.idle();
        assert_eq!((p.capacity, p.bytes, p.rays), (0, 0, 0));
        assert_eq!(p.budget, 240);
    }

    #[test]
    fn disabled_never_expands_the_grid() {
        let mut p = Planner::default();
        p.layout([240, 135], true, 3, true);
        assert_eq!((p.capacity, p.bytes, p.rays), (0, 0, 0));
    }
}
