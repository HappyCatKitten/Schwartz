//! Two independently snapped clip levels. Both use the normal voxel rasterizer,
//! light/shadow evaluator, probe solver and a single existing texture binding.
use super::*;
use grid::{index, xyz, EMPTY, SOLID};

const RATIO: f32 = 4.;
const MIN_LIMIT: u32 = 32;
const MAX_LIMIT: u32 = 16_384;

/// Per-region counters after the last draw. A region can still need probe
/// work once all surface sources have been refreshed.
#[derive(Clone, Copy, Default, Debug)]
pub struct RegionStats {
    pub origin: V3,
    pub spacing: f32,
    pub occupied: u32,
    pub active: u32,
    pub limit: u32,
    pub relit: u32,
    pub fresh: u32,
    pub visible: u32,
    pub queued: u32,
    pub queued_visible: u32,
    pub oldest: u32,
    pub slices: u32,
    pub rays: u32,
    pub retained: u32,
    pub scrolled: bool,
    pub cold: bool,
}

impl Field {
    /// Follow the eye with a fine and a four-times coarser layer. The limit
    /// counts two-sided source evaluations across both layers per update.
    /// Calling configure() explicitly restores the single-field path.
    pub fn configure_stream(
        &mut self,
        spacing: f32,
        maps: &[u8],
        limit: u32,
    ) -> Result<(), &'static str> {
        if !(0.125..=1.).contains(&spacing) || !(MIN_LIMIT..=MAX_LIMIT).contains(&limit) {
            return Err("Invalid radiance stream spacing or surface budget");
        }
        self.configure(None, spacing, maps)?;
        self.rewind();
        // Keep mesh and material data shared, release the dormant single
        // field's probes and grids before allocating two streaming levels.
        self.fixed = Grid::default();
        self.live = Grid::default();
        self.transport = Transport::default();
        self.atlas = vec![0; 4];
        self.needs_upload = true;
        self.regions = Some(Box::new(Regions::new(limit)));
        Ok(())
    }

    /// Near first, then far. None means single-field mode.
    pub fn region_stats(&self) -> Option<[RegionStats; 2]> {
        self.regions
            .as_ref()
            .map(|r| r.layers.each_ref().map(|l| l.stats))
    }
}

pub(super) struct Regions {
    layers: [Layer; 2],
    atlas: Vec<u8>,
    needs_upload: bool,
}

impl Regions {
    fn new(limit: u32) -> Self {
        Self {
            layers: [limit - limit / 3, limit / 3].map(|budget| Layer {
                stats: RegionStats {
                    limit: budget,
                    ..RegionStats::default()
                },
                ..Layer::default()
            }),
            atlas: vec![0; STREAM_BYTES],
            needs_upload: true,
        }
    }

    pub(super) fn clear_ground(&mut self) {
        for layer in &mut self.layers {
            layer.heights = Heights::default();
        }
    }

    pub(super) fn ground(&mut self, ground: &Ground, eye: V3, spacing: f32) {
        for (layer, pitch) in self.layers.iter_mut().zip(pitches(spacing)) {
            let b = Basis::new(eye, pitch, None);
            if layer.heights.sync(ground, b) && layer.basis == b {
                layer.terrain_dirty = true;
            }
        }
    }

    pub(super) fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.reset();
        }
        self.atlas.fill(0);
        self.needs_upload = true;
    }

    pub(super) fn begin(&mut self) {
        for layer in &mut self.layers {
            let s = &mut layer.stats;
            s.relit = 0;
            s.fresh = 0;
            s.visible = 0;
            s.rays = 0;
            s.retained = 0;
            s.cold = false;
            s.scrolled = false;
        }
    }

    pub(super) fn bind(&self, frame: &mut Frame) {
        let [near, far] = &self.layers;
        if near.stats.occupied > 0 || far.stats.occupied > 0 {
            frame.radiance = near.basis.origin.with(near.basis.inv);
        }
    }

    fn write_header(&mut self) {
        let [near, far] = &self.layers;
        // The global uniform block already fills the WebGL 2 minimum in
        // an all-features build. Both origins are snapped to integer fine
        // cells. One RGBA8 texel carries their difference and occupancy.
        let delta = (near.basis.origin - far.basis.origin) * near.basis.inv;
        let [x, y, z] = delta.array().map(|n| n.round() as u8);
        let mask = u8::from(near.stats.occupied > 0) | (u8::from(far.stats.occupied > 0) << 1);
        self.atlas[2 * ATLAS_BYTES..2 * ATLAS_BYTES + 4].copy_from_slice(&[x, y, z, mask]);
    }

    pub(super) fn update(&mut self, field: &mut Field, frame: &mut Frame) {
        let changed = field.rebuild
            || field.next_fixed != field.fixed_items
            || field.next_live != field.live_items;
        if changed {
            std::mem::swap(&mut field.fixed_items, &mut field.next_fixed);
            std::mem::swap(&mut field.live_items, &mut field.next_live);
        }
        field.rebuild = false;
        let light = Lighting::from_frame(frame);
        let mut stats = Stats {
            updates: field.stats.updates,
            rasterizations: field.stats.rasterizations,
            bytes: self.atlas.len() as u32,
            ..Stats::default()
        };
        for ((layer, pitch), atlas) in self
            .layers
            .iter_mut()
            .zip(pitches(field.spacing))
            .zip(self.atlas.as_chunks_mut::<ATLAS_BYTES>().0)
        {
            let b = Basis::new(V3::from(&frame.eye), pitch, None);
            let redraw = if changed || layer.basis != b || layer.terrain_dirty {
                stats.rasterizations = stats.rasterizations.wrapping_add(1);
                layer.raster(field, b)
            } else {
                false
            };
            stats.updated |= layer.advance(atlas, &light, frame, redraw);
            let s = &layer.stats;
            stats.active += s.active;
            stats.occupied += s.occupied;
            stats.rays += s.rays;
            stats.pending = stats.pending.max(s.queued.div_ceil(s.limit) + s.slices);
        }
        self.bind(frame);
        if stats.updated {
            self.write_header();
            self.needs_upload = true;
            stats.updates = stats.updates.wrapping_add(1);
        }
        field.stats = stats;
    }

    pub(super) fn upload(&mut self) -> Option<(u32, u32, &[u8])> {
        std::mem::take(&mut self.needs_upload).then_some((
            WIDTH as u32,
            (2 * HEIGHT + 1) as u32,
            &self.atlas,
        ))
    }

    pub(super) fn sample(&self, point: V3, n: V3) -> Sample {
        let [near, far] = &self.layers;
        let sample = |layer: &Layer| {
            if layer.stats.occupied == 0 {
                return Sample::default();
            }
            layer.transport.sample(layer.basis.grid(point), n)
        };
        let a = sample(near);
        let b = sample(far);
        // Keep the fine grid's wall rejection inside its coverage. Replacing
        // locally rejected probes with a coarse probe can leak through a wall.
        let p = near.basis.grid(point);
        let coverage = if near.stats.occupied > 0 {
            smooth(
                2.5,
                6.5,
                p.min(v(XN as f32, YN as f32, ZN as f32) - p)
                    .min_component(),
            )
        } else {
            0.
        };
        let wa = a.confidence;
        let wb = b.confidence * (1. - coverage);
        let confidence = wa + wb;
        let inv = confidence.max(0.0001).recip();
        Sample {
            bounce: (a.bounce * wa + b.bounce * wb) * inv,
            sky: (a.sky * wa + b.sky * wb) * inv,
            confidence,
        }
    }
}

fn pitches(spacing: f32) -> [f32; 2] {
    let fine = if spacing.is_finite() {
        spacing.clamp(0.125, 1.)
    } else {
        0.5
    };
    [fine, fine * RATIO]
}

#[derive(Default, Copy, Clone)]
struct Ticket {
    age: u16,
    new: bool,
}

#[derive(Default)]
struct Layer {
    basis: Basis,
    heights: Heights,
    terrain_dirty: bool,
    grid: Grid,
    next: Grid,
    transport: Transport,
    light: Option<Lighting>,
    stats: RegionStats,
    tickets: Vec<Ticket>,
    previous: Vec<Ticket>,
    matches: Vec<Option<usize>>,
    work: Vec<(std::cmp::Reverse<u32>, u16, usize, bool)>,
    phase: usize,
    groups: usize,
}

impl Layer {
    fn reset(&mut self) {
        self.basis = Basis::default();
        self.light = None;
        self.transport = Transport::default();
        self.stats = RegionStats {
            limit: self.stats.limit,
            ..RegionStats::default()
        };
        self.tickets.clear();
        self.phase = 0;
    }

    fn raster(&mut self, field: &mut Field, b: Basis) -> bool {
        self.terrain_dirty = false;
        self.next.reset();
        self.heights.raster(&mut self.next, b);
        for items in [&field.environment, &field.fixed_items, &field.live_items] {
            field.geometry.raster(&mut self.next, items, b);
        }
        let offset = (b.origin - self.basis.origin) * b.inv;
        let delta = offset.array().map(|d| d.round() as isize);
        let moving = self.basis != b;
        let overlaps = self.light.is_some()
            && self.basis.inv == b.inv
            && offset.abs().max_component() <= 8.001
            && offset.array().iter().all(|d| (d - d.round()).abs() < 0.001)
            && delta.iter().all(|d| d % 2 == 0);
        let s = &mut self.stats;
        s.origin = b.origin;
        s.spacing = b.inv.recip();
        s.occupied = self.next.faces.len() as u32;
        s.cold = !overlaps;
        s.scrolled = overlaps && moving;

        // Any changed blocker may affect distant sun or local-light rays.
        // Changes to surface colour alone only require relighting that cell.
        let mut shadows = !overlaps
            || moving
            || self
                .grid
                .cells
                .iter()
                .zip(&self.next.cells)
                .any(|(&old, &new)| {
                    old != new && (old == EMPTY || new == EMPTY || old >= SOLID || new >= SOLID)
                });
        self.matches.clear();
        for cell in &self.next.faces {
            let from = if overlaps {
                previous_index(cell.ptr, delta, &self.grid).filter(|&i| {
                    let old = &self.grid.faces[i];
                    let blocker = old.normal != cell.normal || old.casts != cell.casts;
                    shadows |= blocker;
                    !blocker && old.color == cell.color
                })
            } else {
                None
            };
            s.retained += u32::from(from.is_some());
            self.matches.push(from);
        }
        // An edited actor may have stayed outside this layer. In particular
        // an unrelated animation cannot keep a stationary volume unsettled.
        if !shadows && s.retained == s.occupied && self.grid.faces.len() == self.next.faces.len() {
            return false;
        }
        std::mem::swap(&mut self.previous, &mut self.tickets);
        self.tickets.clear();
        self.tickets.extend(self.matches.iter().map(|from| {
            let mut ticket = from.map_or(Ticket { age: 1, new: true }, |i| self.previous[i]);
            if shadows {
                ticket.age = ticket.age.max(1);
            }
            ticket
        }));
        self.basis = b;
        std::mem::swap(&mut self.grid, &mut self.next);
        if self.grid.faces.is_empty() {
            self.light = None;
            self.transport = Transport::default();
            self.stats.active = 0;
            self.stats.queued = 0;
            self.stats.queued_visible = 0;
            self.stats.slices = 0;
            self.stats.oldest = 0;
            return true;
        }
        if s.cold {
            self.transport = Transport::default();
            self.phase = 0;
        } else if s.scrolled {
            self.transport.scroll(delta.map(|d| d / 2));
        }
        self.transport.remap_sources(&self.grid, &self.matches);
        self.transport.invalidate(&self.grid);
        true
    }

    fn schedule(&mut self, frame: &Frame, light: &Lighting, changed: bool) {
        let s = &mut self.stats;
        s.queued_visible = 0;
        s.oldest = 0;
        self.work.clear();
        let eye = V3::from(&frame.eye);
        for (i, (ticket, cell)) in self.tickets.iter_mut().zip(&self.grid.faces).enumerate() {
            if ticket.age == 0 && !changed {
                continue;
            }
            let p = self.basis.world(cell.center());
            if changed && self.light.as_ref().is_none_or(|old| light.affects(old, p)) {
                ticket.age = ticket.age.max(1);
            }
            if ticket.age == 0 {
                continue;
            }
            let seen = in_frustum(frame.clip, p);
            s.queued_visible += u32::from(seen);
            // After at most eight ticks even an unseen old face outranks
            // any just-arrived one. Deterministic cell order breaks ties.
            let priority = 4 * u32::from(seen) + 2 * u32::from(ticket.new) + u32::from(ticket.age);
            let d = ((p - eye).len2() * 8.).min(4095.) as u32;
            self.work
                .push((std::cmp::Reverse(priority), d as u16, i, seen));
        }

        let n = (s.limit as usize).min(self.work.len());
        if n < self.work.len() {
            self.work.select_nth_unstable(n);
        }
        for &(_, _, i, seen) in &self.work[..n] {
            let ticket = std::mem::take(&mut self.tickets[i]);
            s.fresh += u32::from(ticket.new);
            s.visible += u32::from(seen);
        }
        for &(_, _, i, _) in &self.work[n..] {
            let t = &mut self.tickets[i];
            s.oldest = s.oldest.max(t.age.into());
            t.age = t.age.saturating_add(1);
        }
        s.queued = (self.work.len() - n) as u32;
        self.work.truncate(n);
        s.relit = n as u32;
        s.queued_visible -= s.visible;
        if n > 0 {
            self.transport
                .relight(&self.grid, self.basis, light, self.work.iter().map(|v| v.2));
        }
        if changed {
            self.light = Some(light.clone());
        }
    }

    fn advance(&mut self, atlas: &mut [u8], light: &Lighting, frame: &Frame, redraw: bool) -> bool {
        if self.grid.faces.is_empty() {
            if redraw {
                atlas.fill(0);
            }
            return redraw;
        }
        let groups = match frame.options[0] as u32 {
            0 => 8,
            1 => 6,
            2 => 4,
            _ => 3,
        };
        let illumination = self.light.as_ref() != Some(light);
        if !redraw
            && !illumination
            && self.groups == groups
            && self.stats.queued == 0
            && self.stats.slices == 0
        {
            return false;
        }
        if redraw || illumination || self.stats.queued > 0 {
            self.schedule(frame, light, illumination);
        }
        let s = &mut self.stats;
        if redraw || s.relit > 0 || self.groups != groups {
            self.phase %= groups;
            self.groups = groups;
            s.slices = groups as u32;
        }
        // A light wholly outside this level induces no probe or upload work.
        if s.slices == 0 {
            return false;
        }
        let (start, stride) = if s.cold {
            s.slices = if s.queued == 0 { 0 } else { groups as u32 };
            (0, 1)
        } else {
            s.slices -= 1;
            (self.phase, groups)
        };
        s.rays = self
            .transport
            .solve(&self.grid, atlas, start, stride, s.slices == 0);
        self.phase = (self.phase + 1) % groups;
        s.active = self.transport.active();
        true
    }
}

fn previous_index(ptr: u16, delta: [isize; 3], grid: &Grid) -> Option<usize> {
    let pos = xyz(ptr.into());
    let [x, y, z] = std::array::from_fn(|i| (pos[i] as isize + delta[i]) as usize);
    if x >= XN || y >= YN || z >= ZN {
        return None;
    }
    let old = grid.cells[index(x, y, z)];
    (old > EMPTY && old < SOLID).then(|| (old - 1) as usize)
}

fn in_frustum(clip: M4, point: V3) -> bool {
    let w = V3::from(&clip.row(3)).dot(point) + clip.0[15];
    w > 0. && clip.transform(point).abs().max_component() <= w
}
