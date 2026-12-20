//! Optional depth feedback. GPU cells are relative to the table at capture
//! time. Retain the origin and camera for each in-flight frame and translate
//! the footprint by whole tiles before blending it with the frustum scores.
use super::{Camera, Frame, Grid, ShadowPages, GRID, TILE_M, WINDOW};
use crate::math::V3;

/// 256 pairs of u32. A count and a sum of encoded blend weights per tile.
pub const FEEDBACK_WORDS: usize = GRID * 2;
const MAX_AGE: usize = 6;
const MAX_AXIS: u32 = 512;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct FeedbackStats {
    /// True if the current plan actually incorporated depth information.
    pub active: bool,
    /// Number of frames since the primary pass sampled these receivers.
    pub age: u32,
    /// Receiver samples inside the fine shadow window, before filtering.
    pub samples: u32,
    /// Distinct cells touched by those samples, including misses.
    pub observed: u32,
    /// Samples without a physical page at the time of capture.
    pub missing: u32,
    /// Average fine shadow weight after the filter's edge and fade rules.
    pub coverage: f32,
}

#[derive(Clone, Copy)]
struct Stamp {
    tick: u64,
    origin: [i32; 2],
    #[cfg(feature = "stable_sun")]
    outer: Option<[i32; 2]>,
    eye: V3,
    direction: V3,
    fov: f32,
    size: [u32; 2],
}
impl Stamp {
    fn drift(&self, other: &Self) -> f32 {
        if self.size != other.size {
            return 2.;
        }
        let translation = (self.eye - other.eye).len() / (0.5 * TILE_M);
        let turn = (1. - self.direction.dot(other.direction)).max(0.) / 0.018;
        let zoom = (self.fov - other.fov).abs() / 1.5;
        translation.max(turn).max(zoom)
    }

    fn max_samples(&self) -> u32 {
        let [w, h] = self.size;
        let stride = w.max(h).div_ceil(MAX_AXIS).max(1);
        w.div_ceil(stride) * h.div_ceil(stride)
    }
}

struct Sample {
    stamp: Stamp,
    counts: [u32; GRID],
    stats: FeedbackStats,
}
#[derive(Default)]
pub(super) struct Feedback {
    enabled: bool,
    history: [Option<Stamp>; MAX_AGE],
    sample: Option<Sample>,
    stats: FeedbackStats,
}

impl ShadowPages {
    /// Keep the camera predictor as the sole source of demand until enabled
    /// and a compatible measurement arrives. Existing physical pages survive.
    pub fn set_feedback(&mut self, enabled: bool) {
        if self.feedback.enabled != enabled {
            self.feedback.discard();
            self.feedback.enabled = enabled;
        }
    }

    pub fn feedback_stats(&self) -> FeedbackStats {
        self.feedback.stats
    }

    /// Submit a completed histogram just before planning. An age of one
    /// refers to the previous frame. Reject old, reordered and malformed
    /// packets before touching the most recent usable observation.
    pub fn receive_feedback(&mut self, age: u32, words: &[u32]) -> bool {
        let state = &mut self.feedback;
        if !state.enabled || words.len() != FEEDBACK_WORDS || !(1..=MAX_AGE as u32).contains(&age) {
            return false;
        }
        let Some(tick) = (self.tick + 1).checked_sub(u64::from(age)) else {
            return false;
        };
        let Some(stamp) = state.history[tick as usize % MAX_AGE] else {
            return false;
        };
        if stamp.tick != tick || state.sample.as_ref().is_some_and(|s| s.stamp.tick >= tick) {
            return false;
        }
        let mut stats = FeedbackStats::default();
        let limit = stamp.max_samples();
        let mut total = 0;
        let mut counts = [0; GRID];
        for (out, &[count, weight]) in counts.iter_mut().zip(words.as_chunks::<2>().0) {
            // A valid page contributes 1 + round(255 * blend) for every
            // receiver. A missing page contributes zero to every receiver.
            if count > limit - stats.samples
                || (weight > 0 && !(count..=256 * count).contains(&weight))
            {
                return false;
            }
            if count == 0 {
                continue;
            }
            *out = count;
            stats.observed += 1;
            stats.samples += count;
            if weight == 0 {
                stats.missing += count;
            } else {
                total += weight - count;
            }
        }
        #[cfg(feature = "stable_sun")]
        if stamp.outer.is_some() && counts[super::stable::END..].iter().any(|&v| v != 0) {
            return false;
        }
        stats.coverage = total as f32 / (255. * stats.samples.max(1) as f32);
        state.sample = Some(Sample {
            stamp,
            counts,
            stats,
        });
        true
    }
}

impl Feedback {
    pub(super) fn discard(&mut self) {
        self.history.fill(None);
        self.sample = None;
        self.stats = FeedbackStats::default();
    }

    pub(super) fn rank(
        &mut self,
        tick: u64,
        grid: &Grid,
        camera: &Camera,
        frame: &Frame,
        scores: &mut [f32; GRID],
    ) {
        if !self.enabled {
            return;
        }
        let now = Stamp {
            tick,
            origin: grid.origin,
            #[cfg(feature = "stable_sun")]
            outer: grid.outer,
            eye: camera.pos,
            direction: camera.axes()[2],
            fov: camera.fov,
            size: [frame.size[0] as u32, frame.size[1] as u32],
        };
        // Cut the entire chain. A delayed packet from A must not be used
        // after teleporting A -> B -> A even if its pose looks valid again.
        if self.history[(tick - 1) as usize % MAX_AGE].is_some_and(|s| now.drift(&s) > 1.) {
            self.discard();
        }
        self.history[tick as usize % MAX_AGE] = Some(now);
        self.stats = FeedbackStats::default();
        let Some(sample) = &self.sample else { return };
        let age = tick - sample.stamp.tick;
        let drift = now.drift(&sample.stamp);
        if age > MAX_AGE as u64 || drift > 1. {
            self.sample = None;
            return;
        }
        self.stats = sample.stats;
        self.stats.age = age as u32;
        // A sparse or empty measurement cannot override the predictor.
        if self.stats.samples < 16 {
            return;
        }
        let mut visible = [0.; GRID];
        let mut peak = 0.;
        for (i, &count) in sample.counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let legacy = || {
                let [x, y] = sample.stamp.origin;
                grid.relative([x + (i % WINDOW) as i32, y + (i / WINDOW) as i32])
            };
            #[cfg(not(feature = "stable_sun"))]
            let target = legacy();
            #[cfg(feature = "stable_sun")]
            let target = if let Some(r) = grid.region(i) {
                let origin = if r.first == 0 {
                    sample.stamp.origin
                } else {
                    sample.stamp.outer.unwrap()
                };
                let k = i - r.first;
                r.relative([
                    origin[0] + (k % r.width) as i32,
                    origin[1] + (k / r.width) as i32,
                ])
            } else {
                legacy()
            };
            if let Some(idx) = target {
                let area = (count as f32).sqrt();
                visible[idx] = area;
                peak = area.max(peak);
            }
        }
        if peak == 0. {
            return;
        }
        self.stats.active = true;
        // Square-root area gives thin receivers a chance against a nearby
        // wall. Supply a small halo so the shared edge and corner weights
        // can reach full strength. All demand still fits the normal budget.
        let prediction = scores.iter().copied().fold(0., f32::max).max(1.);
        let trust = (1. - 0.65 * drift) * (1. - 0.13 * (age - 1) as f32);
        // Once actual receivers are known, reduce the competing demand
        // from empty space. Confidence decays with pose drift and latency.
        #[cfg(feature = "stable_sun")]
        if grid.outer.is_some() {
            // A dense, fresh observation can retire pure empty-space
            // guesses. Leave those slots free for the previous view after
            // a cut. Sparse feedback and large motions still predict.
            let fraction = self.stats.samples as f32 / now.max_samples().max(1) as f32;
            let evidence = (fraction / 0.42).min(1.) * trust;
            for value in scores.iter_mut() {
                *value *= (1. - 1.03 * evidence).max(0.);
            }
        }
        for (idx, value) in visible.into_iter().enumerate() {
            if value == 0. {
                continue;
            }
            let gain = 3.5 * trust * prediction * value / peak;
            let (base, width) = (0, WINDOW);
            #[cfg(feature = "stable_sun")]
            let (base, width) = grid
                .region(idx)
                .map_or((base, width), |r| (r.first, r.width));
            let x = (idx - base) % width;
            let y = (idx - base) / width;
            for j in y.saturating_sub(1)..=(y + 1).min(width - 1) {
                for i in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let distance = x.abs_diff(i) + y.abs_diff(j);
                    scores[base + j * width + i] += gain * [1., 0.12, 0.045][distance];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{v, Y};

    fn setup() -> (Camera, Frame, ShadowPages) {
        let camera = Camera::new(v(-2.95, 4., 1.), v(-2.95, 4., -1.), 60.);
        let frame = Frame {
            sun: Y.with(3.),
            eye: camera.pos.with(0.),
            size: [1280., 720., 1. / 1280., 1. / 720.],
            ..Frame::default()
        };
        let mut pages = ShadowPages::default();
        pages.set_feedback(true);
        (camera, frame, pages)
    }

    fn cells() -> [u32; FEEDBACK_WORDS] {
        let mut bins = [0; FEEDBACK_WORDS];
        let index = 2 * (2 * WINDOW + 3);
        bins[index..index + 6].copy_from_slice(&[80, 0, 15, 15 * 256, 5, 5]);
        bins
    }

    #[test]
    fn reprojects_visible_cells_across_snaps_before_requesting() {
        let (mut camera, mut frame, mut pages) = setup();
        frame.options[0] = 0.;
        pages.plan(&camera, &mut frame, false);
        assert!(pages.receive_feedback(1, &cells()));
        // Looking down -Z with a vertical sun projects horizontal motion
        // onto -X. The table origin moves one tile in this 10 cm step.
        camera.pos.x = -3.05;
        let jobs = pages.plan(&camera, &mut frame, false);
        assert_eq!(jobs.len(), 1);
        assert_eq!(&jobs[0].param[1..3], &[2., 2.]);
        assert_eq!(
            pages.feedback_stats(),
            FeedbackStats {
                active: true,
                age: 1,
                samples: 100,
                observed: 3,
                missing: 80,
                coverage: 0.15,
            }
        );
        // No retransmission. The hint fades and expires.
        for age in 2..=MAX_AGE {
            assert!(pages.plan(&camera, &mut frame, false).len() <= 1);
            assert_eq!(pages.feedback_stats().age, age as u32);
            assert!(pages.feedback_stats().active);
        }
        pages.plan(&camera, &mut frame, false);
        assert_eq!(pages.feedback_stats(), FeedbackStats::default());
    }

    #[test]
    fn validates_counts_dimensions_and_frame_order() {
        let (camera, mut frame, mut pages) = setup();
        let data = cells();
        assert!(!pages.receive_feedback(1, &data));
        for _ in 0..MAX_AGE {
            pages.plan(&camera, &mut frame, false);
        }
        assert!(!pages.receive_feedback(1, &data[..FEEDBACK_WORDS - 1]));
        assert!(!pages.receive_feedback(0, &data));
        assert!(!pages.receive_feedback(MAX_AGE as u32 + 1, &data));
        assert!(pages.receive_feedback(MAX_AGE as u32, &data));
        assert!(pages.receive_feedback(2, &data));
        assert!(!pages.receive_feedback(2, &data));
        assert!(!pages.receive_feedback(3, &data));
        // Stride three yields 427*240 samples at this resolution.
        let mut bad = data;
        for pair in [
            [0, 1],
            [10, 9],
            [5, 1281],
            [427 * 240 - 99, 0],
            [u32::MAX, u32::MAX],
        ] {
            bad[..2].copy_from_slice(&pair);
            assert!(!pages.receive_feedback(1, &bad));
        }
        pages.plan(&camera, &mut frame, false);
        assert_eq!(pages.feedback_stats().age, 2);
        bad[..2].copy_from_slice(&[427 * 240 - 100, 0]);
        assert!(pages.receive_feedback(1, &bad));
        pages.set_feedback(false);
        assert!(!pages.receive_feedback(1, &data));
        pages.set_feedback(true);
        assert!(!pages.receive_feedback(1, &data));
    }

    #[test]
    fn cuts_and_light_changes_drop_in_flight_measurements() {
        for case in 0..7 {
            let (mut camera, mut frame, mut pages) = setup();
            let saved = camera;
            pages.plan(&camera, &mut frame, false);
            assert!(pages.receive_feedback(1, &cells()));
            match case {
                0 => camera.pos.z += 10.,
                1 => camera.yaw += 0.3,
                2 => camera.fov -= 3.,
                3 => frame.sun = v(1., 1., 0.).norm().with(4.),
                4 => frame.options[0] = 3.,
                5 => frame.size[0] = 1120.,
                _ => {}
            }
            pages.plan(&camera, &mut frame, case == 6);
            assert_eq!(pages.feedback_stats(), FeedbackStats::default());
            assert!(!pages.receive_feedback(2, &cells()));
            // The camera returns before an older packet completes.
            pages.plan(&saved, &mut frame, false);
            assert!(!pages.receive_feedback(3, &cells()));
        }
    }

    #[test]
    fn sparse_or_empty_packets_leave_the_predictor_identical() {
        let (mut camera, mut frame, mut pages) = setup();
        let mut reference = ShadowPages::default();
        let mut data = [0; FEEDBACK_WORDS];
        for i in 0..70 {
            camera.pos.z += 0.1;
            if i > 0 {
                data[0] = if i % 2 == 0 { 15 } else { 0 };
                assert!(pages.receive_feedback(1, &data));
            }
            let jobs = pages.plan(&camera, &mut frame, false);
            let table = frame.shadow_pages.entries;
            let baseline = reference.plan(&camera, &mut frame, false);
            assert!(!pages.feedback_stats().active);
            assert_eq!(jobs.len(), baseline.len());
            assert_eq!(pages.stats, reference.stats);
            assert_eq!(table, frame.shadow_pages.entries);
        }
    }
}
