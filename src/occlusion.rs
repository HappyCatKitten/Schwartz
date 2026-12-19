//! Conservative CPU occlusion for opaque solid boxes in a perspective view.
//!
//! Call [DepthPyramid::begin] with the current unjittered world-to-clip
//! matrix, [DepthPyramid::add_box] for each guaranteed opaque solid, then
//! [DepthPyramid::finish]. [DepthPyramid::hidden] is a proof of occlusion,
//! never a frustum test. Unsupported and uncertain cases stay visible.

use crate::math::{M4, V3};
#[cfg(test)]
mod oracle;
mod project;
mod raster;
#[cfg(test)]
mod tests;

use project::Projection;

const MAX_LEVELS: usize = 9;
// Store z/w - 1. This increases with distance, with zero at the far
// plane. A hole therefore dominates every parent containing the hole.
const EMPTY: f32 = 0.;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    /// Number of cells across the finest level.
    pub width: u32,
    pub height: u32,
    /// Number of boxes covering at least one complete cell.
    pub occluders: u32,
    /// Unique covered cells at the finest level.
    pub covered: u32,
    pub levels: u32,
}

#[derive(Clone, Copy, Default)]
struct Level {
    start: usize,
    width: usize,
    height: usize,
}

/// Inclusive bounds in the finest grid.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Rect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

#[derive(Default)]
pub struct DepthPyramid {
    projection: Projection,
    levels: [Level; MAX_LEVELS],
    depths: Vec<f32>,
    stats: Stats,
    ready: bool,
}

impl DepthPyramid {
    /// Discard the previous view. Supply the actual internal render size
    /// in pixels. The projection should have no jitter or frustum dilation.
    /// The depth storage is reused across frames and resolution changes.
    pub fn begin(&mut self, clip: M4, width: u32, height: u32) {
        self.ready = false;
        self.stats = Stats::default();
        if width == 0 || height == 0 {
            return;
        }
        let (w, h) = (width.div_ceil(8).min(160), height.div_ceil(8).min(96));
        let Some(projection) = Projection::new(clip, [width, height], [w, h]) else {
            return;
        };
        self.projection = projection;
        self.stats.width = w;
        self.stats.height = h;
        let (mut width, mut height, mut start) = (w as usize, h as usize, 0);
        for level in &mut self.levels {
            *level = Level {
                start,
                width,
                height,
            };
            self.stats.levels += 1;
            start += width * height;
            if width == 1 && height == 1 {
                break;
            }
            width = width.div_ceil(2);
            height = height.div_ceil(2);
        }
        // Avoid doubling a near-maximum allocation on a small resize.
        self.depths
            .reserve_exact(start.saturating_sub(self.depths.len()));
        self.depths.resize(start, EMPTY);
        self.depths[..(w * h) as usize].fill(EMPTY);
    }

    /// Rasterize a solid local [-0.5, 0.5]³ transformed into world space.
    /// Returns true if at least one whole cell lies within its silhouette.
    /// Do not submit a bounding box in place of its non-solid contents.
    pub fn add_box(&mut self, model: M4) -> bool {
        if self.ready || self.stats.levels == 0 {
            return false;
        }
        let Some(hull) = self.projection.solid(model) else {
            return false;
        };
        let base = self.levels[0];
        let Some(new_cells) = raster::fill(hull, base, &mut self.depths) else {
            return false;
        };
        self.stats.occluders = self.stats.occluders.saturating_add(1);
        self.stats.covered += new_cells;
        true
    }

    /// Build exact maximum depths. Edge blocks use only their real children.
    pub fn finish(&mut self) {
        if self.ready || self.stats.levels == 0 {
            return;
        }
        self.ready = true;
        if self.stats.covered == 0 {
            return;
        }
        for k in 1..self.stats.levels as usize {
            let src = self.levels[k - 1];
            let dst = self.levels[k];
            let (before, after) = self.depths.split_at_mut(dst.start);
            let d = &before[src.start..];
            for y in 0..dst.height {
                let top = (2 * y) * src.width;
                let bottom = (2 * y + 1).min(src.height - 1) * src.width;
                for x in 0..dst.width {
                    let i = x * 2;
                    let j = (i + 1).min(src.width - 1);
                    after[dst.width * y + x] = d[top + i]
                        .max(d[top + j])
                        .max(d[bottom + i].max(d[bottom + j]));
                }
            }
        }
    }

    /// True only when the whole world-space AABB is behind guaranteed
    /// coverage. Extents are nonnegative half-sizes along the world axes.
    /// Queries allocate nothing and return false until the frame is finished.
    #[inline]
    pub fn hidden(&self, center: V3, extent: V3) -> bool {
        if !self.ready || self.stats.covered == 0 {
            return false;
        }
        let Some((rect, nearest)) = self.projection.query(center, extent) else {
            return false;
        };
        let span = (rect.x1 - rect.x0).max(rect.y1 - rect.y0) + 1;
        let level = span.ilog2().saturating_sub(1) as usize;
        self.occluded(level, rect, nearest)
    }

    // Only descend into partially intersecting blocks whose maximum could
    // have come from outside the query. A fully enclosed failing block is
    // enough to prove that the hierarchy cannot reject this candidate.
    fn occluded(&self, k: usize, q: Rect, near: f32) -> bool {
        let level = self.levels[k];
        let base = self.levels[0];
        for y in (q.y0 >> k)..=(q.y1 >> k) {
            for x in (q.x0 >> k)..=(q.x1 >> k) {
                if self.depths[level.start + y * level.width + x] < near {
                    continue;
                }
                if k == 0 {
                    return false;
                }
                let block = Rect {
                    x0: x << k,
                    y0: y << k,
                    x1: ((x + 1) << k).min(base.width) - 1,
                    y1: ((y + 1) << k).min(base.height) - 1,
                };
                let part = Rect {
                    x0: q.x0.max(block.x0),
                    y0: q.y0.max(block.y0),
                    x1: q.x1.min(block.x1),
                    y1: q.y1.min(block.y1),
                };
                if part == block || !self.occluded(k - 1, part, near) {
                    return false;
                }
            }
        }
        true
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }
}
