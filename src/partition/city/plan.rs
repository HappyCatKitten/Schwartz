//! Whole-cell admission. Never borrow a slot from an active or pending page.
//! A partial set is invisible, and a missing district keeps its silhouette.
use super::*;

#[derive(Default)]
struct Plan {
    cells: Vec<usize>,
    keys: BTreeSet<usize>,
    materials: BTreeSet<usize>,
    priority: Vec<usize>,
    textures: usize,
    meshes: usize,
    geometry_bytes: usize,
    instances: usize,
}
impl Plan {
    fn admit(&mut self, id: usize, cat: &Catalog, b: Budget) -> bool {
        let cell = &cat.cells[id];
        let key = cat.first_cell() + id;
        let mut bytes = self.geometry_bytes;
        let instances = self.instances + cat.pages[key].decoded as usize / 64;
        if self.cells.len() == b.cells || instances > b.instances {
            return false;
        }
        let mut materials = BTreeSet::new();
        let mut textures = BTreeSet::new();
        let mut meshes = vec![];
        for &mesh in &cell.meshes {
            let resource = cat.layers + mesh;
            if self.keys.contains(&resource) {
                continue;
            }
            bytes += cat.pages[resource].decoded as usize;
            meshes.push(resource);
            if self.meshes + meshes.len() > b.meshes || bytes > b.geometry_bytes {
                return false;
            }
            for &m in &cat.meshes[mesh] {
                if self.materials.contains(&m) || !materials.insert(m) {
                    continue;
                }
                let layer = cat.materials[m][3];
                if layer >= 0. && !self.keys.contains(&(layer as usize)) {
                    textures.insert(layer as usize);
                }
                if self.textures + textures.len() > b.layers
                    || self.materials.len() + materials.len() > 1023
                {
                    return false;
                }
            }
        }
        let pages = std::iter::once(key)
            .chain(textures.iter().copied())
            .chain(meshes.iter().copied());
        if pages.clone().any(|k| {
            let p = cat.pages[k];
            p.length as usize + p.decoded as usize > b.staging_bytes
        }) {
            return false;
        }
        self.cells.push(id);
        self.geometry_bytes = bytes;
        self.instances = instances;
        self.textures += textures.len();
        self.meshes += meshes.len();
        self.materials.extend(materials);
        // Keep priority between districts, but issue physically adjacent
        // textures and meshes together even with a small transfer window.
        let first = self.priority.len();
        self.priority.extend(pages.clone());
        self.priority[first..].sort_unstable_by_key(|&k| cat.pages[k].offset);
        self.keys.extend(pages);
        true
    }
}

impl Stream {
    /// Advance once per tick, including stationary frames for retry timers.
    /// Lead is a displacement in metres. Clamp it so a teleport cannot request
    /// detail near the old location or skip over the new camera position.
    pub fn update(&mut self, eye: V3, lead: V3) {
        self.frame += 1;
        if !eye.finite() || !lead.finite() {
            return;
        }
        let b = self.budget;
        let lead = lead * (b.lookahead / lead.len().max(0.001)).min(1.);
        if let Some((old, old_lead)) = self.last_view {
            if (eye - old).len2() < (b.near * 0.015).min(2.).powi(2)
                && (lead - old_lead).len2() < 4.
            {
                return;
            }
        }
        self.last_view = Some((eye, lead));
        let cat = &self.catalog;
        let mut visible = vec![];
        let mut near = vec![];
        let band = (b.near * 0.15).min(32.);
        // A distant block crossing the outer radius should not make us
        // rebuild thousands of transforms every frame. Reuse the skyline
        // while the whole possible detail/lead sphere still fits inside
        // it. Under proxy pressure the nearest-first order must stay live.
        let reach = b.near + band.max(b.lookahead);
        let margin = (b.far * 0.025).min(48.).min((b.far - reach).max(0.));
        let refresh = self.stats.omitted != 0
            || self
                .skyline_center
                .is_none_or(|p| (p.x - eye.x).powi(2) + (p.z - eye.z).powi(2) >= margin * margin);
        let radius = if refresh { b.far } else { reach };
        cat.index.visit(&cat.cells, eye, radius, |id, ground| {
            let id = id as usize;
            let bounds = cat.cells[id].bounds;
            let distance = |p: V3| {
                let height = (bounds.min.y - p.y).max(p.y - bounds.max.y).max(0.);
                bounds.distance2(p) + height * height
            };
            let current = distance(eye);
            let held = self.entries.contains_key(&(cat.first_cell() + id));
            let projected = distance(eye + lead);
            // Stay coarse at altitude. Keep an overlapping skyline even when
            // there is no useful ground detail within reach of the camera.
            let keep = current <= (b.near + if held { band } else { 0. }).powi(2);
            if keep || projected <= b.near * b.near {
                let score = current.min(projected + b.near * b.near * 0.20);
                near.push((score * if held { 0.86 } else { 1. }, id));
            }
            if refresh {
                visible.push((ground, id));
            }
        });
        near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut plan = Plan {
            keys: self.skyline_layers.clone(),
            textures: self.skyline_layers.len(),
            materials: cat.skyline.clone(),
            priority: self.skyline_layers.iter().copied().collect(),
            ..Plan::default()
        };
        for &(_, id) in &near {
            if plan.cells.len() == b.cells {
                break;
            }
            plan.admit(id, cat, b);
        }
        if refresh {
            self.skyline_center = Some(eye);
            // Preserve spatial BVH order whenever the whole skyline fits.
            let total: usize = visible
                .iter()
                .map(|&(_, id)| cat.cells[id].proxies.len())
                .sum();
            if total > b.proxies {
                visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            }
            let visible: Vec<_> = visible.into_iter().map(|(_, i)| i).collect();
            self.dirty |= visible != self.visible;
            self.stats.visible = visible.len();
            self.visible = visible;
        }
        self.stats.limited = near.len() - plan.cells.len();
        self.stats.selected = plan.cells.len();
        self.stats.meshes = plan.meshes;
        self.stats.layers = plan.textures;
        self.stats.materials = plan.materials.len();
        self.stats.geometry_bytes = plan.geometry_bytes;
        let mut active = plan.cells;
        active.sort_unstable();
        self.priority = plan.priority;
        if self.active == active {
            return;
        }
        self.active = active;
        self.dirty = true;

        // Free old reservations before assigning any new ones. Entries shared
        // by multiple retained districts keep their original slot and ticket.
        let expired: Vec<_> = self
            .entries
            .keys()
            .copied()
            .filter(|k| !plan.keys.contains(k))
            .collect();
        for key in expired {
            if self.entries[&key].ticket != 0 {
                self.retire(key);
                self.stats.canceled += 1;
            }
            let old = self.entries.remove(&key).unwrap();
            if old.ready {
                if self.kind(key) == Kind::Mesh {
                    self.releases.push(old.slot);
                }
                self.stats.evicted += 1;
            }
        }
        let mut models = [false; 256];
        let mut layers = [false; 256];
        for (&key, entry) in &self.entries {
            match self.kind(key) {
                Kind::Mesh => models[entry.slot as usize] = true,
                Kind::Layer => layers[entry.slot as usize] = true,
                Kind::Placements => (),
            }
        }
        let pinned = self.catalog.pinned;
        let mut free_models = (pinned..pinned + b.meshes).filter(|&i| !models[i]);
        let mut free_layers = (0..b.layers).filter(|&i| !layers[i]);
        for &key in &self.priority {
            let kind = self.kind(key);
            self.entries.entry(key).or_insert_with(|| Entry {
                slot: match kind {
                    Kind::Mesh => free_models.next().unwrap() as u32,
                    Kind::Layer => free_layers.next().unwrap() as u32,
                    Kind::Placements => 0,
                },
                ..Entry::default()
            });
        }
        if self.materials.len() != plan.materials.len()
            || self.materials.keys().ne(plan.materials.iter())
        {
            self.table_dirty = true;
            self.materials.retain(|m, _| plan.materials.contains(m));
            let mut used = [false; 1024];
            for &index in self.materials.values() {
                used[index] = true;
            }
            let mut free = (1..1024).filter(|&i| !used[i]);
            for id in plan.materials {
                self.materials
                    .entry(id)
                    .or_insert_with(|| free.next().unwrap());
            }
        }
    }

    fn detail(&self, id: usize) -> Option<&Entry> {
        let c = &self.catalog;
        let entry = self.entries.get(&(c.first_cell() + id))?;
        if !entry.ready {
            return None;
        }
        for &mesh in &c.cells[id].meshes {
            if !self.entries[&(c.layers + mesh)].ready || !self.materials_ready(mesh) {
                return None;
            }
        }
        Some(entry)
    }
    /// Active cells only, in catalogue order. Coordinates are X/Z extents in
    /// metres. Readiness includes placements, all meshes and all surface maps.
    pub fn coverage(&self) -> impl Iterator<Item = [f32; 5]> + '_ {
        self.active.iter().map(|&id| {
            let b = self.catalog.cells[id].bounds;
            let ready = self.detail(id).is_some();
            [b.min.x, b.min.z, b.max.x, b.max.z, u8::from(ready) as f32]
        })
    }

    /// Return a complete packed field for hosts that submit one instance buffer.
    /// The built-in renderer uses per-cell publication to keep stable transforms.
    pub fn take_instances(&mut self) -> Option<Vec<f32>> {
        let mut instances = vec![];
        let changed = self
            .publish(|_, batch| {
                batch.append(&mut instances);
                Ok(())
            })
            .expect("Appending to an instance vector cannot fail");
        changed.then_some(instances)
    }

    /// A completed page only changes the draw list when its last sibling
    /// arrives. Proxies consume a separate budget from nearby geometry.
    pub(crate) fn publish(
        &mut self,
        mut emit: impl FnMut(usize, Batch<'_>) -> Result<(), &'static str>,
    ) -> Result<bool, &'static str> {
        let changed = std::mem::take(&mut self.readiness_changed);
        if !self.dirty
            && (!changed
                || self
                    .active
                    .iter()
                    .filter(|&&id| self.detail(id).is_some())
                    .count()
                    == self.stats.detailed)
        {
            return Ok(false);
        }
        // If a GPU host refuses a batch, it may retry the entire publication.
        self.dirty = true;
        let (mut detailed, mut proxies, mut omitted, mut count) = (0, 0, 0, 0);
        for &id in &self.visible {
            if let Some(entry) = self.detail(id) {
                detailed += 1;
                count += entry.rows.len() / 16;
                emit(id, Batch::Detail(entry.revision, &entry.rows))?;
                continue;
            }
            let fallback = &self.catalog.cells[id].proxies;
            if proxies + fallback.len() > self.budget.proxies {
                omitted += 1;
                continue;
            }
            emit(id, Batch::Skyline(fallback))?;
            proxies += fallback.len();
        }
        self.stats.instances = count + proxies;
        self.stats.detailed = detailed;
        self.stats.proxies = proxies;
        self.stats.omitted = omitted;
        self.dirty = false;
        Ok(true)
    }
}
