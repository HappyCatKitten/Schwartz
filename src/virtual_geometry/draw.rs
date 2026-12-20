use super::*;

fn transform(data: Instance) -> M4 {
    let [a, b, c] = data.rows;
    M4([
        a[0], b[0], c[0], 0., a[1], b[1], c[1], 0., a[2], b[2], c[2], 0., a[3], b[3], c[3], 1.,
    ])
}

// A nonuniform transform can make a given object-space decimation error
// project larger along one axis. Bias the screen threshold conservatively.
fn view_of(data: Instance, clip: M4, eye: V3, height: u32) -> Option<(M4, V3, f32, M4)> {
    let m = transform(data);
    let offset = eye - m.column(3);
    let [x, y, z] = [m.column(0), m.column(1), m.column(2)];
    let scale = crate::math::v(x.len(), y.len(), z.len());
    if !scale.finite() || scale.min_component() < 1.0e-7 {
        return None;
    }
    let local = crate::math::v(
        x.dot(offset) / x.len2(),
        y.dot(offset) / y.len2(),
        z.dot(offset) / z.len2(),
    );
    let focal = 0.5 * height.max(1) as f32 * V3::from(&clip.row(1)).len() * scale.max_component()
        / scale.min_component();
    Some((clip * m, local, focal, m))
}

// Secondary passes always retain a complete parent until all required
// children are resident. A visitor may record demand, never change handles.
#[cfg(any(feature = "geometry_views", feature = "instancing"))]
fn cached_cover(
    model: &Model,
    f: &Frustum,
    id: u32,
    out: &mut [u32],
    visit: &mut impl FnMut(u32, [bool; 2]) -> bool,
) -> usize {
    let node = &model.catalog.nodes[id as usize];
    if out.len() > 1 && !node.is_leaf() {
        let visible = node.children.map(|i| {
            let child = &model.catalog.nodes[i as usize];
            f.box_visible(child.center, child.extent)
        });
        if visit(id, visible)
            && (0..2).all(|i| !visible[i] || model.handles[node.children[i] as usize] != 0)
        {
            let mut used = 0;
            if visible[0] {
                let cap = if visible[1] { out.len() / 2 } else { out.len() };
                used = cached_cover(model, f, node.children[0], &mut out[..cap], visit);
            }
            if visible[1] {
                used += cached_cover(model, f, node.children[1], &mut out[used..], visit);
            }
            return used;
        }
    }
    out[0] = id;
    1
}
fn debug(instance: &mut Instance, page: u32, depth: u32) {
    let h = page.wrapping_mul(0x9E3779B9).wrapping_add(0x7F4A7C15);
    let light = 0.74 + 0.021 * (depth.min(12) as f32);
    for a in 0..3 {
        instance.color_id[a] = (0.24 + ((h >> (a * 8)) & 255) as f32 * 0.00296) * light;
    }
    #[cfg(feature = "instancing")]
    if instance.color_id[3] == crate::visibility::OWNER_INSTANCES as f32 {
        // Painted surfaces read ambient visibility from material.y.
        return;
    }
    instance.material = [0.6, 0., 0.12, -1.];
}

impl Placement {
    pub(super) fn frustum(&self, reserve: bool) -> Frustum {
        // Admit a small guard band only on a device which can pick the
        // final cut. Never increase page, byte or triangle reservations.
        let mut clip = self.clip;
        if reserve {
            for axis in clip.0.as_chunks_mut::<4>().0 {
                axis[0] *= 0.94;
                axis[1] *= 0.94;
            }
        }
        Frustum::new(clip)
    }
}

impl Cache {
    #[cfg(any(feature = "geometry_views", feature = "instancing"))]
    pub(crate) fn draw_cached(
        &mut self,
        slot: u32,
        data: Instance,
        clip: M4,
        list: &mut List,
        instances: &mut Vec<Instance>,
        #[cfg(feature = "geometry_views")] painted: bool,
    ) -> bool {
        // Keep a hard per-pass cap. Remaining placements go through the
        // ordinary batched root path, including every unrefined placement.
        const LIMIT: usize = 64;
        let remaining = LIMIT.saturating_sub(list.calls.len() - list.terrain_end);
        if !self.active || remaining < 2 {
            return false;
        }
        #[cfg(feature = "instancing")]
        let detail = self.detail_only(slot);
        #[cfg(not(feature = "instancing"))]
        let detail = false;
        #[cfg(not(feature = "geometry_views"))]
        let painted = true;
        if detail != painted {
            return false;
        }
        #[cfg(feature = "geometry_views")]
        if !painted && !self.views_enabled() {
            return false;
        }
        if !self.has(slot) {
            return false;
        }
        let model = &self.models[&slot];
        let local = clip * transform(data);
        let f = Frustum::new(local);
        let mut pages = [0; LIMIT];
        #[cfg(feature = "geometry_views")]
        let mut visit = |id: u32, visible| {
            self.views.visit(
                (slot, id),
                &model.catalog.nodes[id as usize],
                local,
                visible,
                self.budget.error_px,
            )
        };
        #[cfg(not(feature = "geometry_views"))]
        let mut visit = |_, _| true;
        let n = cached_cover(model, &f, 0, &mut pages[..remaining], &mut visit);
        if n == 1 && pages[0] == 0 {
            return false;
        }
        if n == 0 {
            return true;
        }
        #[cfg(feature = "geometry_views")]
        self.views.drawn(n as u32);
        let first = instances.len() as u32;
        instances.push(data);
        list.visible += 1;
        for &id in &pages[..n] {
            let triangles = model.catalog.nodes[id as usize].triangles;
            list.calls.push(Draw {
                geometry: model.handles[id as usize],
                indices: triangles * 3,
                first,
                count: 1,
                offset: 0,
            });
            list.triangles += triangles;
        }
        true
    }
    pub(crate) fn begin(&mut self) {
        self.stamp += 1;
        #[cfg(feature = "geometry_views")]
        self.views.begin();
        self.stats = Stats::default();
        self.work.clear();
        self.todo.clear();
        self.wanted.clear();
        self.draws.clear();
    }
    pub(crate) fn place(&mut self, slot: u32, data: Instance, clip: M4, eye: V3) -> bool {
        self.place_key(slot, data.color_id[3] as u32, data, clip, eye, false)
    }
    #[cfg(feature = "instancing")]
    pub(crate) fn place_row(
        &mut self,
        slot: u32,
        row: usize,
        data: Instance,
        clip: M4,
        eye: V3,
        near: bool,
    ) -> bool {
        self.place_key(slot, PAINTED | row as u32, data, clip, eye, near)
    }
    fn place_key(
        &mut self,
        slot: u32,
        object: u32,
        data: Instance,
        clip: M4,
        eye: V3,
        _near: bool,
    ) -> bool {
        if !self.active {
            return false;
        }
        let Some(model) = self.models.get(&slot) else {
            return false;
        };
        #[cfg(feature = "instancing")]
        if model.detail_only && !_near {
            return false;
        }
        let Some((clip, eye, focal, _)) = view_of(data, clip, eye, self.height) else {
            return false;
        };
        let root = &model.catalog.nodes[0];
        let area = (root.radius / (root.center - eye).len().max(0.01))
            .clamp(0.002, 1.)
            .powi(2);
        let weight = area * (model.catalog.source_triangles as f32).sqrt();
        self.work.push(Placement {
            slot,
            object,
            data,
            clip,
            eye,
            focal,
            weight,
        });
        true
    }
    // Reserve a complete coarse cover first. Divide the remaining cache and
    // triangle budget across instances according to apparent screen footprint.
    pub(super) fn quotas(&self, reserve: bool) -> impl Fn(&Placement, &Model) -> (u32, u32, u64) {
        let roots = self.models.len() as u32;
        let mut coarse = 0u64;
        let mut weights = 0.;
        // A wheel may occupy only a tiny fraction of the body's projected
        // area. Do not ration a resource by screen area when every instance
        // can use its entire hierarchy. A near-detail page serves every
        // painted copy, also when the GPU chooses the final cut. Only
        // dispatch records and submitted triangles repeat per placement.
        #[cfg(feature = "instancing")]
        let mut counted = [false; MAX_MODEL_SLOTS as usize];
        let mut detail_pages = 0u64;
        let mut detail_bytes = 0u64;
        let mut detail_triangles = 0u64;
        for t in &self.work {
            let model = &self.models[&t.slot];
            coarse += model.catalog.nodes[0].triangles as u64;
            #[cfg(feature = "instancing")]
            let shared =
                model.detail_only && std::mem::replace(&mut counted[t.slot as usize], true);
            #[cfg(not(feature = "instancing"))]
            let shared = false;
            if reserve || !shared {
                detail_pages += (model.catalog.nodes.len() - 1) as u64;
            }
            if !shared {
                detail_bytes += model.detail_bytes;
            }
            detail_triangles += model.detail_triangles;
            weights += t.weight;
        }
        let spare = self
            .budget
            .triangles
            .saturating_sub(coarse.min(u32::MAX as u64) as u32);
        let room = self.budget.pages.saturating_sub(roots);
        let spare_bytes = u64::from(self.resident_limit() - self.root_bytes);
        move |t, model| {
            let nodes = &model.catalog.nodes;
            let share = t.weight / weights;
            let pages = if detail_pages <= u64::from(room) {
                nodes.len() as u32
            } else {
                1 + (room as f32 * share).floor() as u32
            };
            let triangles = nodes[0].triangles
                + if detail_triangles <= u64::from(spare) {
                    model.detail_triangles as u32
                } else {
                    (spare as f32 * share).floor() as u32
                };
            let bytes = nodes[0].gpu_bytes()
                + if detail_bytes <= spare_bytes {
                    model.detail_bytes
                } else {
                    (spare_bytes as f64 * f64::from(share)) as u64
                };
            (pages, triangles, bytes)
        }
    }
    fn plan(
        &mut self,
        mut hidden: impl FnMut(&Instance, &crate::cluster::Node) -> bool,
        reserve: bool,
    ) {
        let quota = self.quotas(reserve);
        let mut history_words = 0usize;
        let mut scratch = Cut::default();
        for (idx, t) in self.work.iter().enumerate() {
            let model = self.models.get_mut(&t.slot).unwrap();
            let nodes = &model.catalog.nodes;
            let (pages, triangles, bytes) = quota(t, model);
            let frustum = t.frustum(reserve);
            let v = View {
                eye: t.eye,
                frustum: Some(&frustum),
                focal_px: t.focal,
                threshold: self.budget.error_px * if reserve { 0.75 } else { 1. },
                triangles,
                pages,
            };
            let cut = if pages > 1 && history_words + nodes.len() <= (1 << 20) {
                history_words += nodes.len();
                let (stamp, cut) = model.histories.entry(t.object).or_default();
                *stamp = self.stamp;
                cut
            } else {
                &mut scratch
            };
            if pages == 1 {
                if !frustum.box_visible(nodes[0].center, nodes[0].extent)
                    || hidden(&t.data, &nodes[0])
                {
                    self.stats.culled += 1;
                    self.stats.tested += 1;
                    continue;
                }
                self.stats.limited += u32::from(nodes.len() > 1);
                self.stats.tested += 1;
                self.stats.instances += 1;
                self.stats.source_triangles += u64::from(model.catalog.source_triangles);
                self.stats.worst_error_px = self
                    .stats
                    .worst_error_px
                    .max(nodes[0].projected_error(t.eye, t.focal));
                self.draws
                    .push(PageDraw::new(idx, t.slot, 0, model.handles[0], &nodes[0]));
                continue;
            }
            // The common roots are already charged. Distribute the remaining
            // bytes as well as pages across instances *before* requesting I/O.
            cut.update_bounded(
                &model.catalog,
                v,
                |i| model.handles[i as usize] != 0,
                |i| hidden(&t.data, &nodes[i as usize]),
                bytes,
            );
            self.stats.tested += cut.tested;
            self.stats.culled += cut.culled;
            self.stats.fallbacks += cut.fallbacks;
            self.stats.limited += cut.limited;
            self.stats.worst_error_px = self.stats.worst_error_px.max(cut.max_error_px);
            if !cut.draw.is_empty() {
                self.stats.instances += 1;
                self.stats.source_triangles += u64::from(model.catalog.source_triangles);
            }
            for &id in &cut.keep {
                if id != 0 {
                    let handle = model.handles[id as usize];
                    self.slots[(handle - BASE) as usize].as_mut().unwrap().last = self.stamp;
                }
            }
            for &id in &cut.draw {
                self.draws.push(PageDraw::new(
                    idx,
                    t.slot,
                    id,
                    model.handles[id as usize],
                    &nodes[id as usize],
                ));
            }
            for &id in &cut.requests {
                let key = (t.slot, id);
                if self.wanted.insert(key)
                    && !self.pending.contains_key(&key)
                    && model
                        .failures
                        .get(&id)
                        .is_none_or(|&until| self.stamp >= until)
                {
                    let score =
                        nodes[nodes[id as usize].parent as usize].projected_error(t.eye, t.focal);
                    self.todo.push((score, key));
                }
            }
        }
        for m in self.models.values_mut() {
            m.histories.retain(|_, (stamp, _)| *stamp == self.stamp);
        }
        self.stats.requested = self.wanted.len() as u32;
    }
    pub(super) fn service(&mut self) {
        self.todo
            .sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        #[cfg(feature = "geometry_views")]
        let (mut reads, mut bytes, max_pending) = self.views.allowance();
        #[cfg(not(feature = "geometry_views"))]
        let (mut reads, mut bytes, max_pending) = (0, 0, MAX_IN_FLIGHT);
        for i in 0..self.todo.len() {
            let (_, key) = self.todo[i];
            if reads >= self.budget.uploads {
                break;
            }
            let model = &self.models[&key.0];
            let req = model.request(key.0, key.1);
            // The shared window is strict, including the first indivisible page.
            #[cfg(feature = "stream_budget")]
            if let Some(g) = self.stream {
                if g.issued >= g.work {
                    break;
                }
                if req.length > g.network.saturating_sub(g.used) {
                    continue;
                }
            }
            // Permit one indivisible page larger than a frame's soft I/O cap.
            if reads > 0 && bytes + req.length > self.budget.transfer_bytes {
                continue;
            }
            if matches!(model.source, Source::External) {
                if self.pending.len() >= max_pending {
                    continue;
                }
                let page_bytes = size_of_page(&model.catalog.nodes[key.1 as usize]);
                if self.root_bytes + page_bytes > self.resident_limit() {
                    self.stats.limited += 1;
                    continue;
                }
                self.pending.insert(key, req);
                self.outgoing.push(req);
            } else {
                if !self.make_room(key) {
                    self.stats.limited += 1;
                    continue;
                }
                match self.models.get_mut(&key.0).unwrap().read(req) {
                    Ok(mesh) => self.upload(key, &mesh),
                    Err(_) => self.fault(key),
                }
            }
            #[cfg(feature = "stream_budget")]
            if let Some(g) = self.stream.as_mut() {
                g.used += req.length;
                g.issued += 1;
            }
            bytes += req.length;
            reads += 1;
        }
        #[cfg(feature = "geometry_views")]
        self.views.spent(reads, bytes);
    }

    pub(crate) fn collect(
        &mut self,
        list: &mut List,
        instances: &mut Vec<Instance>,
        hidden: impl FnMut(&Instance, &crate::cluster::Node) -> bool,
    ) {
        if self.models.is_empty() || !self.active {
            return;
        }
        #[cfg(all(feature = "gpu_geometry", target_arch = "wasm32"))]
        let reserve = jobs::enabled(self.work.len(), self.budget.pages);
        #[cfg(not(all(feature = "gpu_geometry", target_arch = "wasm32")))]
        let reserve = false;
        #[cfg(all(feature = "geometry_traversal", target_arch = "wasm32"))]
        if reserve && self.traverse(list, instances) {
            self.service();
            return;
        }
        self.plan(hidden, reserve);
        #[cfg(all(feature = "gpu_geometry", target_arch = "wasm32"))]
        if reserve && self.indirect(list, instances) {
            self.service();
            return;
        }
        self.service();
        // Stable logical order, independent of HTTP response order and
        // the transient physical buffer slots assigned by the cache.
        self.draws.sort_unstable_by_key(|x| (x.logical, x.instance));
        // Reuse a single transform and material for every unshared page
        // of a model. This also keeps instance offsets stable across cuts.
        let base = instances.len() as u32;
        let singles = !self.debug_clusters && self.draws.iter().any(|d| d.logical & 0x3ffff != 0);
        if singles {
            instances.extend(self.work.iter().map(|x| x.data));
        }
        for group in self.draws.chunk_by(|a, b| a.logical == b.logical) {
            let count = group.len() as u32;
            let PageDraw {
                geometry,
                triangles,
                logical,
                depth,
                instance,
            } = group[0];
            let first = if count == 1 && singles {
                base + instance
            } else {
                let first = instances.len() as u32;
                for item in group {
                    let mut data = self.work[item.instance as usize].data;
                    if self.debug_clusters {
                        debug(&mut data, logical & 0x3ffff, depth);
                    }
                    instances.push(data);
                }
                first
            };
            list.calls.push(Draw {
                geometry,
                indices: triangles * 3,
                first,
                count,
                offset: 0,
            });
            self.stats.drawn_triangles = self
                .stats
                .drawn_triangles
                .saturating_add(triangles.saturating_mul(count));
            self.stats.drawn_pages += count;
            self.stats.draw_calls += 1;
        }
        list.triangles = list.triangles.saturating_add(self.stats.drawn_triangles);
        list.visible += self.stats.instances;
    }
}
