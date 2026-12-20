//! A bounded diffuse interreflection solve over the projected world cards.
//! Each batch writes whole atlas rows. No reader sees a partially updated bounce.
use super::{gpu, Engine, CARDS_PER_ROW};

#[cfg(feature = "transport_links")]
mod links;

pub(in crate::render) const PASS: u32 = 23;
const FIRST: u32 = 59;
const SECOND: u32 = 60;
const DEFAULT_BUDGET: u32 = 196_608;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    /// Number of additional diffuse transfers requested on the captured surfaces.
    pub bounces: u32,
    /// Number of complete transfers visible to the screen and world rays this frame.
    pub visible: u32,
    pub rays_per_card: u32,
    pub budget: u32,
    pub rows: u32,
    pub written: u32,
    pub passes: u32,
    pub bytes: u32,
    pub active: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Solver {
    #[cfg(feature = "transport_links")]
    pub(super) links: links::Planner,
    stats: Stats,
    complete: u32,
    cursor: u32,
}

#[derive(Default, Debug)]
pub(in crate::render) struct Batch {
    #[cfg(feature = "transport_links")]
    pub links: links::Work,
    pub read: u32,
    pub write: u32,
    pub start: u32,
    pub rows: u32,
    pub changed: bool,
}

impl Solver {
    pub(super) fn status(&self) -> Stats {
        self.stats
    }

    pub(super) fn release() {
        for slot in [FIRST, SECOND] {
            gpu::target(slot, 1, 1, gpu::COLOR8);
        }
    }

    pub(super) fn detached(&self) -> Self {
        if self.stats.rows != 0 {
            Self::release();
        }
        Self {
            #[cfg(feature = "transport_links")]
            links: {
                let mut links = self.links;
                links.suspend();
                links
            },
            stats: Stats {
                bounces: self.stats.bounces,
                budget: self.stats.budget,
                ..Stats::default()
            },
            ..Self::default()
        }
    }

    fn configure(&mut self, bounces: u32, budget: u32) -> Result<bool, &'static str> {
        if bounces > 4 || !(16_384..=4_194_304).contains(&budget) {
            return Err("Invalid radiosity bounce count or ray budget");
        }
        let changed = self.stats.bounces != bounces;
        if changed {
            #[cfg(feature = "transport_links")]
            let links = self.links;
            *self = Self::default();
            #[cfg(feature = "transport_links")]
            {
                self.links = links;
                if bounces == 0 {
                    self.links.suspend();
                }
            }
            self.stats.bounces = bounces;
        }
        self.stats.budget = budget;
        Ok(changed)
    }

    pub(super) fn idle(&mut self) {
        #[cfg(feature = "transport_links")]
        self.links.idle();
        self.stats.written = 0;
        self.stats.active = false;
    }

    pub(super) fn update(&mut self, cards: u32, quality: u32, dirty: bool) -> Batch {
        let rows = self.stats.rows;
        let batch = self.schedule(cards, quality, dirty);
        if self.stats.rows != rows {
            for slot in [FIRST, SECOND] {
                gpu::target(slot, CARDS_PER_ROW, self.stats.rows, gpu::COLOR8);
            }
        }
        batch
    }

    // Keep the scheduling tests independent of the desktop GL context.
    fn schedule(&mut self, cards: u32, quality: u32, dirty: bool) -> Batch {
        let s = &mut self.stats;
        if s.bounces == 0 {
            return Batch {
                read: FIRST,
                ..Batch::default()
            };
        }
        let rows = cards.div_ceil(CARDS_PER_ROW);
        let rays = [0, 6, 12, 20][quality as usize];
        let allocated = s.rows != 0;
        if rows != s.rows {
            s.rows = rows;
            s.bytes = 8 * CARDS_PER_ROW * rows;
        }
        if dirty || rays != s.rays_per_card {
            self.complete = 0;
            self.cursor = 0;
        }
        s.rays_per_card = rays;
        s.active = true;
        s.written = 0;
        #[cfg(feature = "transport_links")]
        if self.links.enabled() {
            if let Some(job) = self.linked_batch() {
                return job;
            }
        }
        let s = &mut self.stats;
        let read = FIRST + self.complete % 2;
        let mut job = Batch {
            read,
            write: FIRST + SECOND - read,
            start: self.cursor,
            changed: s.visible != self.complete,
            ..Batch::default()
        };
        s.visible = self.complete;
        // A moving door can invalidate every patch. Wait for one quiet frame
        // before refreshing the indirect field. Direct lighting remains live.
        if self.complete == s.bounces || (dirty && allocated) {
            return job;
        }
        let capacity = s.budget / (CARDS_PER_ROW * rays);
        job.rows = capacity.min(rows - self.cursor);
        self.cursor += job.rows;
        s.passes = s.passes.saturating_add(1);
        s.written = job.rows;
        if self.cursor == rows {
            self.complete += 1;
            self.cursor = 0;
        }
        job
    }
}

impl Engine {
    /// Set additional world-space diffuse transfers (0..=4) and an upper
    /// bound on the number of hemisphere samples per frame. Zero disables it.
    pub fn set_radiosity(&mut self, bounces: u32, budget: Option<u32>) -> Result<(), &'static str> {
        if self
            .renderer
            .cache
            .solver
            .configure(bounces, budget.unwrap_or(DEFAULT_BUDGET))?
        {
            if bounces == 0 {
                Solver::release();
            }
            self.renderer.reset = true;
        }
        Ok(())
    }

    pub fn radiosity_stats(&self) -> Stats {
        self.renderer.cache.solver.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_intervals_and_no_feedback_loops() {
        let mut solver = Solver::default();
        for quality in 1..=3 {
            for budget in [16_384, DEFAULT_BUDGET, 4_194_304] {
                for cards in [1, 512, 513, 127_294, 197_171, 524_288] {
                    solver.configure(3, budget).unwrap();
                    let mut bounce = 0;
                    let mut row = 0;
                    for i in 0..4000 {
                        let j = solver.schedule(cards, quality, i == 0);
                        let s = solver.stats;
                        assert_eq!(s.visible, bounce);
                        assert_ne!(j.read, j.write);
                        assert_eq!(j.read, FIRST + bounce % 2);
                        assert!(j.rows * CARDS_PER_ROW * s.rays_per_card <= budget);
                        if bounce == 3 {
                            assert_eq!(j.rows, 0);
                            break;
                        }
                        assert_eq!(j.start, row);
                        row += j.rows;
                        if row == cards.div_ceil(CARDS_PER_ROW) {
                            bounce += 1;
                            row = 0;
                        }
                    }
                    assert_eq!(bounce, 3);
                    assert_eq!(solver.stats.bytes, cards.div_ceil(CARDS_PER_ROW) * 4096);
                    solver.configure(0, budget).unwrap();
                    assert_eq!(solver.stats.bytes, 0);
                }
            }
        }
    }
    #[test]
    fn moving_lights_discard_unpublished_work_and_stop_drawing() {
        let mut solver = Solver::default();
        solver.configure(2, 16_384).unwrap();
        assert_eq!(solver.schedule(1024, 3, true).rows, 1);
        assert_eq!(solver.schedule(1024, 3, false).start, 1);
        assert_eq!(solver.schedule(1024, 3, false).read, 60);
        let moved = solver.schedule(1024, 3, true);
        assert!(moved.changed);
        assert_eq!(solver.stats.visible, 0);
        let before = solver.stats;
        for _ in 0..32 {
            assert_eq!(solver.schedule(1024, 3, true).rows, 0);
        }
        assert_eq!(solver.stats, before);
        assert!(solver.configure(5, 16_384).is_err());
        assert!(solver.configure(1, 10_239).is_err());
        assert_eq!(solver.stats, before);
        assert_eq!(solver.schedule(1024, 3, false).start, 0);
        assert!(!solver.configure(2, DEFAULT_BUDGET).unwrap());
        assert_eq!(solver.schedule(1024, 3, false).start, 1);
        assert_eq!(solver.schedule(1024, 1, false).read, FIRST);
    }
}
