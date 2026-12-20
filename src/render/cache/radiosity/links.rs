//! Reuse fixed diffuse visibility and MIS weights between lighting edits.
//! First trace at most one slice. Once every row is valid, replay whole
//! iterations only. No step samples the atlas that it writes.
use super::{gpu, Batch, Engine, Solver, CARDS_PER_ROW, FIRST, PASS, SECOND};
use crate::render::cache::Lighting;

const MAX_BYTES: u32 = 128 << 20;
const MAX_LOOKUPS: u32 = 524_288 * 20 * 4;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Mode {
    #[default]
    Off,
    Idle,
    MemoryLimit,
    LookupLimit,
    DynamicHit,
    Unsupported,
    Recording,
    Ready,
}

#[derive(Default, Debug, Clone, Copy)]
pub(in crate::render::cache) struct Planner {
    limit: u32,
    budget: u32,
    required: u32,
    allocated: u32,
    built: u32,
    generation: u32,
    iterations: u32,
    lookups: u32,
    mode: Mode,
    dynamic: bool,
    invalid: bool,
    #[cfg(feature = "card_guides")]
    proposal: [f32; 3],
}

#[derive(Default, Debug)]
pub(in crate::render) struct Work {
    rays: u32,
    start: u32,
    count: u32,
    rows: u32,
    from: u32,
    to: u32,
}

impl Work {
    pub(in crate::render) fn submit(&self) -> u32 {
        // Program 23 continues to use x/y/z for source and viewport.
        // Negative w records a slice. Positive w identifies the iterate.
        if self.count > 0 {
            // Arming links on a settled room must not erase the currently
            // displayed solution while visibility is recorded.
            let input = FIRST + self.from % 2;
            gpu::pass(
                PASS,
                FIRST + SECOND - input,
                gpu::PRESERVE,
                [
                    input as f32,
                    self.start as f32,
                    self.count as f32,
                    -(self.rays as f32),
                ],
            );
        }
        for previous in self.from..self.to {
            let input = FIRST + previous % 2;
            gpu::pass(
                PASS,
                FIRST + SECOND - input,
                0,
                [input as f32, 0., self.rows as f32, (previous + 1) as f32],
            );
        }
        self.to - self.from + u32::from(self.count > 0)
    }
}

// Desktop and WebGL must always keep the ordinary solver.
fn reserve(bytes: u32) -> bool {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        gpu::transport_links(bytes) != 0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        bytes == 0 || cfg!(test)
    }
}

impl Planner {
    pub(super) fn enabled(&self) -> bool {
        self.limit > 0
    }

    pub(super) fn idle(&mut self) {
        self.iterations = 0;
        self.lookups = 0;
    }

    pub(in crate::render::cache) fn suspend(&mut self) {
        if self.allocated != 0 {
            reserve(0);
        }
        *self = Self {
            limit: self.limit,
            budget: self.budget,
            generation: self.generation,
            mode: if self.limit == 0 {
                Mode::Off
            } else {
                Mode::Idle
            },
            ..Self::default()
        };
    }

    pub(in crate::render::cache) fn observe(
        &mut self,
        _lights: &Lighting,
        moved: bool,
        dynamic: bool,
    ) {
        self.dynamic = dynamic;
        self.invalid = moved;
        #[cfg(feature = "card_guides")]
        {
            // These are the only lighting inputs to the proposal distribution.
            // Static guide geometry itself is replaced on every new capture.
            let s = _lights.sun;
            let proposal = [s.emission, s.direction[3], s.color[3]];
            self.invalid |= self.proposal != proposal;
            self.proposal = proposal;
        }
    }

    fn eligible(&mut self, rows: u32, rays: u32) -> bool {
        let samples = rows * CARDS_PER_ROW * rays;
        // Two vec2u records for reflectance and count, one per potential hit.
        self.required = 8 * rows * CARDS_PER_ROW * (rays + 2);
        let mode = if self.dynamic {
            Mode::DynamicHit
        } else if self.required > self.limit {
            Mode::MemoryLimit
        } else if samples > self.budget {
            Mode::LookupLimit
        } else if self.required != self.allocated && !reserve(self.required) {
            Mode::Unsupported
        } else {
            if self.required != self.allocated || self.invalid {
                self.built = 0;
            }
            self.allocated = self.required;
            self.invalid = false;
            return true;
        };
        if self.allocated > 0 {
            reserve(0);
        }
        self.allocated = 0;
        self.built = 0;
        self.mode = mode;
        false
    }
}

impl Solver {
    pub(super) fn linked_batch(&mut self) -> Option<Batch> {
        let s = &mut self.stats;
        let l = &mut self.links;
        let rays = s.rays_per_card;
        let rows = s.rows;
        if !l.eligible(rows, rays) {
            return None;
        }
        let start = l.built;
        let count = (rows - start).min(s.budget / (CARDS_PER_ROW * rays));
        if start == 0 {
            l.generation = l.generation.saturating_add(1);
            self.cursor = 0;
        }
        l.built += count;
        let from = self.complete;
        if l.built == rows {
            l.mode = Mode::Ready;
            let cost = rows * CARDS_PER_ROW * rays;
            l.iterations = (s.bounces - from).min(l.budget / cost);
            l.lookups = l.iterations * cost;
            self.complete += l.iterations;
        } else {
            l.mode = Mode::Recording;
        }
        let changed = s.visible != self.complete;
        s.visible = self.complete;
        s.written = count;
        s.passes = s.passes.saturating_add(l.iterations + u32::from(count > 0));
        Some(Batch {
            changed,
            read: FIRST + self.complete % 2,
            links: Work {
                rays,
                start,
                count,
                rows,
                from,
                to: self.complete,
            },
            ..Batch::default()
        })
    }
}

impl Engine {
    /// Cap WebGPU diffuse link storage and per-frame replay work. Zero for
    /// both limits disables links. The ray budget still controls recording.
    pub fn set_transport_links(&mut self, bytes: u32, lookups: u32) -> Result<(), &'static str> {
        if bytes > MAX_BYTES || lookups > MAX_LOOKUPS || (bytes == 0) != (lookups == 0) {
            return Err("Invalid transport link limits");
        }
        let s = &mut self.renderer.cache.solver;
        if (s.links.limit, s.links.budget) != (bytes, lookups) {
            s.links.idle();
            s.links.limit = bytes;
            s.links.budget = lookups;
            if bytes == 0 || bytes < s.links.allocated {
                s.links.suspend();
            } else if s.links.mode == Mode::Off {
                s.links.mode = Mode::Idle;
            }
        }
        Ok(())
    }

    /// Byte ceiling, lookup ceiling, required bytes, allocated bytes, recorded
    /// rows, generation, iterations and lookups this frame, status, readiness.
    pub fn transport_link_stats(&self) -> [u32; 10] {
        let l = self.renderer.cache.solver.links;
        [
            l.limit,
            l.budget,
            l.required,
            l.allocated,
            l.built,
            l.generation,
            l.iterations,
            l.lookups,
            l.mode as u32,
            u32::from(l.mode == Mode::Ready),
        ]
    }
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests {
    use super::*;

    fn setup() -> Solver {
        let mut solver = Solver::default();
        solver.configure(4, 16_384).unwrap();
        solver.links.limit = MAX_BYTES;
        solver.links.budget = MAX_LOOKUPS;
        solver
    }

    #[test]
    fn whole_rows_and_bounded_iterations_across_all_quality_levels() {
        for quality in 1..=3 {
            for cards in [1u32, 512, 513, 127_294, 524_288] {
                let mut s = setup();
                let rows = cards.div_ceil(CARDS_PER_ROW);
                let mut first = 0;
                for _ in 0..rows {
                    s.idle();
                    let j = s.update(cards, quality, true);
                    let w = j.links;
                    assert_eq!(w.start, first);
                    assert!(w.count > 0 && w.count * CARDS_PER_ROW * w.rays <= s.stats.budget);
                    first += w.count;
                    assert_eq!(s.links.allocated, 8 * rows * CARDS_PER_ROW * (w.rays + 2));
                    if first == rows {
                        assert_eq!((w.from, w.to, j.read), (0, 4, FIRST));
                        break;
                    }
                    assert_eq!((s.stats.visible, w.to, s.links.lookups), (0, 0, 0));
                }
                assert_eq!((first, s.stats.visible, s.links.generation), (rows, 4, 1));
                s.idle();
                let steady = s.update(cards, quality, false);
                assert_eq!(steady.links.submit(), 0);
                s.idle();
                s.links.budget = rows * CARDS_PER_ROW * s.stats.rays_per_card;
                for (moved, visible) in [(true, 1), (true, 1), (false, 2), (false, 3), (false, 4)] {
                    let j = s.update(cards, quality, moved);
                    assert_eq!((j.links.from, j.links.to), (visible - 1, visible));
                    assert_eq!(j.read, FIRST + visible % 2);
                    assert_eq!(s.links.lookups, s.links.budget);
                    assert_eq!(s.links.generation, 1);
                }
            }
        }
    }

    #[test]
    fn partial_geometry_is_never_replayed_after_a_change() {
        let mut s = setup();
        let mut lights = Lighting::default();
        s.links.observe(&lights, false, false);
        assert_eq!(s.update(4096, 3, true).links.count, 1);
        lights.lamps[0].pos_radius[0] = 1.;
        s.links.observe(&lights, false, false);
        assert_eq!(s.update(4096, 3, true).links.start, 1);
        lights.sun.emission = 0.5;
        s.links.observe(&lights, false, false);
        let same = u32::from(!cfg!(feature = "card_guides"));
        assert_eq!(s.update(4096, 3, true).links.start, 2 * same);
        s.links.observe(&lights, true, false);
        assert_eq!(s.update(4096, 3, true).links.start, 0);
        s.links.observe(&lights, true, true);
        assert_eq!(s.update(4096, 3, true).links.submit(), 0);
        assert_eq!((s.links.allocated, s.links.mode), (0, Mode::DynamicHit));
        s.links.observe(&lights, true, false);
        assert_eq!(s.update(4096, 3, true).links.start, 0);
        assert_eq!(s.update(4096, 2, false).links.start, 0);
        s.links.budget = 4096 * 12 - 1;
        s.update(4096, 2, false);
        assert_eq!((s.links.allocated, s.links.mode), (0, Mode::LookupLimit));
        s.links.limit = 4096 * 8 * 14 - 1;
        s.links.budget = 4096 * 12;
        s.update(4096, 2, false);
        assert_eq!((s.links.allocated, s.links.mode), (0, Mode::MemoryLimit));
        s.links.limit += 1;
        assert_eq!(s.update(4096, 2, false).links.start, 0);
        s.configure(0, 16_384).unwrap();
        assert_eq!(s.links.allocated, 0);
    }
}
