//! Finite oriented acoustic proxies. A five-ray bundle is resolved once
//! per source and changed snapshot. DSP then slews to the new response.
use super::Mixer;
use crate::math::{saturate, Quat, V3, X, Y, ZERO};

pub const MAX_WALLS: usize = 32;

#[derive(Clone, Copy, Debug)]
pub struct Wall {
    /// Centre in world metres and full local dimensions in metres.
    pub center: V3,
    pub size: V3,
    /// Degrees, using the same Euler convention as scene actors.
    pub rotation: V3,
    /// 0 is acoustically transparent, 1 is a dense solid.
    pub absorption: f32,
}
impl Wall {
    pub fn new(center: V3, size: V3, absorption: f32) -> Self {
        Self {
            center,
            size,
            rotation: ZERO,
            absorption,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Barrier {
    center: V3,
    half: V3,
    inverse: Quat,
    absorption: f32,
}

/// A bounded snapshot. Can be copied to an audio worker with SoundState.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walls {
    data: [Barrier; MAX_WALLS],
    count: usize,
}

impl PartialEq for Walls {
    fn eq(&self, other: &Self) -> bool {
        self.data[..self.count] == other.data[..other.count]
    }
}

impl Mixer {
    /// Replace the scene's automatic occluders. Use an empty slice to
    /// disable occlusion. Failure leaves the previous selection unchanged.
    pub fn set_walls(&mut self, walls: &[Wall]) -> Result<(), &'static str> {
        let next = Walls::new(walls)?;
        self.bank.set_walls(Some(next));
        Ok(())
    }

    /// Restore the snapshot supplied by SoundState on each block.
    pub fn use_scene_walls(&mut self) {
        self.bank.set_walls(None);
    }
}

impl Walls {
    pub fn new(walls: &[Wall]) -> Result<Self, &'static str> {
        if walls.len() > MAX_WALLS {
            return Err("Too many acoustic walls");
        }
        let mut out = Self::default();
        for w in walls {
            if !w.center.finite()
                || !w.size.finite()
                || w.size.min_component() <= 0.
                || !w.rotation.finite()
                || !(0.0..=1.0).contains(&w.absorption)
            {
                return Err("Invalid acoustic wall");
            }
            if w.absorption > 0. {
                out.data[out.count] = Barrier {
                    center: w.center,
                    half: w.size * 0.5,
                    inverse: Quat::euler(w.rotation).conjugate(),
                    absorption: w.absorption,
                };
                out.count += 1;
            }
        }
        Ok(out)
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Amplitude of the direct path before distance, panning or filtering.
    pub fn transmission(&self, listener: V3, source: V3) -> f32 {
        if self.is_empty() {
            return 1.;
        }
        let line = source - listener;
        let length = line.len();
        if length < 0.055 || !length.is_finite() {
            return 1.;
        }

        let dir = line / length;
        let side = if dir.y.abs() < 0.98 {
            dir.cross(Y)
        } else {
            dir.cross(X)
        }
        .norm();
        let up = side.cross(dir);
        let width = 0.219 * saturate(length / 1.5);
        let mut depth = [0.; 5];
        for b in &self.data[..self.count] {
            let from = b.inverse.rotate(listener - b.center);
            let d = b.inverse.rotate(line);
            if !from.finite() {
                continue;
            }
            let to = from + d;
            // Reject the whole bundle if both endpoints lie beyond one slab.
            if (from.min(to) - b.half).max_component() > width
                || (-from.max(to) - b.half).max_component() > width
            {
                continue;
            }
            let a = b.inverse.rotate(side * width);
            let c = b.inverse.rotate(up * width);
            for (loss, shift) in depth.iter_mut().zip([ZERO, a, -a, c, -c]) {
                let distance = crossing(from + shift, d, b.half, length);
                if distance > 0. {
                    // A fixed interface loss plus a thickness-dependent
                    // term in amplitude nepers. Limit unrealistic long rays
                    // at very shallow angles. Independent layers accumulate.
                    *loss += b.absorption
                        * (0.945 + 3.84 * distance.min(0.73))
                        * saturate(distance / 0.019);
                }
            }
        }
        if depth == [0.; 5] {
            return 1.;
        }
        let [mid, l, r, top, bottom] = depth.map(|x| (-x.min(4.5)).exp());
        0.4 * mid + 0.15 * (l + r + top + bottom)
    }

    #[cfg(feature = "scene")]
    pub(super) fn collect(
        &mut self,
        nearest: &mut [f32; MAX_WALLS],
        listener: V3,
        p: V3,
        rot: Quat,
        size: V3,
        absorption: f32,
    ) {
        if !p.finite()
            || !size.finite()
            || !rot.xyz.finite()
            || !rot.w.is_finite()
            || size.min_component() <= 0.
        {
            return;
        }
        let inverse = rot.conjugate();
        let half = size * 0.5;
        let separation = (inverse.rotate(listener - p).abs() - half).max(ZERO).len2();
        // No instrument in the bank carries farther than 8 * 19 metres.
        if !separation.is_finite() || separation > 153. * 153. {
            return;
        }
        let index = if self.count < MAX_WALLS {
            self.count += 1;
            self.count - 1
        } else {
            let mut furthest = 0;
            for i in 1..MAX_WALLS {
                if nearest[i] > nearest[furthest] {
                    furthest = i;
                }
            }
            if separation >= nearest[furthest] {
                return;
            }
            furthest
        };
        nearest[index] = separation;
        self.data[index] = Barrier {
            center: p,
            half,
            inverse,
            absorption,
        };
    }
}

// Slab clipping on a segment, not an infinite line. Keep the end 2 cm at
// each end clear so a contact sound doesn't occlude itself on the surface.
fn crossing(p: V3, d: V3, h: V3, length: f32) -> f32 {
    let mut start = 0.02 / length;
    let mut end = 1. - start;
    for ((x, u), r) in p.array().into_iter().zip(d.array()).zip(h.array()) {
        if u.abs() < 1e-8 {
            if x.abs() >= r {
                return 0.;
            }
            continue;
        }
        let a = (-r - x) / u;
        let b = (r - x) / u;
        start = start.max(a.min(b));
        end = end.min(a.max(b));
        if start >= end {
            return 0.;
        }
    }
    length * (end - start)
}
