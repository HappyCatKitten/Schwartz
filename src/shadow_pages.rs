//! Sparse directional shadows for the close-range static layer.
//!
//! The camera frustum drives demand in a fixed, world-aligned light grid.
//! A sliding 16 × 16 table addresses 64 physical tiles. Sparse residency
//! leaves unused slots for recently seen tiles and a gradual handover to
//! the regular shadow cascades during camera movement and cold starts.
use crate::{
    gpu::Frame,
    math::{M4, V3, Y, Z, ZERO},
    scene::Camera,
    visibility::List,
};

#[cfg(feature = "shadow_feedback")]
mod feedback;
#[cfg(feature = "shadow_feedback")]
pub use feedback::{FeedbackStats, FEEDBACK_WORDS};

#[cfg(feature = "stable_sun")]
mod stable;
#[cfg(feature = "stable_sun")]
pub(crate) use stable::CasterBounds;
#[cfg(feature = "stable_sun")]
pub use stable::StabilityStats;

const WINDOW: usize = 16;
const SLOTS: usize = 64;
const GRID: usize = WINDOW * WINDOW;
const TILE_M: f32 = 3.0;
const DEPTH_M: f32 = 384.0;
const BORDER: u32 = 4;
const SIDE: [u32; 4] = [128, 192, 256, 384];
const ACTIVE: [usize; 4] = [20, 32, 44, 52];
const BUDGET: [usize; 4] = [1, 2, 3, 4];
// With four new pages per frame the 12 spare slots let an outgoing
// page finish its fade before we have to recycle the physical storage.
const FADE_STEP: u8 = 5;

/// Dimensions in pixels of the square depth atlas, including its borders.
pub fn atlas_size(quality: u32) -> u32 {
    SIDE[quality.min(3) as usize] * 8
}

/// Layout matches the three shadow page fields in the std140 Globals block.
/// Packed entries store (slot+1), the interior weight and four corner weights.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PageTable {
    pub clip: M4,
    pub params: [f32; 4],
    pub entries: [[u32; 4]; 64],
}
impl Default for PageTable {
    fn default() -> Self {
        Self {
            clip: M4::IDENTITY,
            params: [0.; 4],
            entries: [[0; 4]; 64],
        }
    }
}

/// One region to clear and rasterize. A page must be cleared even when
/// nothing casts a shadow in its frustum. The previous owner may have.
#[derive(Clone, Copy, Debug)]
pub struct PageJob {
    pub clip: M4,
    /// Shadow pass selector (2 + slot), virtual x, virtual y, tile side.
    pub param: [f32; 4],
}

/// Counters for the last planning call. Refreshed pages are also hits.
/// Resident includes recently used cached tiles outside current demand.
#[derive(Default, Debug, Clone, Copy, Eq, PartialEq)]
pub struct Stats {
    pub requested: u32,
    pub resident: u32,
    pub hits: u32,
    pub drawn: u32,
    pub evicted: u32,
    pub refreshed: u32,
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    sun: V3,
    layer: f32,
    side: u32,
}

#[derive(Clone, Copy)]
struct Page {
    cell: [i32; 2],
    #[cfg(feature = "stable_sun")]
    outer: bool,
    last_used: u64,
    rendered_at: f32,
    fade: u8,
    wind: bool,
}

pub struct ShadowPages {
    #[cfg(feature = "stable_sun")]
    stability: stable::State,
    #[cfg(feature = "stream_budget")]
    pub(crate) stream: Option<(u32, u32)>,
    slots: [Option<Page>; SLOTS],
    key: Option<Key>,
    tick: u64,
    pub stats: Stats,
    #[cfg(feature = "shadow_feedback")]
    feedback: feedback::Feedback,
}
impl Default for ShadowPages {
    fn default() -> Self {
        Self {
            #[cfg(feature = "stream_budget")]
            stream: None,
            #[cfg(feature = "stable_sun")]
            stability: stable::State::default(),
            slots: [None; SLOTS],
            key: None,
            tick: 0,
            stats: Stats::default(),
            #[cfg(feature = "shadow_feedback")]
            feedback: feedback::Feedback::default(),
        }
    }
}

// Grid coordinates in the table are relative to a whole-number tile origin.
// Snapping the depth anchor separately prevents a camera translation parallel
// to the light from invalidating cached z values on every frame.
struct Grid {
    #[cfg(feature = "stable_sun")]
    outer: Option<[i32; 2]>,
    origin: [i32; 2],
    clip: M4,
    side: u32,
}
impl Grid {
    fn new(camera: &Camera, key: Key) -> Self {
        let normal = if key.sun.y.abs() > 0.998 { Z } else { Y };
        let right = normal.cross(key.sun).norm();
        let up = key.sun.cross(right);
        let focus = camera.pos - camera.axes()[2] * 10.;
        let anchor = |axis: V3| (axis.dot(focus) / TILE_M).floor() as i32 - WINDOW as i32 / 2;
        let origin = [anchor(right), anchor(up)];
        let mut clip = M4::view(ZERO, right, up, key.sun);
        for col in clip.0.as_chunks_mut::<4>().0 {
            col[0] /= TILE_M;
            col[1] /= TILE_M;
            col[2] /= -DEPTH_M;
        }
        clip.0[12] = -origin[0] as f32;
        clip.0[13] = -origin[1] as f32;
        clip.0[14] = key.layer / DEPTH_M;
        Self {
            #[cfg(feature = "stable_sun")]
            outer: None,
            origin,
            clip,
            side: key.side,
        }
    }
    fn relative(&self, cell: [i32; 2]) -> Option<usize> {
        let [x, y] = [cell[0] - self.origin[0], cell[1] - self.origin[1]];
        (x >= 0 && y >= 0 && x < WINDOW as i32 && y < WINDOW as i32)
            .then(|| x as usize + y as usize * WINDOW)
    }
    fn world_cell(&self, idx: usize) -> [i32; 2] {
        #[cfg(feature = "stable_sun")]
        if let Some(region) = self.region(idx) {
            return region.world(idx);
        }
        [
            self.origin[0] + (idx % WINDOW) as i32,
            self.origin[1] + (idx / WINDOW) as i32,
        ]
    }
    fn locate(&self, page: Page) -> Option<usize> {
        #[cfg(feature = "stable_sun")]
        if let Some(region) = self.region(if page.outer { stable::FAR } else { 0 }) {
            return region.relative(page.cell);
        }
        self.relative(page.cell)
    }
    fn interior(&self) -> f32 {
        (self.side - 2 * BORDER) as f32 / self.side as f32
    }
    fn job(&self, idx: usize, slot: usize) -> PageJob {
        #[cfg(feature = "stable_sun")]
        if let Some(region) = self.region(idx) {
            return self.level_job(region, idx, slot);
        }
        let x = (idx % WINDOW) as f32;
        let y = (idx / WINDOW) as f32;
        let mut clip = self.clip;
        // Match the tile transform in mesh.vert, including a real geometry
        // overlap. Each shadow comparison stays in this tile's own allocation.
        clip.0[12] -= x + 0.5;
        clip.0[13] -= y + 0.5;
        for col in clip.0.as_chunks_mut::<4>().0 {
            col[0] *= 2. * self.interior();
            col[1] *= 2. * self.interior();
        }
        PageJob {
            clip,
            param: [slot as f32 + 2., x, y, self.side as f32],
        }
    }

    /// Splat a low-resolution frustum into the light plane. Samples on a
    /// projected tile edge request both neighbours to damp sub-pixel jitter.
    /// The sampling lattice is unjittered so a still TAA camera has stable
    /// requests. Perspective naturally concentrates weight near the eye.
    fn demand(&self, camera: &Camera, aspect: f32) -> [f32; GRID] {
        #[cfg(feature = "stable_sun")]
        if self.outer.is_some() {
            return self.level_demand(camera, aspect);
        }
        let mut scores = [0.; GRID];
        let [right, up, back] = camera.axes();
        let spread = (camera.fov.to_radians() * 0.5).tan();
        let u = self.clip.vector(right * (spread * aspect));
        let v = self.clip.vector(up * spread);
        let f = self.clip.vector(-back);
        let eye = self.clip.transform(camera.pos);
        for j in -3..=3 {
            let y = j as f32 / 3.;
            for i in -5..=5 {
                let x = i as f32 / 5.;
                let ray = f + u * x + v * y;
                let weight = (1. - 0.30 * x * x) * (1. - 0.22 * y);
                for depth in [1.5, 3.6, 6., 9., 12.5, 16., 21., 27.] {
                    let p = eye + ray * depth;
                    let a = p.x - 0.5;
                    let b = p.y - 0.5;
                    if a < 0. || b < 0. || a >= 15. || b >= 15. {
                        continue;
                    }
                    let n = a as usize + b as usize * WINDOW;
                    let ax = a.fract();
                    let ay = b.fract();
                    let lo = weight * (1. - ay);
                    let hi = weight * ay;
                    scores[n] += lo * (1. - ax);
                    scores[n + 1] += lo * ax;
                    scores[n + WINDOW] += hi * (1. - ax);
                    scores[n + WINDOW + 1] += hi * ax;
                }
            }
        }
        scores
    }

    fn table(&self, slots: &[Option<Page>; SLOTS]) -> PageTable {
        let mut table = PageTable {
            clip: self.clip,
            params: [
                self.interior(),
                TILE_M / (self.side - 2 * BORDER) as f32,
                1. / (self.side * 8) as f32,
                0.5 / DEPTH_M,
            ],
            ..PageTable::default()
        };
        #[cfg(feature = "stable_sun")]
        if let Some(outer) = self.outer {
            self.publish_levels(slots, &mut table, outer);
            return table;
        }
        // At each corner choose the lowest weight of the four adjoining
        // tiles, counting missing pages as zero. Adjacent receivers thus
        // evaluate exactly the same blend everywhere along their shared edge.
        let mut fades = [[0u32; WINDOW + 2]; WINDOW + 2];
        for page in slots.iter().flatten() {
            if let Some(idx) = self.relative(page.cell) {
                fades[idx / WINDOW + 1][idx % WINDOW + 1] = page.fade as u32;
            }
        }
        let corner = |x: usize, y: usize| {
            fades[y][x]
                .min(fades[y][x + 1])
                .min(fades[y + 1][x])
                .min(fades[y + 1][x + 1])
        };
        for (slot, page) in slots.iter().enumerate() {
            let Some(page) = page else { continue };
            let Some(idx) = self.relative(page.cell) else {
                continue;
            };
            if page.fade == 0 {
                continue;
            }
            let x = idx % WINDOW;
            let y = idx / WINDOW;
            table.entries[idx / 4][idx % 4] = (slot as u32 + 1)
                | ((page.fade as u32 * 17) << 8)
                | (corner(x, y) << 16)
                | (corner(x + 1, y) << 20)
                | (corner(x, y + 1) << 24)
                | (corner(x + 1, y + 1) << 28);
        }
        table
    }
}

impl ShadowPages {
    /// Discard all mappings after changes to static geometry or atlas storage.
    /// No depth clear is needed until a physical slot is assigned again.
    pub fn invalidate(&mut self) {
        #[cfg(feature = "shadow_feedback")]
        self.feedback.discard();
        #[cfg(feature = "stable_sun")]
        self.stability.clear();
        self.slots.fill(None);
        self.key = None;
        self.stats = Stats::default();
    }

    /// Retire the periodic redraw cost for pages with no deforming foliage.
    /// The caller can omit this optimization. All new pages conservatively
    /// start as wind-sensitive in builds with plant deformation.
    pub fn track_wind(&mut self, job: &PageJob, list: &List) {
        use crate::scene::kind::{FIR, FLOWERS, GRASS, WIND};
        if !cfg!(feature = "flora") {
            return;
        }
        let slot = (job.param[0] as usize).saturating_sub(2);
        if let Some(Some(page)) = self.slots.get_mut(slot) {
            // The visibility allocator reserves three LOD handles per
            // primitive starting at 1. Terrain and custom meshes live higher.
            page.wind = list.calls.iter().any(|d| {
                matches!(
                    (d.geometry.saturating_sub(1)) / 3,
                    FIR | GRASS | FLOWERS | WIND
                )
            });
        }
    }

    /// Choose a bounded set of tiles. The returned jobs must all be rendered
    /// before the first pass that reads this frame's page table.
    pub fn plan(&mut self, camera: &Camera, frame: &mut Frame, invalidate: bool) -> Vec<PageJob> {
        self.stats = Stats::default();
        frame.shadow_pages = PageTable::default();
        let sun = V3::from(&frame.sun);
        if frame.sun[3] <= 0.0001
            || !sun.finite()
            || !(0.9..=1.1).contains(&sun.len2())
            || !camera.pos.finite()
            || camera.pos.abs().max_component() > 1e6
            || !camera.fov.is_finite()
            || !camera.yaw.is_finite()
            || !camera.pitch.is_finite()
        {
            self.invalidate();
            return Vec::new();
        }
        let quality = (frame.options[0] as usize).min(3);
        #[cfg(feature = "stream_budget")]
        let quality = self
            .stream
            .map_or(quality, |(cap, _)| quality.min(cap as usize));
        let sun = sun.norm();
        #[cfg(feature = "stable_sun")]
        let sun = self
            .stability
            .direction(self.key.filter(|_| !invalidate), sun);
        let layer = (sun.dot(camera.pos) / 192.).round() * 192.;
        let key = Key {
            sun,
            layer,
            side: SIDE[quality],
        };
        if invalidate || self.key != Some(key) {
            self.invalidate();
            self.key = Some(key);
        }
        self.tick += 1;
        let grid = Grid::new(camera, key);
        #[cfg(feature = "stable_sun")]
        let grid = if self.stability.stats.enabled {
            grid.split(camera)
        } else {
            grid
        };
        let mut lookup = [None; GRID];
        let aspect = (frame.size[0] / frame.size[1].max(1.)).clamp(0.1, 10.);
        let mut scores = grid.demand(camera, aspect);
        #[cfg(feature = "shadow_feedback")]
        self.feedback
            .rank(self.tick, &grid, camera, frame, &mut scores);
        for (i, slot) in self.slots.iter().enumerate() {
            if let Some(page) = slot {
                if let Some(id) = grid.locate(*page) {
                    lookup[id] = Some(i);
                    if page.fade > 0 {
                        scores[id] *= 1.12;
                        #[cfg(feature = "stable_sun")]
                        if self.stability.stats.enabled && self.tick - page.last_used <= 2 {
                            scores[id] *= 1.10;
                        }
                    }
                }
            }
        }
        let mut keys: [usize; GRID] = std::array::from_fn(|i| i);
        let cmp = |a: &usize, b: &usize| scores[*b].total_cmp(&scores[*a]).then(a.cmp(b));
        let count = ACTIVE[quality];
        keys.select_nth_unstable_by(count, cmp);
        let requested = &mut keys[..count];
        requested.sort_unstable_by(cmp);
        let count = requested.partition_point(|&i| scores[i] > 0.001);
        let requested = &requested[..count];
        self.stats.requested = requested.len() as u32;

        let time = frame.eye[3];
        let wind = frame.sky[2] > 0.;
        let period = [0.85, 0.65, 0.45, 0.30][quality];
        let mut refresh = None;
        let mut max_priority = 0.;
        for &idx in requested {
            if let Some(slot) = lookup[idx] {
                let page = self.slots[slot].as_mut().unwrap();
                self.stats.hits += 1;
                page.last_used = self.tick;
                page.fade = (page.fade + FADE_STEP).min(15);
                if wind && page.wind {
                    let dt = (time - page.rendered_at).abs();
                    let priority = dt * (1. + scores[idx].min(12.) * 0.06);
                    if dt >= period && priority > max_priority {
                        max_priority = priority;
                        refresh = Some((slot, idx));
                    }
                }
            }
        }
        for page in self.slots.iter_mut().flatten() {
            if page.last_used != self.tick {
                #[cfg(feature = "stable_sun")]
                if self.stability.stats.enabled && self.tick - page.last_used <= 5 {
                    continue;
                }
                page.fade = page.fade.saturating_sub(FADE_STEP);
            }
        }
        let mut jobs = Vec::new();
        let budget = BUDGET[quality];
        #[cfg(feature = "stream_budget")]
        let budget = self.stream.map_or(budget, |(_, n)| budget.min(n as usize));
        for &idx in requested {
            if jobs.len() == budget {
                break;
            }
            if lookup[idx].is_some() {
                continue;
            }
            // Never replace a page still required by this frame. ACTIVE
            // is strictly smaller than SLOTS, so a victim always exists.
            let (slot, entry) = self
                .slots
                .iter_mut()
                .enumerate()
                .filter(|(_, s)| s.is_none_or(|p| p.last_used != self.tick))
                .min_by_key(|(_, s)| s.map_or(0, |p| p.last_used))
                .unwrap();
            self.stats.evicted += entry.is_some() as u32;
            *entry = Some(Page {
                cell: grid.world_cell(idx),
                #[cfg(feature = "stable_sun")]
                outer: grid.outer.is_some() && idx >= stable::FAR,
                last_used: self.tick,
                rendered_at: time,
                fade: FADE_STEP,
                wind: cfg!(feature = "flora"),
            });
            jobs.push(grid.job(idx, slot));
        }
        // Wind can consume at most one spare job. Filling holes after a
        // teleport always wins over refreshing foliage in a resident tile.
        if jobs.len() < budget {
            if let Some((slot, idx)) = refresh {
                self.slots[slot].as_mut().unwrap().rendered_at = time;
                jobs.push(grid.job(idx, slot));
                self.stats.refreshed = 1;
            }
        }
        self.stats.resident = self.slots.iter().flatten().count() as u32;
        self.stats.drawn = jobs.len() as u32;
        frame.shadow_pages = grid.table(&self.slots);
        #[cfg(feature = "stable_sun")]
        self.stability.record(&self.stats, requested);
        jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{v, X};
    use std::collections::BTreeSet;

    fn fixture(q: u32) -> (Camera, Frame, ShadowPages) {
        let camera = Camera::new(v(-4., 3., 12.), v(-3., 1., 0.), 60.);
        let frame = Frame {
            sun: v(1., 1., -1.).norm().with(4.),
            eye: camera.pos.with(0.),
            options: [q as f32, 0., 0., 0.],
            size: [1280., 720., 1. / 1280., 1. / 720.],
            ..Frame::default()
        };
        (camera, frame, ShadowPages::default())
    }
    fn warm(camera: &Camera, frame: &mut Frame, cache: &mut ShadowPages) {
        for _ in 0..28 {
            cache.plan(camera, frame, false);
        }
        assert_eq!(cache.stats.requested, cache.stats.hits);
        assert!(cache.stats.requested > 0);
        assert_eq!(cache.stats.drawn, 0);
    }
    #[test]
    fn layout_and_cold_start_budgets() {
        assert_eq!(std::mem::size_of::<PageTable>(), 1104);
        assert_eq!(std::mem::offset_of!(PageTable, entries), 80);
        assert_eq!(std::mem::offset_of!(Frame, shadow_pages) % 16, 0);
        for q in 0..4 {
            let (camera, mut frame, mut cache) = fixture(q);
            let mut owners = BTreeSet::new();
            for _ in 0..27 {
                let jobs = cache.plan(&camera, &mut frame, false);
                assert!(jobs.len() <= BUDGET[q as usize]);
                assert_eq!(cache.stats.drawn, jobs.len() as u32);
                for job in jobs {
                    let [slot, x, y, side] = job.param;
                    assert!(owners.insert(slot as u32));
                    assert!((2.0..66.0).contains(&slot));
                    assert_eq!(side * 8., atlas_size(q) as f32);
                    let n = x as usize + y as usize * WINDOW;
                    assert_eq!(
                        frame.shadow_pages.entries[n / 4][n % 4] & 255,
                        slot as u32 - 1
                    );
                    for p in [camera.pos, ZERO, v(12., -3., 17.)] {
                        let a = frame.shadow_pages.clip.transform(p);
                        let b = job.clip.transform(p);
                        let k = 2. * frame.shadow_pages.params[0];
                        let target = v((a.x - x - 0.5) * k, (a.y - y - 0.5) * k, a.z);
                        assert!((b - target).len() < 1e-5);
                    }
                }
            }
            assert_eq!(cache.stats.hits, owners.len() as u32);
            assert_eq!(cache.stats.drawn, 0);
            assert!(cache.stats.hits <= ACTIVE[q as usize] as u32);
            let a = frame.shadow_pages.entries;
            frame.clip.0[8] = 0.001;
            assert!(cache.plan(&camera, &mut frame, false).is_empty());
            assert_eq!(frame.shadow_pages.entries, a);
        }
    }

    #[test]
    fn snapped_table_keeps_world_coordinates_and_filter_footprint() {
        let (mut camera, _, _) = fixture(2);
        let key = Key {
            sun: Y,
            layer: 0.,
            side: SIDE[2],
        };
        camera.yaw = 0.;
        camera.pos.x = -2.95;
        let from = Grid::new(&camera, key);
        camera.pos.x = -3.05;
        let to = Grid::new(&camera, key);
        assert_eq!(to.origin[0], from.origin[0] + 1);
        let idx = 8 * WINDOW + 8;
        let cell = from.world_cell(idx);
        let a = from.job(idx, 7);
        let b = to.job(to.relative(cell).unwrap(), 7);
        assert_eq!(a.clip, b.clip);
        let [x, y] = cell.map(|c| (c as f32 + 0.5) * TILE_M);
        // Vertical sun uses the -X and +Z basis.
        let center = -X * x + Z * y;
        assert!(a.clip.transform(center).len() < 1e-5);
        let edge = center + X * (0.5 * TILE_M);
        let edge_clip = a.clip.transform(edge);
        let margin = (1. - edge_clip.x.abs()) * 0.5 * key.side as f32;
        assert!((margin - BORDER as f32).abs() < 0.001);
        assert!(a.clip.transform(center + Y).z < 0.);
    }

    #[test]
    fn neighbouring_pages_share_corner_weights_and_fade_into_holes() {
        let (cam, _, _) = fixture(0);
        let grid = Grid::new(
            &cam,
            Key {
                sun: Y,
                layer: 0.,
                side: SIDE[0],
            },
        );
        let mut pages = [None; SLOTS];
        let first = 5 * WINDOW + 5;
        for (i, n) in [first, first + 1, first + WINDOW, first + WINDOW + 1]
            .into_iter()
            .enumerate()
        {
            pages[i] = Some(Page {
                cell: grid.world_cell(n),
                #[cfg(feature = "stable_sun")]
                outer: false,
                last_used: 0,
                rendered_at: 0.,
                fade: if i == 2 { 5 } else { 15 },
                wind: false,
            });
        }
        let table = grid.table(&pages);
        let read = |q: usize| table.entries[q / 4][q % 4];
        assert_eq!(read(first) >> 16, 5 << 12);
        assert_eq!(read(first + 1) >> 16, 5 << 8);
        assert_eq!(read(first + WINDOW) >> 16, 5 << 4);
        assert_eq!(read(first + WINDOW + 1) >> 16, 5);
        assert_eq!(read(first - 1), 0);
    }

    #[test]
    fn invalidation_rejects_stale_atlas_content() {
        let (mut cam, mut frame, mut cache) = fixture(1);
        warm(&cam, &mut frame, &mut cache);
        frame.sun = Y.with(3.);
        cache.plan(&cam, &mut frame, false);
        assert_eq!(cache.stats.hits, 0);
        assert_eq!(cache.stats.resident, 2);
        cam.pos.y += 240.;
        cache.plan(&cam, &mut frame, false);
        assert_eq!(cache.stats.hits, 0);
        frame.options[0] = 3.;
        cache.plan(&cam, &mut frame, false);
        assert_eq!(cache.stats.hits, 0);
        cache.plan(&cam, &mut frame, true);
        assert_eq!(cache.stats.hits, 0);
        assert_eq!(cache.stats.resident, 4);
        frame.sun[3] = 0.;
        assert!(cache.plan(&cam, &mut frame, false).is_empty());
        assert_eq!(frame.shadow_pages.params[0], 0.);
        assert_eq!(cache.stats, Stats::default());
        frame.sun = Y.with(2.);
        cam.pos.x = f32::NAN;
        assert!(cache.plan(&cam, &mut frame, false).is_empty());
    }
    #[test]
    fn motion_and_teleports_never_alias_active_slots() {
        let (mut cam, mut frame, mut cache) = fixture(3);
        let mut evicted = 0;
        for i in 0..240 {
            let t = i as f32;
            cam.pos.x = (t * 0.015).sin() * 60.;
            cam.pos.z = if (i / 60) % 2 == 0 { 0. } else { 100. };
            cam.yaw = t * 0.03;
            let jobs = cache.plan(&cam, &mut frame, false);
            assert!(jobs.len() <= 4);
            let mut mapped = BTreeSet::new();
            for e in frame
                .shadow_pages
                .entries
                .iter()
                .flatten()
                .filter(|&&e| e != 0)
            {
                let slot = e & 255;
                assert!((1..=64).contains(&slot));
                assert!(mapped.insert(slot));
            }
            let cells = cache
                .slots
                .iter()
                .flatten()
                .map(|p| p.cell)
                .collect::<BTreeSet<_>>();
            assert_eq!(cells.len() as u32, cache.stats.resident);
            assert!(cache.stats.resident <= SLOTS as u32);
            evicted += cache.stats.evicted;
        }
        assert!(evicted > 100);
    }
    #[cfg(feature = "flora")]
    #[test]
    fn wind_redraws_are_limited_to_affected_tiles() {
        let (cam, mut frame, mut cache) = fixture(2);
        frame.sky[2] = 1.;
        let mut plants = List::new();
        plants.calls.push(crate::gpu::Draw {
            geometry: 1 + crate::scene::kind::FIR * 3,
            ..Default::default()
        });
        let empty = List::new();
        for _ in 0..25 {
            for job in cache.plan(&cam, &mut frame, false) {
                cache.track_wind(&job, if job.param[0] < 4. { &plants } else { &empty });
            }
        }
        frame.eye[3] = 2.;
        for _ in 0..2 {
            let jobs = cache.plan(&cam, &mut frame, false);
            assert_eq!(cache.stats.refreshed, 1);
            assert_eq!(jobs.len(), 1);
            assert!(jobs[0].param[0] < 4.);
        }
        assert!(cache.plan(&cam, &mut frame, false).is_empty());
    }
}
