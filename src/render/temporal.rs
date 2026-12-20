//! A camera cut restarts subpixel sampling but leaves the global frame
//! counter alone. Other passes use that counter to stagger expensive work.
use crate::scene::Camera;

#[derive(Default)]
pub(crate) struct ViewHistory {
    previous: Option<(Camera, bool)>,
}
impl ViewHistory {
    pub fn camera(&mut self, camera: Camera, taa: bool) -> bool {
        self.previous
            .replace((camera, taa))
            .is_none_or(|(last, enabled)| {
                enabled != taa
                    || (camera.pos - last.pos).len2() > 36.
                    || camera.axes()[2].dot(last.axes()[2]) < 0.92
                    || (camera.fov - last.fov).abs() > 10.
            })
    }
}

// One sample per 4x4 cell and per sixteenth of each axis. The first
// sample after a cut is close to the pixel centre. Each group of four
// covers the four quadrants, so a moving shot has useful coverage early.
#[cfg(feature = "taa")]
const STRATA: [[u8; 2]; 16] = [
    [7, 9],
    [8, 1],
    [15, 14],
    [0, 6],
    [10, 5],
    [5, 13],
    [13, 10],
    [2, 2],
    [6, 7],
    [9, 15],
    [14, 0],
    [1, 8],
    [12, 4],
    [3, 12],
    [11, 11],
    [4, 3],
];
#[cfg(feature = "taa")]
#[derive(Default)]
pub(super) struct Sequence {
    phase: u8,
    prior: u8,
}
#[cfg(feature = "taa")]
impl Sequence {
    pub fn next(&mut self, w: f32, h: f32, reset: bool, enabled: bool) -> ([f32; 2], f32) {
        if reset || !enabled {
            *self = Self::default();
        }
        if !enabled {
            return ([0.; 2], 0.);
        }
        let [x, y] = STRATA[self.phase as usize].map(|i| (i as f32 - 7.5) * 0.125);
        self.phase = (self.phase + 1) & 15;
        // A newly exposed frame has no trustworthy samples yet. Increase
        // the prior weight as samples arrive, capped at the steady value.
        let n = self.prior as f32;
        self.prior = (self.prior + 1).min(7);
        ([x / w, y / h], n / (n + 1.))
    }
}
#[cfg(all(test, feature = "taa"))]
mod tests {
    use super::*;
    #[test]
    fn coverage_and_early_quadrants() {
        for d in 0..2 {
            let mut axis = STRATA.map(|p| p[d]);
            axis.sort();
            assert_eq!(axis, std::array::from_fn(|i| i as u8));
        }
        let mut cells = STRATA.map(|[x, y]| (x / 4) * 4 + y / 4);
        cells.sort();
        assert_eq!(cells, std::array::from_fn(|i| i as u8));
        for group in STRATA.chunks_exact(4) {
            let mut bits = 0;
            for [x, y] in group {
                bits |= 1 << ((x / 8) * 2 + y / 8);
            }
            assert_eq!(bits, 15);
        }
    }
    #[test]
    fn cuts_and_disabled_frames_cannot_reuse_stale_samples() {
        let mut s = Sequence::default();
        let first = s.next(800., 640., false, true);
        assert_eq!(first.1, 0.);
        assert_eq!(s.next(800., 640., false, true).1, 0.5);
        for _ in 2..16 {
            s.next(800., 640., false, true);
        }
        assert_eq!(s.next(800., 640., false, true), (first.0, 0.875));
        assert_eq!(s.next(800., 640., true, true), first);
        assert_eq!(s.next(800., 640., false, false), ([0., 0.], 0.));
        assert_eq!(s.next(800., 640., false, true), first);
    }
}
