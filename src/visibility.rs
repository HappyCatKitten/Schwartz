use crate::culling::{Bounds, Index};
#[cfg(feature = "flora")]
use crate::flora;
use crate::gpu::{self, Draw, Instance};
#[cfg(feature = "terrain")]
use crate::landmesh::Landscape;
use crate::math::*;
use crate::mesh::Mesh;
use crate::prefabs;
#[cfg(feature = "transmission")]
mod glass;
use crate::scene::{
    kind::*, Actor, Scene, Surface, DYNAMIC, HOVER, LIFT, NO_SHADOW, PATROL, PICKUP, SPIN, TARGET,
};

#[cfg(any(feature = "probes", feature = "contact_shadows"))]
mod local;
#[cfg(feature = "occlusion")]
mod occlusion;
#[cfg(feature = "occlusion")]
pub use occlusion::OcclusionStats;
#[cfg(feature = "instancing")]
mod instancing;
#[cfg(feature = "city_stream")]
pub(crate) use instancing::validate_placement;
#[cfg(feature = "instancing")]
pub use instancing::OWNER_INSTANCES;
#[cfg(feature = "city_stream")]
mod city;
#[cfg(feature = "partition")]
mod partition;
#[cfg(feature = "partition")]
pub use partition::{OWNER_CELL, OWNER_PROXY};

const PATCH_BASE: usize = 1100;
pub const OWNER_TERRAIN: u32 = 0;
pub const OWNER_TREES: u32 = 60001;
pub const OWNER_GRASS: u32 = 60002;
pub const OWNER_ROCKS: u32 = 60003;

#[derive(Default, Clone, Copy)]
struct Geometry {
    #[cfg(feature = "occlusion")]
    deformed: bool,
    center: V3,
    extent: V3,
    index_count: u32,
}
#[derive(Clone, Copy)]
struct Item {
    data: Instance,
    center: V3,
    radius: f32,
    kind: u32,
    no_shadow: bool,
    moving: bool,
    #[cfg(any(feature = "probes", feature = "contact_shadows"))]
    flags: u32,
    lod_seed: f32,
    #[cfg(feature = "flora")]
    morton: u32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Primary,
    Reflection,
    SunNear,
    SunFar,
    MovingShadow,
    #[cfg(feature = "probes")]
    Probe,
}
pub struct List {
    pub calls: Vec<Draw>,
    pub terrain_end: usize,
    pub plant_start: usize,
    pub triangles: u32,
    pub visible: u32,
}
impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}
impl List {
    pub fn new() -> Self {
        Self {
            calls: Vec::with_capacity(64),
            ..Self::empty()
        }
    }
    pub(crate) fn empty() -> Self {
        Self {
            calls: Vec::new(),
            terrain_end: 0,
            plant_start: 0,
            triangles: 0,
            visible: 0,
        }
    }
    fn add(&mut self, geometry: usize, indices: u32, first: u32, count: u32) {
        self.calls.push(Draw {
            geometry: geometry as u32,
            first,
            count,
            indices,
            offset: 0,
        });
        self.triangles += indices / 3 * count;
        self.visible += count;
    }
}
#[cfg(feature = "stable_sun")]
mod sun;
#[derive(Default)]
pub struct Visibility {
    #[cfg(feature = "stable_sun")]
    sun_changes: sun::Changes,
    #[cfg(feature = "occlusion")]
    occlusion: occlusion::State,
    geometry: Vec<Geometry>,
    #[cfg(feature = "texture_stream")]
    pub(crate) footprints: std::collections::BTreeMap<usize, crate::render::tiles::Footprint>,
    #[cfg(feature = "terrain")]
    land: Landscape,
    batches: Vec<Vec<Instance>>,
    pub instances: Vec<Instance>,
    #[cfg(feature = "virtual_geometry")]
    pub virtual_geometry: crate::virtual_geometry::Cache,
    #[cfg(feature = "partition")]
    world: partition::Batches,
    #[cfg(feature = "instancing")]
    painted: instancing::Field,
    #[cfg(feature = "city_stream")]
    city: city::City,
    static_items: Vec<Item>,
    index: Index,
    dynamic_items: Vec<Item>,
    #[cfg(feature = "transmission")]
    glass_items: Vec<Item>,
    // Only depth-writing fixed geometry affects the persistent shadow maps.
    #[cfg(feature = "shadows")]
    previous_casters: Vec<(u32, [[f32; 4]; 3])>,
    #[cfg(feature = "shadows")]
    custom_changed: bool,
    pub total: u32,
    pub environment: Vec<crate::scene::Scatter>,
}
fn slot(kind: u32, lod: u32) -> usize {
    1 + (kind * 3 + lod) as usize
}
impl Visibility {
    pub fn new() -> Self {
        Self {
            geometry: vec![Geometry::default(); PATCH_BASE],
            batches: vec![Vec::new(); PATCH_BASE],
            ..Self::default()
        }
    }
    /// Generate only the primitives referenced by a live scene. Each kind
    /// stays resident for reuse, including across world switches.
    fn ensure(&mut self, kind: u32) {
        if kind >= CUSTOM
            || matches!(kind, POINT | SPAWN)
            || self.geometry[slot(kind, 0)].index_count != 0
        {
            return;
        }
        if matches!(kind, BOULDER | SLAB | CLIFF) {
            #[cfg(feature = "scans")]
            {
                let base = ((kind - BOULDER) * 3) as usize;
                for (i, mesh) in crate::mesh::formation_range(base..base + 3)
                    .into_iter()
                    .enumerate()
                {
                    self.upload(slot(kind, 0) + i, &mesh);
                }
            }
            return;
        }
        for lod in 0..3 {
            if lod != prefabs::shared_lod(kind, lod) {
                continue;
            }
            let m = match kind {
                #[cfg(feature = "flora")]
                FIR => flora::fir(lod),
                #[cfg(feature = "flora")]
                GRASS | FLOWERS => flora::tufts(lod, kind == FLOWERS),
                #[cfg(not(feature = "flora"))]
                GRASS | FLOWERS | FIR => return,
                _ => prefabs::prop(kind, lod),
            };
            if !m.indices.is_empty() {
                self.upload(slot(kind, lod), &m);
            }
        }
    }
    pub fn resident_meshes(&self) -> usize {
        self.geometry.iter().filter(|g| g.index_count != 0).count()
    }
    fn upload(&mut self, id: usize, m: &Mesh) {
        let (center, extent) = m.bounds();
        self.geometry[id] = Geometry {
            #[cfg(feature = "occlusion")]
            deformed: m.verts.iter().any(|v| v.style <= -2.),
            center,
            extent,
            index_count: m.indices.len() as u32,
        };
        #[cfg(feature = "texture_stream")]
        self.footprints
            .insert(id, crate::render::tiles::Footprint::new(m, center, extent));
        gpu::mesh(id as u32, m);
    }
    #[cfg(feature = "chaos_cloth")]
    pub(crate) fn stream_cloth(&mut self, kind: u32, mesh: &Mesh) {
        let id = slot(kind, 0);
        let (center, extent) = mesh.bounds();
        let geometry = &mut self.geometry[id];
        geometry.center = center;
        geometry.extent = extent;
        #[cfg(feature = "occlusion")]
        {
            geometry.deformed = true;
        }
        #[cfg(feature = "shadows")]
        {
            self.custom_changed = true;
        }
        gpu::stream(id as u32, &mesh.verts);
    }
    pub fn custom(&mut self, kind: u32, m: &Mesh) {
        if (CUSTOM..CUSTOM + 256).contains(&kind) {
            #[cfg(feature = "virtual_geometry")]
            self.virtual_geometry.remove(kind - CUSTOM);
            #[cfg(feature = "partition")]
            self.world
                .tags
                .insert(kind - CUSTOM, crate::partition::mesh_tag(m));
            #[cfg(feature = "instancing")]
            self.invalidate_detail(kind);
            self.upload(slot(kind, 0), m);
            #[cfg(feature = "shadows")]
            {
                self.custom_changed = true;
            }
        }
    }
    /// Install the resident root as the normal mesh. It remains available for
    /// reflections, cached shadows and disabling virtual geometry at runtime.
    #[cfg(feature = "virtual_geometry")]
    pub(crate) fn mount(
        &mut self,
        model: u32,
        asset: crate::virtual_geometry::Asset,
    ) -> Result<(u32, Mesh), String> {
        #[cfg(feature = "instancing")]
        if model < 256 && (self.painted.uses(model) || self.virtual_geometry.detail_only(model)) {
            return Err("Cannot replace a mesh used by the instance field or its near tier".into());
        }
        let bounds = asset.catalog().nodes[0];
        let (generation, root) = self.virtual_geometry.install(model, asset)?;
        let id = slot(CUSTOM + model, 0);
        self.upload(id, &root);
        #[cfg(feature = "partition")]
        self.world.tags.remove(&model);
        self.geometry[id].center = bounds.center;
        self.geometry[id].extent = bounds.extent;
        Ok((generation, root))
    }
    /// Upload or refresh a skinned mesh and add a batch of world transforms.
    /// The last four internal mesh slots are reserved for engine examples.
    pub fn skinned(&mut self, kind: u32, mesh: &Mesh, poses: &[M4], material: Surface, owner: u32) {
        assert!((CUSTOM..CUSTOM + 260).contains(&kind));
        if poses.is_empty() {
            return;
        }
        let geometry_id = slot(kind, 0);
        let (center, extent) = mesh.bounds();
        #[cfg(feature = "texture_stream")]
        if material.texture <= crate::scene::finish::STREAMED {
            self.footprints.insert(
                geometry_id,
                crate::render::tiles::Footprint::new(mesh, center, extent),
            );
        } else {
            self.footprints.remove(&geometry_id);
        }
        let geometry = &mut self.geometry[geometry_id];
        if geometry.index_count == 0 || geometry.index_count != mesh.indices.len() as u32 {
            gpu::mesh(geometry_id as u32, mesh);
        } else {
            gpu::stream(geometry_id as u32, &mesh.verts);
        }
        *geometry = Geometry {
            #[cfg(feature = "occlusion")]
            deformed: true,
            center,
            extent,
            index_count: mesh.indices.len() as u32,
        };
        for &pose in poses {
            let size = v(
                pose.column(0).len(),
                pose.column(1).len(),
                pose.column(2).len(),
            );
            let mut item = self.item(kind, pose, size, material, owner, false);
            item.moving = true;
            self.dynamic_items.push(item);
        }
        self.total += poses.len() as u32;
    }

    /// Check a runtime edit before replacing the current set of actors.
    pub fn supports(&self, kind: u32) -> bool {
        match kind {
            BOULDER | SLAB | CLIFF => cfg!(feature = "scans"),
            FIR | GRASS | FLOWERS => cfg!(feature = "flora"),
            CUSTOM..=355 => self.geometry[slot(kind, 0)].index_count > 0,
            _ => kind <= BARREL,
        }
    }

    /// Called only between scene updates, before publishing the replacement field.
    #[cfg(all(feature = "city_stream", target_arch = "wasm32"))]
    pub(crate) fn release_city_model(&mut self, model: u32) {
        let id = slot(CUSTOM + model, 0);
        self.world.tags.remove(&model);
        self.invalidate_detail(CUSTOM + model);
        self.geometry[id] = Geometry::default();
        #[cfg(feature = "texture_stream")]
        self.footprints.remove(&id);
        gpu::release(id as u32);
    }
    pub fn clear_custom(&mut self) {
        #[cfg(feature = "city_stream")]
        {
            self.city = Default::default();
        }
        #[cfg(feature = "instancing")]
        {
            self.painted = Default::default();
            self.clear_detail(0, 256);
        }
        #[cfg(feature = "partition")]
        self.world.tags.clear();
        #[cfg(feature = "virtual_geometry")]
        self.virtual_geometry.clear();
        for kind in CUSTOM..CUSTOM + 256 {
            let id = slot(kind, 0);
            if self.geometry[id].index_count > 0 {
                self.geometry[id] = Geometry::default();
                #[cfg(feature = "texture_stream")]
                self.footprints.remove(&id);
                gpu::release(id as u32);
            }
        }
    }
    pub fn update_ground(&mut self, scene: &mut Scene) {
        // Keep swimming, splash events and ambience in sync with what the
        // player sees. Standalone simulations can still model water.
        #[cfg(not(feature = "water"))]
        {
            scene.settings[crate::scene::field::WATER_ON] = 0.;
        }
        #[cfg(feature = "terrain")]
        self.land.update(&mut scene.ground);
        for actor in &scene.actors {
            if actor.is_visible() {
                self.ensure(actor.kind);
            }
        }
    }
    fn item(&self, kind: u32, m: M4, size: V3, mat: Surface, id: u32, no_shadow: bool) -> Item {
        let geo = self.geometry[slot(kind, 0)];
        let center = m.transform(geo.center);
        let radius = (geo.extent * size).len().max(0.01);
        Item {
            data: Instance::new(m, mat, id),
            center,
            radius,
            kind,
            no_shadow,
            moving: false,
            #[cfg(any(feature = "probes", feature = "contact_shadows"))]
            flags: 0,
            lod_seed: size.max_component(),
            #[cfg(feature = "flora")]
            morton: 0,
        }
    }
    pub fn scatter(&mut self, scene: &Scene) {
        self.static_items.clear();
        #[cfg(feature = "flora")]
        {
            use crate::scene::field;
            let s = &scene.settings;
            let water = if s[field::WATER_ON] > 0.5 {
                s[field::WATER]
            } else {
                -1000.
            };
            self.environment = flora::cover(&scene.ground, flora::density(s), water);
            for i in 0..self.environment.len() {
                let kind = self.environment[i].kind;
                self.ensure(kind);
            }
            self.static_items.reserve_exact(self.environment.len());
            for a in &self.environment {
                let id = match a.kind {
                    FIR => OWNER_TREES,
                    GRASS | FLOWERS => OWNER_GRASS,
                    _ => OWNER_ROCKS,
                };
                let m = M4::trs(a.pos, a.rot, a.size);
                self.static_items
                    .push(self.item(a.kind, m, a.size, a.mat, id, false));
            }
        }
        #[cfg(not(feature = "terrain"))]
        if scene.ground.kind == crate::terrain::STAGE {
            self.ensure(BOX);
            let scale = v(1200., 0.4, 1200.);
            let surface = Surface {
                color: v(0.39, 0.44, 0.49),
                ..Surface::default()
            };
            self.static_items.push(self.item(
                BOX,
                M4::trs(-Y * 0.2, Quat::IDENTITY, scale),
                scale,
                surface,
                OWNER_TERRAIN,
                false,
            ));
        }
        #[cfg(all(feature = "terrain", not(feature = "flora")))]
        let _ = scene;
        #[cfg(feature = "flora")]
        {
            // Compute Morton codes once instead of twice per comparison.
            for item in &mut self.static_items {
                item.morton = crate::culling::spatial_key(item.center);
            }
            self.static_items
                .sort_unstable_by_key(|i| (i.kind, i.morton));
        }
        self.index.rebuild(&self.static_items, |i| Bounds {
            center: i.center,
            radius: i.radius,
        });
    }
    pub fn scenery_boxes(&self) -> impl Iterator<Item = (V3, V3)> + '_ {
        self.static_items.iter().map(|item| {
            let ext = self.geometry[slot(item.kind, 0)].extent;
            let xyz = item.data.rows.map(|r| V3::from(&r).abs().dot(ext));
            let half = V3::from(&xyz);
            (item.center - half, item.center + half)
        })
    }
    /// Static scenery in the traversal order used by the renderer.
    pub fn scenery_bounds(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.static_items.iter().map(|i| Bounds {
            center: i.center,
            radius: i.radius,
        })
    }
    pub fn begin(&mut self, actors: &[Actor], transforms: &[(V3, Quat)], hidden: &[bool]) {
        #[cfg(feature = "occlusion")]
        self.occlusion.clear();
        self.instances.clear();
        self.instances.push(Instance::new(
            M4::IDENTITY,
            Surface::default(),
            OWNER_TERRAIN,
        ));
        self.dynamic_items.clear();
        #[cfg(feature = "transmission")]
        self.glass_items.clear();
        self.dynamic_items.reserve(actors.len());
        for (i, a) in actors.iter().enumerate() {
            if !a.is_visible() || matches!(a.kind, SPAWN | POINT) || hidden.get(i) == Some(&true) {
                continue;
            }
            self.ensure(a.kind);
            let (pos, rot) = transforms
                .get(i)
                .copied()
                .unwrap_or_else(|| (a.pos, Quat::euler(a.rot)));
            let m = M4::trs(pos, rot, a.size);
            let mut item = self.item(a.kind, m, a.size, a.mat, a.id, a.flags & NO_SHADOW != 0);
            #[cfg(any(feature = "probes", feature = "contact_shadows"))]
            {
                item.flags = a.flags;
            }
            item.moving = a.body == DYNAMIC
                || a.link != 0
                || a.kind == WIND
                || matches!(a.action, SPIN | HOVER | PATROL | PICKUP | LIFT | TARGET);
            #[cfg(feature = "transmission")]
            if a.flags & crate::scene::GLASS != 0 {
                // Excluding these from the opaque set also prevents shadow
                // passes and software occlusion from sealing up a window.
                item.data.material[3] = 0.001 * a.range.clamp(0.05, 500.);
                self.glass_items.push(item);
                continue;
            }
            #[cfg(not(feature = "transmission"))]
            if a.flags & crate::scene::GLASS != 0 {
                item.data.material[2] = 0.;
            }
            self.dynamic_items.push(item);
        }
        self.total = (self.static_items.len() + self.dynamic_items.len()) as u32;
        #[cfg(feature = "transmission")]
        {
            self.total += self.glass_items.len() as u32;
        }
        #[cfg(feature = "instancing")]
        {
            self.total += self.painted.len() as u32;
            #[cfg(feature = "city_stream")]
            {
                self.total += (self.city.count + self.city.movers.len()) as u32;
            }
        }
        #[cfg(feature = "partition")]
        {
            self.total += (self.world.near.items.len() + self.world.far.items.len()) as u32;
        }
    }
    /// Compare the actual poses used for drawing. This covers Rust-side
    /// scene edits as well as actor changes arriving through WebAssembly.
    #[cfg(feature = "shadows")]
    pub(crate) fn casters_changed(&mut self) -> bool {
        let mut changed = std::mem::take(&mut self.custom_changed);
        #[cfg(feature = "stable_sun")]
        self.sun_changes.begin(changed);
        let mut index = 0;
        for item in &self.dynamic_items {
            if item.no_shadow || item.moving {
                continue;
            }
            let key = (item.kind, item.data.rows);
            if let Some(old) = self.previous_casters.get_mut(index) {
                if *old != key {
                    #[cfg(feature = "stable_sun")]
                    {
                        self.sun_changes.add(&self.geometry, *old);
                        self.sun_changes.add(&self.geometry, key);
                    }
                    changed = true;
                    *old = key;
                }
            } else {
                #[cfg(feature = "stable_sun")]
                self.sun_changes.add(&self.geometry, key);
                self.previous_casters.push(key);
                changed = true;
            }
            index += 1;
        }
        changed |= self.previous_casters.len() != index;
        #[cfg(feature = "stable_sun")]
        for &old in &self.previous_casters[index..] {
            self.sun_changes.add(&self.geometry, old);
        }
        self.previous_casters.truncate(index);
        changed
    }
    #[inline]
    fn choose(item: &Item, view: View, eye: V3, quality: u32) -> Option<u32> {
        let shadow = matches!(view, View::SunNear | View::SunFar | View::MovingShadow);
        if shadow && (item.no_shadow || item.moving != (view == View::MovingShadow)) {
            return None;
        }
        let d2 = (item.center - eye).len2();
        #[cfg(feature = "probes")]
        if view == View::Probe
            && (item.moving
                || item.flags & (crate::scene::PROBE_ANCHOR | crate::scene::PROBE_OMIT) != 0
                || matches!(item.kind, GRASS | FLOWERS)
                || d2 > sq(item.radius + 46.))
        {
            return None;
        }
        let size = item.lod_seed;
        let low = quality == 0;
        let bias = match view {
            View::Primary => [0.68, 1., 1.24, 1.58][quality as usize],
            View::SunNear | View::MovingShadow => 0.52,
            View::SunFar => 0.24,
            View::Reflection => 0.38,
            #[cfg(feature = "probes")]
            View::Probe => 0.31,
        };
        let lod = match item.kind {
            GRASS | FLOWERS => {
                if view == View::SunFar
                    || view == View::Reflection
                    || d2 > sq(34. * bias)
                    || (shadow && (low || d2 > 115.))
                {
                    return None;
                }
                if d2 < sq(7.5 * bias) {
                    0
                } else if d2 < sq(15. * bias) {
                    1
                } else {
                    2
                }
            }
            FIR => {
                if d2 > sq(if low { 220. } else { 420. }) {
                    return None;
                }
                if d2 < sq(size * 2.7 * bias) {
                    0
                } else if d2 < sq(size * 5.25 * bias) {
                    1
                } else {
                    2
                }
            }
            BOULDER | SLAB | CLIFF => {
                if d2 > sq(size * 83. * bias) || shadow && size < 0.28 {
                    return None;
                }
                if item.kind == CLIFF {
                    if view != View::Primary {
                        2
                    } else if d2 < sq(0.58 * size * bias) {
                        0
                    } else if d2 < sq(1.59 * size * bias) {
                        1
                    } else {
                        2
                    }
                } else if d2 < sq(1.75 * size * bias) {
                    0
                } else if d2 < sq(5.1 * size * bias) {
                    1
                } else {
                    2
                }
            }
            GATE if view != View::Primary => 2,
            k if k >= CUSTOM => 0,
            _ => {
                if d2 < sq(size * 12. * bias) {
                    0
                } else if d2 < sq(size * 36. * bias) {
                    1
                } else {
                    2
                }
            }
        };
        Some(prefabs::shared_lod(item.kind, lod))
    }
    #[cfg(feature = "rect_lights")]
    pub(crate) fn moving_in(&self, clip: M4) -> bool {
        let f = Frustum::new(clip);
        self.dynamic_items
            .iter()
            .any(|a| a.moving && !a.no_shadow && f.visible(a.center, a.radius))
    }
    pub fn collect(&mut self, clip: M4, view: View, eye: V3, quality: u32) -> List {
        let mut list = List::new();
        #[cfg(feature = "geometry_views")]
        self.virtual_geometry.view_pass(view, quality);
        let f = Frustum::new(clip);
        if view != View::MovingShadow {
            #[cfg(feature = "terrain")]
            {
                list.triangles += self.land.collect(&f, view, eye, quality, &mut list.calls);
            }
            self.index.visit(&f, |i| {
                let item = &self.static_items[i];
                if let Some(lod) = Self::choose(item, view, eye, quality) {
                    let index = slot(item.kind, lod);
                    #[cfg(feature = "occlusion")]
                    if view == View::Primary && self.occlusion.object(item, &self.geometry[index]) {
                        return;
                    }
                    self.batches[index].push(item.data);
                }
            });
        }
        #[cfg(feature = "partition")]
        if view != View::MovingShadow {
            for (proxy, group) in [(false, &self.world.near), (true, &self.world.far)] {
                if proxy && !matches!(view, View::Primary | View::Reflection) {
                    continue;
                }
                group.index.visit(&f, |idx| {
                    let item = &group.items[idx];
                    if let Some(lod) = Self::choose(item, view, eye, quality) {
                        let index = slot(item.kind, lod);
                        #[cfg(feature = "occlusion")]
                        if view == View::Primary
                            && self.occlusion.object(item, &self.geometry[index])
                        {
                            return;
                        }
                        self.batches[index].push(item.data);
                    }
                });
            }
        }
        list.terrain_end = list.calls.len();
        if (view == View::Primary || view == View::Reflection) && clip.row(3)[2] < 0. {
            list.calls.reverse();
        }
        #[cfg(feature = "virtual_geometry")]
        if view == View::Primary {
            self.virtual_geometry.begin();
        }
        #[cfg(feature = "city_stream")]
        self.city
            .collect(&f, eye, view, quality, &self.geometry, &mut self.batches);
        #[cfg(feature = "instancing")]
        if view != View::MovingShadow {
            self.painted.collect(
                &f,
                eye,
                view,
                quality,
                &self.geometry,
                &mut self.batches,
                #[cfg(feature = "virtual_geometry")]
                |slot, row, data, near| {
                    if view == View::Primary {
                        self.virtual_geometry
                            .place_row(slot, row, data, clip, eye, near)
                    } else {
                        near && self.virtual_geometry.draw_cached(
                            slot,
                            data,
                            clip,
                            &mut list,
                            &mut self.instances,
                            #[cfg(feature = "geometry_views")]
                            true,
                        )
                    }
                },
            );
        }
        for item in &self.dynamic_items {
            if !f.visible(item.center, item.radius) {
                continue;
            }
            #[cfg(feature = "virtual_geometry")]
            if view == View::Primary
                && item.kind >= CUSTOM
                && self
                    .virtual_geometry
                    .place(item.kind - CUSTOM, item.data, clip, eye)
            {
                continue;
            }
            if let Some(lod) = Self::choose(item, view, eye, quality) {
                #[cfg(feature = "geometry_views")]
                if view != View::Primary
                    && item.kind >= CUSTOM
                    && self.virtual_geometry.draw_cached(
                        item.kind - CUSTOM,
                        item.data,
                        clip,
                        &mut list,
                        &mut self.instances,
                        false,
                    )
                {
                    continue;
                }
                let index = slot(item.kind, lod);
                #[cfg(feature = "occlusion")]
                if view == View::Primary && self.occlusion.object(item, &self.geometry[index]) {
                    continue;
                }
                self.batches[index].push(item.data);
            }
        }
        #[cfg(feature = "virtual_geometry")]
        if view == View::Primary {
            self.virtual_geometry
                .collect(&mut list, &mut self.instances, |_data, _node| {
                    #[cfg(feature = "occlusion")]
                    {
                        self.occlusion.node(_data, _node)
                    }
                    #[cfg(not(feature = "occlusion"))]
                    {
                        false
                    }
                });
        }
        #[cfg(feature = "occlusion")]
        if view == View::Primary {
            self.occlusion.prepared = false;
        }
        for (index, batch) in self.batches.iter_mut().enumerate() {
            if batch.is_empty() {
                continue;
            }
            let geo = self.geometry[index];
            if geo.index_count > 0 {
                let base = self.instances.len() as u32;
                list.add(index, geo.index_count, base, batch.len() as u32);
                self.instances.append(batch);
            } else {
                batch.clear();
            }
        }
        if !cfg!(feature = "flora") {
            list.plant_start = list.calls.len();
        } else if view == View::Primary {
            let category =
                |draw: &Draw| matches!((draw.geometry - 1) / 3, FIR | GRASS | FLOWERS | WIND);
            let props = &mut list.calls[list.terrain_end..];
            props.sort_unstable_by_key(category);
            list.plant_start = list.terrain_end + props.partition_point(|d| !category(d));
        }
        list
    }
}
fn sq(x: f32) -> f32 {
    x * x
}
#[cfg(all(test, feature = "shadows", not(feature = "desktop")))]
#[test]
fn shadow_cache_compares_visible_fixed_poses_only() {
    use crate::scene::{GHOST, HIDDEN, STILL};
    let mut v = Visibility::new();
    let mut a = [Actor::new(BOX, X), Actor::new(SPHERE, Y)];
    a[1].action = HOVER;
    a[1].body = GHOST;
    let mut changed = |a: &[Actor]| {
        v.begin(a, &[], &[]);
        v.casters_changed()
    };
    assert!(changed(&a));
    assert!(!changed(&a));
    a[0].mat.color = Y;
    a[1].pos = Z;
    assert!(!changed(&a));
    a[0].rot = Y * 33.;
    assert!(changed(&a));
    a[0].flags = NO_SHADOW;
    assert!(changed(&a));
    a[0].pos = -X;
    assert!(!changed(&a));
    a[1].action = STILL;
    assert!(changed(&a));
    a[1].flags = HIDDEN;
    assert!(changed(&a));
    assert!(!changed(&[]));
}
