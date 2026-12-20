//! A world-space cache of diffuse irradiance and local reflection sources.
//!
//! The camera moves through a snapped volume of surface voxels. Static
//! geometry and ray visibility are reused until they change. A moving source
//! only needs relighting. A moving blocker also refreshes ray intersections.
//! All transport is computed in Rust from scene geometry, independently of
//! the screen buffers and of the graphics API.
use crate::{
    gpu::Frame,
    math::*,
    mesh::Mesh,
    scene::{kind::*, Actor, Scatter, Scene, Surface},
    terrain::Ground,
};
#[cfg(feature = "surfaces")]
mod atlas;
#[cfg(any(
    feature = "card_guides",
    all(feature = "surfaces", feature = "levels", not(target_arch = "wasm32"))
))]
pub(crate) mod card_energy;
#[cfg(all(feature = "surfaces", feature = "levels", not(target_arch = "wasm32")))]
pub mod cards;
mod grid;
mod trace;
#[cfg(feature = "radiance_stream")]
mod volume;
use grid::{Geometry, Grid, Heights, Item};
use trace::{Lighting, Transport};
#[cfg(feature = "radiance_stream")]
pub use volume::RegionStats;

/// Surface grid in X, Y, Z order, in cells. One probe per 2³ cells.
pub const GRID: [usize; 3] = [48, 24, 48];
const XN: usize = GRID[0];
const YN: usize = GRID[1];
const ZN: usize = GRID[2];
const PROBES: usize = XN * YN * ZN / 8;
/// One atlas. Surface radiance occupies the upper band and directional
/// irradiance the remaining six bands. See shaders/radiance.glsl.
pub const WIDTH: usize = XN * 6;
pub const HEIGHT: usize = ZN * 4 + 6 * (ZN / 2);
pub(crate) const ATLAS_BYTES: usize = WIDTH * HEIGHT * 4;
#[cfg(any(feature = "radiance_stream", feature = "stream_budget"))]
const STREAM_BYTES: usize = ATLAS_BYTES * 2 + WIDTH * 4;
/// Match the largest runtime mode in this build. Switching between one
/// and two levels must not violate an already accepted shared budget.
#[cfg(feature = "stream_budget")]
pub(crate) const RESERVED_BYTES: u32 = if cfg!(feature = "radiance_stream") {
    STREAM_BYTES as u32
} else {
    ATLAS_BYTES as u32
};
const VOXEL_BYTES: usize = WIDTH * ZN * 4 * 4;

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    /// Probes not buried in geometry.
    pub active: u32,
    /// Occupied surface voxels, excluding underground cells.
    pub occupied: u32,
    /// Whether this frame produced a new light field.
    pub updated: bool,
    /// Total field updates since the last reset.
    pub updates: u32,
    /// Last atlas size in bytes.
    pub bytes: u32,
    /// Probe visibility rays traced this frame, excluding direct shadows.
    pub rays: u32,
    /// Number of update slices until convergence if the scene stays still.
    pub pending: u32,
    /// Static and transient geometry rasterizations since the last reset.
    pub rasterizations: u32,
}

/// A CPU query with the same units as the fragment shader cache.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// Incident diffuse light divided by π. Multiply by diffuse reflectance.
    pub bounce: V3,
    /// Fraction of the cosine-weighted hemisphere which reaches open space.
    pub sky: f32,
    /// Confidence after volume edge and occupancy rejection.
    pub confidence: f32,
}

/// One field per renderer. All large arrays are lazy and the empty scene
/// needs only a one-pixel placeholder for WebGL sampler completeness.
pub struct Field {
    #[cfg(feature = "stream_budget")]
    pub(crate) defer: bool,
    pub enabled: bool,
    /// Surface voxel size in world metres. Effective range 0.125 to 4.0.
    /// The default volume spans 24 m × 12 m × 24 m.
    pub spacing: f32,
    anchor: Option<V3>,
    pub stats: Stats,
    heights: Heights,
    environment: Vec<Item>,
    #[cfg(feature = "partition")]
    partition: Vec<Item>,
    geometry: Geometry,
    #[cfg(feature = "radiance_stream")]
    regions: Option<Box<volume::Regions>>,
    fixed: Grid,
    live: Grid,
    fixed_items: Vec<Item>,
    live_items: Vec<Item>,
    next_fixed: Vec<Item>,
    next_live: Vec<Item>,
    transport: Transport,
    lights: Option<Lighting>,
    atlas: Vec<u8>,
    needs_upload: bool,
    rebuild: bool,
    basis: Basis,
    phase: usize,
    groups: usize,
}
#[derive(Clone, Copy, PartialEq, Default)]
struct Basis {
    origin: V3,
    inv: f32,
}
impl Basis {
    fn new(pos: V3, spacing: f32, anchor: Option<V3>) -> Self {
        let h = if spacing.is_finite() {
            spacing.clamp(0.125, 4.)
        } else {
            0.5
        };
        if let Some(center) = anchor {
            return Self {
                origin: center - v(XN as f32, YN as f32, ZN as f32) * (0.5 * h),
                inv: h.recip(),
            };
        }
        let snap = |value: f32, extent| {
            let value = if value.is_finite() { value } else { 0. };
            ((value / (4. * h)).round() * 4. - extent as f32 * 0.5) * h
        };
        Self {
            origin: v(snap(pos.x, XN), snap(pos.y, YN), snap(pos.z, ZN)),
            inv: h.recip(),
        }
    }
    fn grid(self, p: V3) -> V3 {
        (p - self.origin) * self.inv
    }
    fn world(self, p: V3) -> V3 {
        self.origin + p / self.inv
    }
}
impl Field {
    pub fn new(scene: &Scene) -> Self {
        let mut field = Self {
            #[cfg(feature = "stream_budget")]
            defer: false,
            enabled: true,
            spacing: 0.5,
            anchor: None,
            stats: Stats::default(),
            heights: Heights::default(),
            environment: Vec::new(),
            #[cfg(feature = "partition")]
            partition: Vec::new(),
            geometry: Geometry::default(),
            #[cfg(feature = "radiance_stream")]
            regions: None,
            fixed: Grid::default(),
            live: Grid::default(),
            fixed_items: Vec::new(),
            live_items: Vec::new(),
            next_fixed: Vec::new(),
            next_live: Vec::new(),
            transport: Transport::default(),
            lights: None,
            atlas: vec![0; 4],
            needs_upload: true,
            rebuild: true,
            basis: Basis::default(),
            phase: 0,
            groups: 1,
        };
        field.set_scene(scene);
        field
    }
    /// Configure an exact, stationary field centre or follow the camera
    /// with `None`. Spacing is in world metres. Invalid input leaves the
    /// previous field, including pending work and uploads, untouched.
    ///
    /// An empty table clears the surface maps. With `surfaces` enabled,
    /// supply two little-endian u32 values (power-of-two side 1..=64 and
    /// number of materials 1..=1024), then one record per material in
    /// style - 32 order. Each record holds eight little-endian f32 values
    /// (UV scale X/Y, emission gain, alpha cutoff, linear base RGB and
    /// metallic factor) then side² texels of 8 bytes each (linear
    /// albedo RGB, metallic, linear emission RGB, coverage, all UNORM8)
    /// in row-major UV0 order. Maximum table length is 8 MiB.
    pub fn configure(
        &mut self,
        center: Option<V3>,
        spacing: f32,
        maps: &[u8],
    ) -> Result<(), &'static str> {
        if !(0.125..=4.).contains(&spacing)
            || center.is_some_and(|p| !p.finite() || p.abs().max_component() > 1_000_000.)
        {
            return Err("Invalid radiance volume");
        }
        #[cfg(feature = "surfaces")]
        {
            let layers = atlas::Maps::parse(maps)?;
            if self.geometry.maps != layers {
                self.geometry.maps = layers;
                self.rebuild = true;
            }
        }
        #[cfg(not(feature = "surfaces"))]
        if !maps.is_empty() {
            return Err("Radiance maps require the surfaces module");
        }
        #[cfg(feature = "radiance_stream")]
        if self.regions.take().is_some() {
            self.rewind();
        }
        if self.anchor != center || self.spacing != spacing {
            // A change of lattice must not scroll fractional cell offsets.
            self.rebuild = true;
            self.anchor = center;
            self.spacing = spacing;
        }
        Ok(())
    }
    /// Invalidate cached intersections after a level or terrain edit.
    /// Uploaded custom assets stay registered until clear_custom().
    pub fn set_scene(&mut self, scene: &Scene) {
        self.heights = Heights::default();
        #[cfg(feature = "radiance_stream")]
        if let Some(regions) = &mut self.regions {
            regions.clear_ground();
        }
        self.environment.clear();
        self.ground(&scene.ground, scene.camera.pos);
        self.rewind();
    }
    /// Sample only the terrain under the current volume, on grid crossings.
    pub fn ground(&mut self, ground: &Ground, eye: V3) {
        if self.enabled {
            #[cfg(feature = "radiance_stream")]
            if let Some(regions) = &mut self.regions {
                regions.ground(ground, eye, self.spacing);
                return;
            }
            let basis = Basis::new(eye, self.spacing, self.anchor);
            if self.heights.sync(ground, basis) && self.basis == basis {
                self.rebuild = true;
            }
        }
    }
    /// Include large scatter objects. Thin alpha-tested grass is too fine
    /// for the grid and would become an opaque wall, so omit those cards.
    pub fn set_environment(&mut self, items: &[Scatter]) {
        self.environment.clear();
        self.environment
            .extend(items.iter().filter_map(Item::scatter));
        self.rebuild = true;
    }
    /// Only resident, solid near-field surfaces feed the local light grid.
    #[cfg(feature = "partition")]
    pub fn set_partition(&mut self, actors: &[Actor]) {
        self.partition.clear();
        self.partition.extend(
            actors
                .iter()
                .filter_map(|a| Item::actor(a, None, None).map(|p| p.1)),
        );
        self.rebuild = true;
    }
    /// Register the actual mesh for an instanced custom actor.
    pub fn custom(&mut self, kind: u32, mesh: &Mesh) {
        if (CUSTOM..CUSTOM + 256).contains(&kind) {
            self.geometry.insert(kind, mesh);
            self.rebuild = true;
        }
    }
    pub fn clear_custom(&mut self) {
        self.geometry.clear_custom();
        self.anchor = None;
        self.rebuild = true;
    }
    pub fn rewind(&mut self) {
        #[cfg(feature = "radiance_stream")]
        if let Some(regions) = &mut self.regions {
            regions.reset();
        }
        self.stats = Stats::default();
        self.phase = 0;
        self.rebuild = true;
        self.lights = None;
    }
    /// The first frame resolves all probes. During motion the most recent
    /// geometry is always available to reflection rays, while probe work
    /// is spread across a bounded number of interleaved slices.
    pub fn update(
        &mut self,
        actors: &[Actor],
        transforms: &[(V3, Quat)],
        hidden: &[bool],
        frame: &mut Frame,
    ) {
        self.stats.updated = false;
        self.stats.rays = 0;
        frame.radiance = [0.; 4];
        #[cfg(feature = "radiance_stream")]
        {
            if let Some(regions) = &mut self.regions {
                regions.begin();
            }
        }
        if !self.enabled {
            return;
        }
        // Keep the previous atlas and its original world transform together.
        // On a cold start or discontinuity, the ordinary sky remains available.
        #[cfg(feature = "stream_budget")]
        if self.defer {
            #[cfg(feature = "radiance_stream")]
            if let Some(regions) = &mut self.regions {
                regions.bind(frame);
                return;
            }
            if self.lights.is_some() && self.stats.bytes > 0 {
                frame.radiance = self.basis.origin.with(self.basis.inv);
            }
            return;
        }
        let basis = Basis::new(V3::from(&frame.eye), self.spacing, self.anchor);
        self.next_fixed.clear();
        self.next_live.clear();
        let preview_time = transforms.is_empty().then_some(frame.eye[3]);
        for (i, a) in actors.iter().enumerate() {
            // Thin transmissive surfaces do not occupy opaque grid cells.
            if hidden.get(i) == Some(&true) || !a.is_visible() || a.flags & crate::scene::GLASS != 0
            {
                continue;
            }
            if let Some((moving, item)) = Item::actor(a, transforms.get(i).copied(), preview_time) {
                if moving {
                    self.next_live.push(item);
                } else {
                    self.next_fixed.push(item);
                }
            }
        }
        #[cfg(feature = "partition")]
        self.next_fixed.extend_from_slice(&self.partition);
        #[cfg(feature = "radiance_stream")]
        if let Some(mut regions) = self.regions.take() {
            regions.update(self, frame);
            self.regions = Some(regions);
            return;
        }
        let shift = (basis.origin - self.basis.origin) * (0.5 * basis.inv);
        // Keep probes at the same world positions when the volume moves a
        // small distance. Larger camera jumps resolve a new field immediately.
        let scroll = !self.rebuild
            && self.basis.inv == basis.inv
            && self.basis != basis
            && shift.abs().max_component() <= 4.001;
        let fresh = self.rebuild || self.basis != basis;
        self.rebuild = false;
        self.basis = basis;
        let change_fixed = fresh || self.next_fixed != self.fixed_items;
        if change_fixed {
            std::mem::swap(&mut self.next_fixed, &mut self.fixed_items);
        }
        let change_live = change_fixed || self.next_live != self.live_items;
        if change_live {
            std::mem::swap(&mut self.next_live, &mut self.live_items);
        }
        if self.fixed_items.is_empty()
            && self.live_items.is_empty()
            && self.environment.is_empty()
            && !self.heights.present()
        {
            // The fixed item list is now empty, but the cached voxel array
            // may still belong to the previous level. Rebuild before placing
            // dynamic geometry into an otherwise empty volume.
            self.rebuild = true;
            self.disable_empty();
            return;
        }
        if change_fixed {
            self.fixed.reset();
            self.heights.raster(&mut self.fixed, basis);
            self.geometry
                .raster(&mut self.fixed, &self.environment, basis);
            self.geometry
                .raster(&mut self.fixed, &self.fixed_items, basis);
        }
        if change_live {
            self.stats.rasterizations = self.stats.rasterizations.wrapping_add(1);
            if !self.live_items.is_empty() {
                self.live.copy_from(&self.fixed);
                self.geometry
                    .raster(&mut self.live, &self.live_items, basis);
            }
        }
        let scene = if self.live_items.is_empty() {
            &self.fixed
        } else {
            &self.live
        };
        if scene.faces.is_empty() {
            self.disable_empty();
            return;
        }
        let light = Lighting::from_frame(frame);
        let change_light = self.lights.as_ref() != Some(&light);
        let groups = match frame.options[0] as u32 {
            0 => 8,
            1 => 6,
            2 => 4,
            _ => 3,
        };
        let full = (fresh && !scroll) || self.lights.is_none() || self.groups != groups;
        self.groups = groups;
        frame.radiance = basis.origin.with(basis.inv);
        if !full && !change_live && !change_light && self.stats.pending == 0 {
            return;
        }
        self.atlas.resize(ATLAS_BYTES, 0);
        if scroll && !full {
            self.transport
                .scroll(shift.array().map(|t| t.round() as isize));
        }
        if change_live || full {
            self.transport.invalidate(scene);
        }
        if change_live || change_light || full {
            self.transport.sources(scene, basis, &light);
            self.lights = Some(light);
            self.stats.pending = groups as u32;
        }
        if full {
            self.phase = 0;
            self.stats.pending = 0;
        } else {
            self.stats.pending -= 1;
        }
        let (start, stride) = if full { (0, 1) } else { (self.phase, groups) };
        self.stats.rays = self.transport.solve(
            scene,
            &mut self.atlas,
            start,
            stride,
            self.stats.pending == 0,
        );
        self.phase = (self.phase + 1) % groups;
        self.stats.active = self.transport.active();
        self.stats.occupied = scene.faces.len() as u32;
        self.stats.bytes = self.atlas.len() as u32;
        self.stats.updates = self.stats.updates.wrapping_add(1);
        self.stats.updated = true;
        self.needs_upload = true;
    }
    fn disable_empty(&mut self) {
        self.lights = None;
        self.stats.active = 0;
        self.stats.occupied = 0;
        self.stats.pending = 0;
        self.stats.bytes = 0;
    }
    /// Consume the upload request. The returned tightly packed RGBA8 rows
    /// are valid until the field is mutated.
    pub fn upload(&mut self) -> Option<(u32, u32, &[u8])> {
        #[cfg(feature = "radiance_stream")]
        if let Some(regions) = &mut self.regions {
            return regions.upload();
        }
        if !self.needs_upload {
            return None;
        }
        self.needs_upload = false;
        let (w, h) = if self.atlas.len() == 4 {
            (1, 1)
        } else {
            (WIDTH as u32, HEIGHT as u32)
        };
        Some((w, h, &self.atlas))
    }
    /// Query the converged CPU cache, e.g. for diagnostics or light-sensitive AI.
    pub fn sample(&self, point: V3, normal: V3) -> Sample {
        if !self.enabled || self.stats.active == 0 || !point.finite() || !normal.finite() {
            return Sample::default();
        }
        #[cfg(feature = "radiance_stream")]
        if let Some(regions) = &self.regions {
            return regions.sample(point, normal.norm());
        }
        self.transport.sample(self.basis.grid(point), normal.norm())
    }
}
