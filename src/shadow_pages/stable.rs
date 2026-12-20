//! Two world-snapped shadow clipmaps share one depth atlas, page table and
//! histogram. Only the logical addresses change. The same 64 slots, guard
//! texels and per-frame draw budget apply at either level.
use super::*;

const NEAR_WIDTH: usize = 12;
const FAR_WIDTH: usize = 10;
pub(super) const FAR: usize = NEAR_WIDTH * NEAR_WIDTH;
pub(super) const END: usize = FAR + FAR_WIDTH * FAR_WIDTH;
const RATIO: i32 = 2;
const _: () = assert!(END <= GRID - 4);

#[derive(Default, Debug, Clone, Copy)]
pub struct StabilityStats {
    pub enabled: bool,
    /// Number of requested virtual cells at each level.
    pub near: u32,
    pub far: u32,
    /// Requested cells still relying on a cascade after this update.
    pub missing: u32,
    /// Slots kept warm even though outside current demand.
    pub retained: u32,
    /// Slots discarded by local caster edits before drawing.
    pub invalidated: u32,
    /// The lighting direction moved but the projection stayed within tolerance.
    pub held_sun: bool,
    pub sun_error_radians: f32,
}

#[derive(Default)]
pub(super) struct State {
    pub stats: StabilityStats,
    removed: u32,
}

impl State {
    pub(super) fn clear(&mut self) {
        let enabled = self.stats.enabled;
        *self = Self::default();
        self.stats.enabled = enabled;
    }

    pub(super) fn direction(&mut self, key: Option<Key>, direction: V3) -> V3 {
        self.stats.held_sun = false;
        self.stats.sun_error_radians = 0.;
        let Some(old) = key.filter(|_| self.stats.enabled) else {
            return direction;
        };
        // Measure from the last rendered basis, never from the previous
        // frame. Keep motion under half a texel over a representative 45 m
        // shadow path and tighten at grazing incidence. The direct light and
        // conventional cascades still track the exact solar vector.
        let error = (direction - old.sun).len();
        let pitch = TILE_M / (old.side - 2 * BORDER) as f32;
        let tolerance = 0.5 * pitch / 45. * direction.y.abs().clamp(0.18, 1.);
        if error <= tolerance {
            self.stats.held_sun = error > 0.;
            self.stats.sun_error_radians = 2. * (0.5 * error).asin();
            old.sun
        } else {
            direction
        }
    }

    pub(super) fn record(&mut self, s: &Stats, requested: &[usize]) {
        let stats = &mut self.stats;
        stats.far = if stats.enabled {
            requested.iter().filter(|&&id| id >= FAR).count() as u32
        } else {
            0
        };
        stats.near = s.requested - stats.far;
        stats.missing = s.requested.saturating_sub(s.hits + s.drawn - s.refreshed);
        stats.retained = s.resident.saturating_sub(s.requested - stats.missing);
        stats.invalidated = std::mem::take(&mut self.removed);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CasterBounds {
    pub center: V3,
    pub half: V3,
}

impl ShadowPages {
    pub fn set_stable_sun(&mut self, enabled: bool) {
        if enabled != self.stability.stats.enabled {
            self.invalidate();
            self.stability.stats.enabled = enabled;
        }
    }
    pub fn stability_stats(&self) -> StabilityStats {
        self.stability.stats
    }

    /// Discard slots intersecting the old or the new light-space silhouette.
    /// Cached but currently unmapped slots also have to pass this test.
    pub(crate) fn evict_casters(&mut self, changes: &[CasterBounds]) {
        let Some(key) = self.key else { return };
        let normal = if key.sun.y.abs() > 0.998 { Z } else { Y };
        let right = normal.cross(key.sun).norm();
        let up = key.sun.cross(right);
        for b in changes {
            let xy = [right.dot(b.center), up.dot(b.center)];
            let half = [right.abs().dot(b.half), up.abs().dot(b.half)];
            for slot in &mut self.slots {
                let Some(page) = slot else { continue };
                let size = if page.outer {
                    TILE_M * RATIO as f32
                } else {
                    TILE_M
                };
                // Include every guard texel and one conservative raster pixel.
                let extra = size * (BORDER + 1) as f32 / (key.side - 2 * BORDER) as f32;
                if (0..2).all(|axis| {
                    let center = (page.cell[axis] as f32 + 0.5) * size;
                    (center - xy[axis]).abs() <= half[axis] + 0.5 * size + extra
                }) {
                    *slot = None;
                    self.stability.removed += 1;
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Region {
    pub first: usize,
    pub width: usize,
    pub origin: [i32; 2],
}
impl Region {
    pub(super) fn relative(self, cell: [i32; 2]) -> Option<usize> {
        let x = cell[0] - self.origin[0];
        let y = cell[1] - self.origin[1];
        (x >= 0 && y >= 0 && x < self.width as i32 && y < self.width as i32)
            .then(|| self.first + y as usize * self.width + x as usize)
    }
    fn xy(self, index: usize) -> [usize; 2] {
        let i = index - self.first;
        [i % self.width, i / self.width]
    }
    pub(super) fn world(self, index: usize) -> [i32; 2] {
        let [x, y] = self.xy(index);
        [self.origin[0] + x as i32, self.origin[1] + y as i32]
    }
}

impl Grid {
    pub(super) fn split(mut self, camera: &Camera) -> Self {
        // Recenter the inner window at the same focus as the single level.
        let trim = (WINDOW - NEAR_WIDTH) as i32 / 2;
        for axis in 0..2 {
            self.origin[axis] += trim;
            self.clip.0[12 + axis] = -self.origin[axis] as f32;
        }
        let focus = camera.pos - camera.axes()[2] * 39.;
        self.outer = Some(std::array::from_fn(|i| {
            (V3::from(&self.clip.row(i)).dot(focus) / RATIO as f32).floor() as i32
                - FAR_WIDTH as i32 / 2
        }));
        self
    }
    pub(super) fn region(&self, index: usize) -> Option<Region> {
        let outer = self.outer?;
        Some(if index < FAR {
            Region {
                first: 0,
                width: NEAR_WIDTH,
                origin: self.origin,
            }
        } else {
            Region {
                first: FAR,
                width: FAR_WIDTH,
                origin: outer,
            }
        })
    }
    fn delta(&self, outer: [i32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| (self.origin[i] - outer[i] * RATIO) as f32)
    }
    pub(super) fn level_job(&self, region: Region, idx: usize, slot: usize) -> PageJob {
        let [x, y] = region.xy(idx).map(|v| v as f32);
        let outer = region.first != 0;
        let mut clip = self.clip;
        if outer {
            let [dx, dy] = self.delta(region.origin);
            clip.0[12] += dx;
            clip.0[13] += dy;
            for col in clip.0.as_chunks_mut::<4>().0 {
                col[0] /= RATIO as f32;
                col[1] /= RATIO as f32;
            }
        }
        clip.0[12] -= x + 0.5;
        clip.0[13] -= y + 0.5;
        for col in clip.0.as_chunks_mut::<4>().0 {
            col[0] *= 2. * self.interior();
            col[1] *= 2. * self.interior();
        }
        PageJob {
            clip,
            param: [
                slot as f32 + 2.,
                x + if outer { 16. } else { 0. },
                y,
                self.side as f32,
            ],
        }
    }

    pub(super) fn level_demand(&self, camera: &Camera, aspect: f32) -> [f32; GRID] {
        let mut scores = [0.; GRID];
        let [right, up, back] = camera.axes();
        let spread = (camera.fov.to_radians() * 0.5).tan();
        let u = self.clip.vector(right * (spread * aspect));
        let v = self.clip.vector(up * spread);
        let f = self.clip.vector(-back);
        let eye = self.clip.transform(camera.pos);
        // A narrow lens projects many near samples into one tiny footprint.
        // Blend towards coverage by projected area before a depth histogram
        // arrives. Keep a floor for nearby occluders and WebGL cameras.
        let telephoto = ((0.38 - spread) / 0.24).clamp(0., 1.);
        let near = self.region(0).unwrap();
        let far = self.region(FAR).unwrap();
        let [dx, dy] = self.delta(far.origin);
        for j in -3..=3 {
            let y = j as f32 / 3.;
            for i in -5..=5 {
                let x = i as f32 / 5.;
                let ray = f + u * x + v * y;
                let weight = (1. - 0.30 * x * x) * (1. - 0.22 * y);
                for depth in [
                    1.5, 3.6, 6., 9., 12.5, 16., 21., 27., 34., 42., 50., 58., 66., 78.,
                ] {
                    let p = eye + ray * depth;
                    let footprint = depth * spread / (2. * TILE_M);
                    let weight =
                        weight * (1. - telephoto * (1. - (footprint * footprint).clamp(0.045, 1.)));
                    let distance2 =
                        depth * depth * (1. + spread * spread * (x * x * aspect * aspect + y * y));
                    let (r, a, b, w) = if distance2 < 28. * 28.
                        && p.x >= 0.
                        && p.y >= 0.
                        && p.x < 12.
                        && p.y < 12.
                    {
                        (near, p.x, p.y, weight)
                    } else {
                        (
                            far,
                            (p.x + dx) / RATIO as f32,
                            (p.y + dy) / RATIO as f32,
                            weight * (0.28 + 0.72 * telephoto),
                        )
                    };
                    let ax = a - 0.5;
                    let by = b - 0.5;
                    if ax < 0. || by < 0. || ax >= r.width as f32 - 1. || by >= r.width as f32 - 1.
                    {
                        continue;
                    }
                    let n = r.first + ax as usize + by as usize * r.width;
                    let lo = w * (1. - by.fract());
                    let hi = w * by.fract();
                    scores[n] += lo * (1. - ax.fract());
                    scores[n + 1] += lo * ax.fract();
                    scores[n + r.width] += hi * (1. - ax.fract());
                    scores[n + r.width + 1] += hi * ax.fract();
                }
            }
        }
        scores
    }

    pub(super) fn publish_levels(
        &self,
        slots: &[Option<Page>; SLOTS],
        table: &mut PageTable,
        outer: [i32; 2],
    ) {
        for first in [0, FAR] {
            let r = self.region(first).unwrap();
            let mut fades = [[0u32; NEAR_WIDTH + 2]; NEAR_WIDTH + 2];
            let occupants = || {
                slots.iter().enumerate().filter_map(|(slot, page)| {
                    let p = page.as_ref()?;
                    if p.outer != (first == FAR) || p.fade == 0 {
                        return None;
                    }
                    let idx = r.relative(p.cell)?;
                    let [x, y] = r.xy(idx);
                    Some((slot, p, idx, x, y))
                })
            };
            for (_, p, _, x, y) in occupants() {
                fades[y + 1][x + 1] = p.fade as u32;
            }
            let corner = |x: usize, y: usize| {
                fades[y][x]
                    .min(fades[y + 1][x])
                    .min(fades[y][x + 1])
                    .min(fades[y + 1][x + 1])
            };
            for (slot, p, idx, x, y) in occupants() {
                table.entries[idx / 4][idx % 4] = (slot as u32 + 1)
                    | ((p.fade as u32 * 17) << 8)
                    | (corner(x, y) << 16)
                    | (corner(x + 1, y) << 20)
                    | (corner(x, y + 1) << 24)
                    | (corner(x + 1, y + 1) << 28);
            }
        }
        // 144 near cells and 100 far cells leave the final row available
        // for the translation, ratio and a format marker. No extra binding.
        let [dx, dy] = self.delta(outer);
        table.entries[63] = [dx.to_bits(), dy.to_bits(), (RATIO as f32).to_bits(), 1];
    }
}

#[cfg(test)]
mod tests;
