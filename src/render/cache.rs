//! Light the projected surface samples in world space, independently of the eye.
//! Atlas geometry is static. A lamp edit invalidates its old and new extents.
//! Screen-space probes keep a separate, reprojected history.
use crate::{
    engine::Engine,
    gpu::{self, Frame, Light},
    math::{ONE, V3},
    scene::MAX_LIGHTS,
};

#[cfg(feature = "adaptive_probes")]
mod adaptive;
#[cfg(feature = "card_guides")]
mod guides;
#[cfg(feature = "card_occluders")]
pub(crate) mod occluders;
#[cfg(feature = "radiosity")]
pub mod radiosity;

const HEADER: usize = 64;
const GRID_WIDTH: u32 = 2048;
const CARDS_PER_ROW: u32 = 512;
const MAX_CARDS: u32 = 524_288;
/// Includes a 256³ address grid, the reverse map and three 2×2 material planes.
pub const MAX_BYTES: usize = HEADER + 4 * (256 * 256 * 256 + MAX_CARDS as usize * 13);
const _: () = assert!(MAX_BYTES < 96 * 1024 * 1024);

pub(super) const RELIGHT: u32 = 18;
pub(super) const TRACE: u32 = 19;
pub(super) const FILTER: u32 = 20;
#[cfg(feature = "reflections")]
pub(super) const REFLECT: u32 = 21;
pub(super) const INSPECT: u32 = 22;
pub(super) const LIT: u32 = 54;
pub(super) const RAW: u32 = 55;
pub(super) const HISTORY: u32 = 56;
#[cfg(feature = "reflections")]
pub(super) const GLOSS: u32 = 58;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Uniforms {
    origin: [f32; 4],
    shape: [f32; 4],
    flags: [f32; 4],
    lo: [f32; 4],
    hi: [f32; 4],
    #[cfg(feature = "radiosity")]
    bounce: [f32; 4],
    #[cfg(feature = "adaptive_probes")]
    adaptive: [f32; 4],
}

/// Mix weights for replacing the short-range diffuse and reflection estimates.
/// The latter is ignored in builds without the reflections module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub diffuse: f32,
    pub specular: f32,
    /// Scale captured emissive radiance to match the active light rig.
    pub emission: f32,
    /// 0 beauty, 1 screen probes, 2 traced reflections, 3 card coverage, 4 relit cards.
    pub view: u32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            diffuse: 1.,
            specular: 1.,
            emission: 1.,
            view: 0,
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub cells: [u32; 3],
    pub cards: u32,
    pub pitch: f32,
    /// Only the five persistent RGBA8 uploads, without light or probe targets.
    pub static_bytes: u32,
    pub updates: u32,
    pub relit: bool,
    pub probe_size: [u32; 2],
    pub history: bool,
    pub reflections: bool,
}

#[derive(Clone, Copy)]
struct Plane<'a> {
    width: u32,
    height: u32,
    data: &'a [u8],
}

struct Input<'a> {
    uniforms: Uniforms,
    stats: Stats,
    planes: [Plane<'a>; 5],
}

// SCCARDS2 packs a 17-bit rank into the primary's axis and occupied
// field bytes. Secondaries live at the end of the same atlas in reverse rank.
#[cfg(feature = "layered_cards")]
fn secondary_rank(record: &[u8], axis: u8) -> usize {
    ((axis as usize >> 2) << 11) | (((record[2] as usize >> 4) & 7) << 8) | record[3] as usize
}

fn decode(data: &[u8], limit: u32) -> Result<Input<'_>, &'static str> {
    if !(HEADER..=MAX_BYTES).contains(&data.len()) {
        return Err("Incomplete or oversized surface cache");
    }
    let layered = match &data[..8] {
        b"SCCARDS1" => false,
        b"SCCARDS2" if cfg!(feature = "layered_cards") => true,
        b"SCCARDS2" => return Err("SCCARDS2 requires the layered_cards module"),
        _ => return Err("Unsupported surface cache header"),
    };
    let word = |at| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let float = |at| f32::from_bits(word(at));
    let cells = [word(8), word(12), word(16)];
    let cards = word(20);
    let extras = word(40);
    if layered != (extras != 0) || extras > 131_072 || extras > cards / 2 {
        return Err("Invalid secondary surface card count");
    }
    let primary = cards - extras;
    let pitch = float(36);
    let origin = [float(24), float(28), float(32), pitch.recip()];
    if !cells.iter().all(|n| (1..=256).contains(n))
        || !(0.01..=256.).contains(&pitch)
        || data[44..HEADER].iter().any(|&v| v != 0)
        || !origin[..3]
            .iter()
            .zip(cells)
            .all(|(p, n)| (p + 0.5 * pitch * n as f32).abs() <= 1e6)
    {
        return Err("Invalid surface cache bounds");
    }
    let len = cells.iter().product::<u32>();
    if !(1..=MAX_CARDS).contains(&cards) || primary > len {
        return Err("Invalid surface card count");
    }
    let rows = cards.div_ceil(CARDS_PER_ROW);
    let grid_rows = len.div_ceil(GRID_WIDTH);
    let texels = GRID_WIDTH * grid_rows + CARDS_PER_ROW * rows * 13;
    if limit < GRID_WIDTH.max(grid_rows) || data.len() != HEADER + texels as usize * 4 {
        return Err("Unsupported or incomplete surface cache planes");
    }
    let mut rest = &data[HEADER..];
    let mut take = |width: u32, height: u32| {
        let (data, tail) = rest.split_at((width * height * 4) as usize);
        rest = tail;
        Plane {
            width,
            height,
            data,
        }
    };
    let grid = take(GRID_WIDTH, grid_rows);
    let index = take(CARDS_PER_ROW, rows);
    let mut atlas = || take(CARDS_PER_ROW * 2, rows * 2);
    let planes = [grid, index, atlas(), atlas(), atlas()];

    // Verify both directions before changing any GL state. Two cells cannot
    // target the same record. Conversely, an unused record is a bad input.
    let mut found = 0;
    #[cfg(feature = "layered_cards")]
    let mut pairs = 0;
    for (i, p) in grid.data[..len as usize * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        let pair = layered && p[2] & 128 != 0;
        let hi = if pair { p[2] & 15 } else { p[2] };
        let id = u32::from_le_bytes([p[0], p[1], hi, 0]);
        if id == 0 {
            if p[3] == 0 || pair {
                return Err("Missing distance to occupied cells");
            }
            continue;
        }
        if id > primary || (!pair && p[3] != 0) {
            return Err("Invalid surface card address");
        }
        let at = (id - 1) as usize * 4;
        let [x, y, z, axis] = std::array::from_fn(|j| index.data[at + j] as u32);
        if x >= cells[0]
            || y >= cells[1]
            || z >= cells[2]
            || axis & 3 > 2
            || (!pair && axis > 2)
            || x + cells[0] * (z + cells[2] * y) != i as u32
        {
            return Err("Invalid reverse surface card address");
        }
        #[cfg(feature = "layered_cards")]
        if pair {
            let rank = secondary_rank(p, axis as u8);
            if rank >= extras as usize {
                return Err("Invalid secondary surface card address");
            }
            let partner = 4 * (cards as usize - 1 - rank);
            if index.data[partner..partner + 3] != index.data[at..at + 3]
                || index.data[partner + 3] > 2
            {
                return Err("Invalid reverse secondary card address");
            }
            pairs += 1;
        }
        found += 1;
    }
    #[cfg(feature = "layered_cards")]
    if pairs != extras {
        return Err("Unreferenced secondary surface cards");
    }
    if found != primary {
        return Err("Unreferenced surface cards");
    }
    Ok(Input {
        stats: Stats {
            cells,
            cards,
            pitch,
            static_bytes: texels * 4,
            ..Stats::default()
        },
        uniforms: Uniforms {
            origin,
            shape: [
                cells[0] as f32,
                cells[1] as f32,
                cells[2] as f32,
                cards as f32,
            ],
            ..Uniforms::default()
        },
        planes,
    })
}

#[derive(Default, Clone, Copy, PartialEq)]
struct Sun {
    emission: f32,
    direction: [f32; 4],
    color: [f32; 4],
    #[cfg(feature = "surfaces")]
    sky: [f32; 4],
}

#[derive(Default)]
struct Lighting {
    sun: Sun,
    lamps: [Light; MAX_LIGHTS],
    count: usize,
}

impl Lighting {
    fn read(frame: &Frame, emission: f32) -> Self {
        Self {
            sun: Sun {
                emission,
                direction: frame.sun,
                color: frame.sunlight,
                #[cfg(feature = "surfaces")]
                sky: frame.sky_tint,
            },
            lamps: frame.lights,
            count: frame.options[2] as usize,
        }
    }

    fn changed(&self, before: Option<&Self>) -> Option<(V3, V3)> {
        let Some(old) = before.filter(|o| o.sun == self.sun) else {
            return Some((ONE * -2e6, ONE * 2e6));
        };
        // Querying light slots by index would invalidate a static room when
        // the eye moves and the nearest-light heap merely changes its order.
        let mut matched = [false; MAX_LIGHTS];
        let mut bounds: Option<(V3, V3)> = None;
        let mut add = |lamp: &Light| {
            let p = V3::from(&lamp.pos_radius);
            let r = ONE * lamp.pos_radius[3];
            bounds = Some(match bounds {
                Some((lo, hi)) => (lo.min(p - r), hi.max(p + r)),
                None => (p - r, p + r),
            });
        };
        for l in &self.lamps[..self.count] {
            if let Some(i) = (0..old.count).find(|&i| !matched[i] && old.lamps[i] == *l) {
                matched[i] = true;
            } else {
                add(l);
            }
        }
        for (&seen, l) in matched.iter().zip(&old.lamps[..old.count]) {
            if !seen {
                add(l);
            }
        }
        bounds
    }
}

#[derive(Default)]
pub(super) struct Plan {
    #[cfg(feature = "radiosity")]
    pub transfer: radiosity::Batch,
    pub inspect: bool,
    pub relight: bool,
    pub gather: bool,
    pub read: u32,
    pub write: u32,
    #[cfg(feature = "reflections")]
    pub reflect: bool,
}

#[derive(Default)]
pub(crate) struct State {
    #[cfg(feature = "adaptive_probes")]
    adaptive: adaptive::Planner,
    #[cfg(feature = "radiosity")]
    solver: radiosity::Solver,
    #[cfg(feature = "card_occluders")]
    pub(super) occluders: occluders::Occluders,
    uniforms: Uniforms,
    config: Config,
    stats: Stats,
    last: Option<Lighting>,
    #[cfg(all(feature = "triangle_trace", feature = "transport_links"))]
    mesh_active: bool,
    phase: u32,
}

impl State {
    #[cfg(feature = "render_graph")]
    pub(super) fn diagnostic(&self) -> f32 {
        self.config.view as f32
    }

    pub(super) fn empty() -> Self {
        for slot in 49..=53 {
            gpu::upload_rgba8(slot, 1, 1, &[0; 4]);
        }
        // Keep incomplete samplers out of the pipeline, including on WebGL
        // implementations that validate both arms of a uniform branch.
        gpu::target(LIT, 1, 1, gpu::COLOR8);
        #[cfg(feature = "radiosity")]
        radiosity::Solver::release();
        for id in RAW..=HISTORY + 1 {
            gpu::target(id, 1, 1, gpu::COLOR);
        }
        #[cfg(feature = "reflections")]
        gpu::target(GLOSS, 1, 1, gpu::COLOR);
        Self::default()
    }

    pub(super) fn plan(&mut self, frame: &mut Frame, reset: bool) -> Plan {
        let mut plan = Plan {
            read: HISTORY + 1 - self.phase % 2,
            write: HISTORY + self.phase % 2,
            ..Plan::default()
        };
        let settings = self.config;
        let q = frame.options[0] as u32;
        let prev_size = self.stats.probe_size;
        self.stats.probe_size = [0; 2];
        self.stats.relit = false;
        self.stats.history = false;
        self.stats.reflections = false;
        #[cfg(feature = "radiosity")]
        self.solver.idle();
        if self.stats.cards == 0 || q == 0 {
            #[cfg(feature = "transport_links")]
            self.solver.links.suspend();
            #[cfg(feature = "adaptive_probes")]
            self.adaptive.idle();
            self.phase = 0;
            return plan;
        }
        plan.inspect = settings.view != 0 && frame.debug[0] == 0.;
        plan.gather = (settings.diffuse > 0. && frame.effects[1] > 0.)
            || (plan.inspect && settings.view == 1);
        #[cfg(feature = "reflections")]
        {
            plan.reflect =
                (settings.specular > 0. && q >= 2) || (plan.inspect && settings.view == 2);
            self.stats.reflections = plan.reflect;
        }
        #[cfg(feature = "adaptive_probes")]
        if !plan.gather {
            self.adaptive.idle();
        }
        if !plan.gather && !self.stats.reflections && !plan.inspect {
            #[cfg(feature = "transport_links")]
            self.solver.links.suspend();
            self.phase = 0;
            return plan;
        }
        let lighting = Lighting::read(frame, settings.emission);
        let change = lighting.changed(self.last.as_ref());
        #[cfg(all(feature = "radiosity", feature = "card_occluders"))]
        let moved = self.occluders.moved();
        #[cfg(all(feature = "radiosity", not(feature = "card_occluders")))]
        let moved = false;
        #[cfg(feature = "transport_links")]
        {
            #[cfg(feature = "card_occluders")]
            let dynamic_hits = self.occluders.needs_hit_lighting();
            #[cfg(not(feature = "card_occluders"))]
            let dynamic_hits = false;
            // Links encode card addresses. A triangle hit is not representable.
            #[cfg(feature = "triangle_trace")]
            let dynamic_hits = dynamic_hits || self.mesh_active;
            self.solver.links.observe(&lighting, moved, dynamic_hits);
        }
        #[cfg(feature = "card_occluders")]
        let (change, reset) =
            self.occluders
                .synchronize(&lighting, self.stats.pitch, change, reset);
        let mut u = self.uniforms;
        #[cfg(feature = "radiosity")]
        let reset = {
            plan.transfer = self
                .solver
                .update(self.stats.cards, q, change.is_some() || moved);
            let stats = self.solver.status();
            u.bounce = [stats.visible as f32, stats.rays_per_card as f32, 0., 0.];
            reset || plan.transfer.changed
        };
        if let Some((lo, hi)) = change {
            self.last = Some(lighting);
            plan.relight = true;
            self.stats.relit = true;
            self.stats.updates = self.stats.updates.saturating_add(1);
            u.lo = lo.with(0.);
            u.hi = hi.with(0.);
        }
        // Probe spacing is measured in render pixels, independently of output scale.
        let step = [0, 12, 10, 8][q as usize];
        let [w, h] = [frame.size[0] as u32, frame.size[1] as u32];
        if plan.gather {
            let size = [w.div_ceil(step), h.div_ceil(step)];
            #[cfg(not(feature = "adaptive_probes"))]
            if size != prev_size {
                for id in RAW..=HISTORY + 1 {
                    gpu::target(id, size[0], size[1], gpu::COLOR);
                }
            }
            self.stats.probe_size = size;
            self.stats.history = !reset && prev_size == size && self.phase != 0;
            #[cfg(feature = "adaptive_probes")]
            {
                u.adaptive = self.adaptive.layout(
                    size,
                    size != prev_size,
                    q,
                    self.stats.history && !plan.relight,
                );
            }
            self.phase = self.phase.wrapping_add(1);
        } else {
            self.phase = 0;
        }
        #[cfg(feature = "reflections")]
        if plan.reflect {
            gpu::target(GLOSS, w / 2, h / 2, gpu::COLOR);
        }
        u.flags = [
            if plan.gather { settings.diffuse } else { 0. },
            if self.stats.reflections {
                settings.specular
            } else {
                0.
            },
            step as f32,
            if !self.stats.history {
                0.
            } else if plan.relight {
                0.48
            } else {
                0.89
            },
        ];
        u.lo[3] = settings.emission;
        u.hi[3] = settings.view as f32;
        frame.cards = u;
        plan
    }
}

impl Engine {
    /// Install a complete static capture. Uploads are synchronous. If validation
    /// fails the previous geometry, lighting, and temporal history remain live.
    pub fn set_surface_cache(&mut self, data: Option<&[u8]>) -> Result<(), &'static str> {
        let Some(bytes) = data else {
            self.clear_surface_cache();
            return Ok(());
        };
        let input = decode(bytes, gpu::max_texture_size())?;
        #[cfg(feature = "card_guides")]
        guides::upload(&input);
        for (i, image) in input.planes.iter().enumerate() {
            gpu::upload_rgba8(49 + i as u32, image.width, image.height, image.data);
        }
        gpu::target(
            LIT,
            input.planes[2].width,
            input.planes[2].height,
            gpu::COLOR8,
        );
        self.renderer.cache = State {
            #[cfg(feature = "radiosity")]
            solver: self.renderer.cache.solver.detached(),
            #[cfg(feature = "adaptive_probes")]
            adaptive: self.renderer.cache.adaptive.detached(),
            #[cfg(all(feature = "triangle_trace", feature = "transport_links"))]
            mesh_active: self.renderer.cache.mesh_active,
            uniforms: input.uniforms,
            stats: input.stats,
            config: self.renderer.cache.config,
            ..State::default()
        };
        self.renderer.reset = true;
        Ok(())
    }

    pub fn configure_surface_cache(&mut self, config: Config) -> Result<(), &'static str> {
        if !(0.0..=1.0).contains(&config.diffuse)
            || !(0.0..=1.0).contains(&config.specular)
            || !(0.0..=128.).contains(&config.emission)
            || config.view > 4
            || (config.view == 2 && !cfg!(feature = "reflections"))
        {
            return Err("Invalid surface cache mix or diagnostic mode");
        }
        if self.renderer.cache.config != config {
            self.renderer.cache.config = config;
            self.renderer.reset = true;
        }
        Ok(())
    }
    pub fn surface_cache_stats(&self) -> Stats {
        self.renderer.cache.stats
    }
    #[cfg(feature = "triangle_trace")]
    pub fn trace_overlay_changed(&mut self, _active: bool) {
        let state = &mut self.renderer.cache;
        state.phase = 0;
        state.last = None;
        #[cfg(feature = "transport_links")]
        {
            state.mesh_active = _active;
            state.solver.links.suspend();
        }
        self.renderer.reset = true;
    }
    pub(crate) fn clear_surface_cache(&mut self) {
        if self.renderer.cache.stats.cards > 0 {
            #[cfg(feature = "radiosity")]
            let solver = self.renderer.cache.solver.detached();
            #[cfg(feature = "adaptive_probes")]
            let adaptive = self.renderer.cache.adaptive.detached();
            #[cfg(all(feature = "triangle_trace", feature = "transport_links"))]
            let active = self.renderer.cache.mesh_active;
            self.renderer.cache = State::empty();
            #[cfg(all(feature = "triangle_trace", feature = "transport_links"))]
            {
                self.renderer.cache.mesh_active = active;
            }
            #[cfg(feature = "adaptive_probes")]
            {
                self.renderer.cache.adaptive = adaptive;
            }
            #[cfg(feature = "radiosity")]
            {
                self.renderer.cache.solver = solver;
            }
            self.renderer.reset = true;
        }
    }
}

#[cfg(test)]
mod tests;
