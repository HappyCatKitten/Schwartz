//! Optional asynchronous catalog traversal. GPU proposals authorize neither
//! I/O nor draw handles. Validate every split against the current placement,
//! mount and quotas, then publish only complete visible sibling sets.
use super::*;

const MAX_CATALOG: usize = 131_072;
const WAITING: u32 = u32::MAX;
const MOVED: u32 = 1 << 30;
const PROVISIONAL: u32 = 1 << 31;

struct Split {
    active: bool,
    ready: bool,
    omit: [bool; 2],
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "gpu")]
extern "C" {
    // All calls are synchronous. Null input queries capabilities or reports
    // a rejection when count is one. Non-null input with null output
    // stages immutable hierarchy metadata. With both pointers present, queue
    // the current views and copy only completed scores from earlier frames.
    fn geometry_traversal(
        input: *const u8,
        count: usize,
        out: *mut u32,
        rows: usize,
        revision: u32,
    ) -> i32;
}

#[repr(C)]
struct Branch {
    center_error: [f32; 4],
    extent: [f32; 4],
    // Local child indices, triangles, resident cost in bytes.
    links: [u32; 4],
}

#[derive(Default)]
pub(super) struct Planner {
    // Slot, generation, offset into the packed catalog.
    catalog: Vec<[u32; 3]>,
    // Each input owns two header rows, then at most one row per split.
    inputs: Vec<[u32; 8]>,
    answers: Vec<[u32; 2]>,
    poses: Vec<(u32, u32, M4, [f32; 4])>,
    revision: u32,
}

impl Planner {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn mode() -> i32 {
        // SAFETY: The zero-length query does not touch memory.
        unsafe { geometry_traversal(std::ptr::null(), 0, std::ptr::null_mut(), 0, 0) }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn rejected() {
        // SAFETY: The null-pointer status call does not touch memory.
        unsafe {
            geometry_traversal(std::ptr::null(), 1, std::ptr::null_mut(), 0, 0);
        }
    }

    fn metadata(
        &mut self,
        models: &BTreeMap<u32, Model>,
        force: bool,
    ) -> Result<Option<Vec<Branch>>, ()> {
        if !force
            && self.catalog.len() == models.len()
            && self
                .catalog
                .iter()
                .zip(models)
                .all(|(&[key, generation, _], (&slot, model))| {
                    key == slot && generation == model.generation
                })
        {
            return Ok(None);
        }
        let total: usize = models.values().map(|m| m.catalog.nodes.len()).sum();
        if total > MAX_CATALOG {
            return Err(());
        }
        self.catalog.clear();
        let mut branches = Vec::with_capacity(total);
        for (&slot, model) in models {
            self.catalog
                .push([slot, model.generation, branches.len() as u32]);
            branches.extend(model.catalog.nodes.iter().map(|n| Branch {
                center_error: n.center.with(n.error),
                extent: n.extent.with(0.),
                links: [
                    n.children[0],
                    n.children[1],
                    n.triangles,
                    n.gpu_bytes() as u32,
                ],
            }));
        }
        Ok(Some(branches))
    }

    fn prepare(&mut self, c: &Cache) -> bool {
        // A complete, immutable catalog can be traversed once for a fixed
        // frustum. Residency changes never affect the traversal input.
        let poses = c
            .work
            .iter()
            .map(|t| (t.slot, t.object, t.clip, t.eye.with(t.focal)));
        if self.poses.len() != c.work.len() || !self.poses.iter().copied().eq(poses.clone()) {
            self.revision = self.revision.wrapping_add(1);
            self.poses.clear();
            self.poses.extend(poses);
        }
        let quotas = c.quotas(true);
        self.inputs.clear();
        self.answers.clear();
        for t in &c.work {
            let model = &c.models[&t.slot];
            let nodes = &model.catalog.nodes;
            let (pages, triangles, bytes) = quotas(t, model);
            let max = ((pages - 1) as usize).min(nodes.len() - 1) / 2;
            let Ok(i) = self.catalog.binary_search_by_key(&t.slot, |row| row[0]) else {
                return false;
            };
            self.inputs.push([
                self.catalog[i][2],
                self.answers.len() as u32,
                max as u32,
                triangles - nodes[0].triangles,
                (bytes - nodes[0].gpu_bytes()) as u32,
                c.budget.error_px.to_bits(),
                t.slot,
                t.object,
            ]);
            self.answers
                .resize(self.answers.len() + 2 + max, [WAITING, 0]);
        }
        self.answers.len() <= 2 * MAX_NODES
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn plan(&mut self, c: &mut Cache, mode: i32) -> bool {
        let Ok(next) = self.metadata(&c.models, mode == 2) else {
            return false;
        };
        if let Some(data) = next {
            // SAFETY: The host copies this initialized array into GPU-owned
            // storage before returning. No vertex or index payloads are staged.
            if unsafe {
                geometry_traversal(data.as_ptr().cast(), data.len(), std::ptr::null_mut(), 0, 0)
            } == 0
            {
                self.catalog.clear();
                return false;
            }
        }
        if !self.prepare(c) {
            return false;
        }
        // SAFETY: Both spans are initialized and disjoint. The host only
        // writes within the output array while this call is active.
        if unsafe {
            geometry_traversal(
                self.inputs.as_ptr().cast(),
                self.inputs.len(),
                self.answers.as_mut_ptr().cast(),
                self.answers.len(),
                self.revision,
            )
        } == 0
        {
            return false;
        }
        self.apply(c)
    }

    fn apply(&self, c: &mut Cache) -> bool {
        let mut proposed = BTreeMap::<u32, Split>::new();
        let mut requests = BTreeMap::new();
        for (index, t) in c.work.iter().enumerate() {
            let [_, start, cap, mut triangles, mut bytes, ..] = self.inputs[index];
            let rows = &self.answers[start as usize..];
            let [count, error] = rows[0];
            let model = &c.models[&t.slot];
            let nodes = &model.catalog.nodes;
            let provisional = count != WAITING && count & PROVISIONAL != 0;
            let moved = count & MOVED != 0;
            if provisional && cap > 0 {
                c.stats.requested += 1;
            }
            let count = if count == WAITING {
                // A new placement can always draw its root while waiting.
                c.stats.requested += u32::from(cap > 0);
                c.stats.fallbacks += u32::from(cap > 0);
                0
            } else {
                let count = count & !(MOVED | PROVISIONAL);
                if count > cap || !f32::from_bits(error).is_finite() || f32::from_bits(error) < 0. {
                    return false;
                }
                let [tested, limits] = rows[1];
                c.stats.tested = c.stats.tested.saturating_add(tested);
                c.stats.culled += limits & 65535;
                c.stats.limited += limits >> 16;
                c.stats.worst_error_px = c.stats.worst_error_px.max(f32::from_bits(error));
                count
            };
            proposed.clear();
            let mut frustum = None;
            for &[packed, bits] in &rows[2..2 + count as usize] {
                let id = packed & 0x3fff_ffff;
                let score = f32::from_bits(bits);
                let Some(node) = nodes.get(id as usize) else {
                    return false;
                };
                if node.is_leaf() || proposed.contains_key(&id) || !score.is_finite() || score < 0.
                {
                    return false;
                }
                let (mut active, mut ready) = if id == 0 {
                    (true, true)
                } else {
                    let Some(parent) = proposed.get(&node.parent) else {
                        return false;
                    };
                    let side = usize::from(nodes[node.parent as usize].children[1] == id);
                    (parent.active && !parent.omit[side], parent.ready)
                };
                let pair = node.children.map(|i| &nodes[i as usize]);
                let delta = (pair[0].triangles + pair[1].triangles).saturating_sub(node.triangles);
                let extra = pair[0].gpu_bytes() + pair[1].gpu_bytes();
                if delta > triangles || extra > u64::from(bytes) {
                    return false;
                }
                triangles -= delta;
                bytes -= extra as u32;
                // A frustum hint can save a read only after confirmation with
                // this placement, including the guard band for jitter. When
                // poses differ, check both sides of each proposed split.
                // Keep full-pair reservations even if one page is skipped.
                let mut omit = [false; 2];
                let hints = if moved { 3 } else { packed >> 30 };
                if active && hints != 0 {
                    let f = frustum.get_or_insert_with(|| t.frustum(true));
                    for side in 0..2 {
                        let child = pair[side];
                        omit[side] =
                            hints & (1 << side) != 0 && !f.box_visible(child.center, child.extent);
                    }
                    active = omit != [true, true];
                }
                ready &= active;
                // Request the whole desired subtree without waiting a frame
                // per level. Shallower pairs take precedence under pressure.
                let priority = (49 - node.depth) as f32 + 0.99 * score / (score + 64.);
                for (side, child) in node.children.into_iter().enumerate() {
                    if !active || omit[side] {
                        continue;
                    }
                    let handle = model.handles[child as usize];
                    if handle != 0 {
                        c.slots[(handle - BASE) as usize].as_mut().unwrap().last = c.stamp;
                    } else {
                        ready = false;
                        if provisional {
                            continue;
                        }
                        let key = (t.slot, child);
                        c.wanted.insert(key);
                        if !c.pending.contains_key(&key)
                            && model
                                .failures
                                .get(&child)
                                .is_none_or(|&until| c.stamp >= until)
                        {
                            let old = requests.entry(key).or_insert(0f32);
                            *old = old.max(priority);
                        }
                    }
                }
                proposed.insert(
                    id,
                    Split {
                        active,
                        ready,
                        omit,
                    },
                );
            }
            // Until all currently needed siblings arrive use their parent.
            let expanded = |id| proposed.get(&id).is_some_and(|s| s.ready);
            let mut emit = |id: u32| {
                let handle = model.handles[id as usize];
                c.draws.push(PageDraw::new(
                    index,
                    t.slot,
                    id,
                    handle,
                    &nodes[id as usize],
                ));
                if proposed.get(&id).is_some_and(|s| s.active && !s.ready) {
                    c.stats.fallbacks += 1;
                }
            };
            if !expanded(0) {
                emit(0);
            }
            for (&id, split) in &proposed {
                if split.ready {
                    for (side, child) in nodes[id as usize].children.into_iter().enumerate() {
                        if !split.omit[side] && !expanded(child) {
                            emit(child);
                        }
                    }
                }
            }
            c.stats.instances += 1;
            c.stats.source_triangles += u64::from(model.catalog.source_triangles);
        }
        c.stats.requested += c.wanted.len() as u32;
        c.todo
            .extend(requests.into_iter().map(|(key, score)| (score, key)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtual_geometry::tests::{external, model, step};

    fn fixture() -> (Cache, Planner) {
        let data = model();
        let mut c = Cache::default();
        c.install(0, external(&data)).unwrap();
        step(&mut c, 1);
        c.pending.clear();
        c.take_requests();
        c.begin();
        let eye = crate::math::v(0., 3.1, 2.4);
        let clip = crate::scene::Camera::new(eye, crate::math::ZERO, 70.)
            .matrices(1., [0., 0.])
            .0;
        c.place(
            0,
            Instance::new(M4::IDENTITY, Default::default(), 1),
            clip,
            eye,
        );
        let mut p = Planner::default();
        let catalog = p.metadata(&c.models, false).unwrap().unwrap();
        assert_eq!(catalog.len(), c.models[&0].catalog.nodes.len());
        assert_eq!(
            catalog[0].links[0],
            c.models[&0].catalog.nodes[0].children[0]
        );
        assert!(p.metadata(&c.models, false).unwrap().is_none());
        assert!(p.prepare(&c));
        p.answers[0] = [0, 0];
        p.answers[1] = [0, 0];
        (c, p)
    }

    #[test]
    fn deep_demand_can_arrive_before_the_parent_pair() {
        let (mut c, mut p) = fixture();
        let [a, b] = c.models[&0].catalog.nodes[0].children;
        p.answers[0] = [2, 0];
        p.answers[1] = [5, 0];
        p.answers[2] = [0, 4f32.to_bits()];
        p.answers[3] = [a, 30f32.to_bits()];
        assert!(p.apply(&mut c));
        assert_eq!(c.draws.len(), 1);
        assert_eq!(c.draws[0].logical, 0);
        assert_eq!(c.todo.len(), 4);
        let score = |id| c.todo.iter().find(|x| x.1 .1 == id).unwrap().0;
        assert!(score(b) > score(c.models[&0].catalog.nodes[a as usize].children[0]));
        assert_eq!(score(a), score(b));
        let data = model();
        c.install(0, external(&data)).unwrap();
        assert!(p.metadata(&c.models, false).unwrap().is_some());
    }

    #[test]
    fn stale_or_invalid_decisions_never_authorize_unbudgeted_io() {
        for case in 0..9 {
            let (mut c, mut p) = fixture();
            p.answers[0] = [1, 0];
            p.answers[2] = [0, 2f32.to_bits()];
            match case {
                0 => p.answers[0][0] = p.inputs[0][2] + 1,
                1 => p.answers[2][0] = u32::MAX,
                2 => p.answers[2][0] = 1,
                3 => p.answers[2][1] = f32::NAN.to_bits(),
                4 => p.answers[2][1] = (-1f32).to_bits(),
                5 => p.inputs[0][4] = 0,
                6 => {
                    p.answers[0][0] = 2;
                    p.answers[3] = p.answers[2];
                }
                7 => p.answers[0][1] = (-1f32).to_bits(),
                _ => p.answers[0][1] = f32::INFINITY.to_bits(),
            }
            assert!(!p.apply(&mut c));
            assert!(c.todo.is_empty());
            assert!(c.take_requests().is_empty());
        }
    }

    #[test]
    fn cold_frame_always_has_a_root_and_stays_unsettled() {
        let (mut c, mut p) = fixture();
        p.answers[0] = [WAITING, 0];
        assert!(p.apply(&mut c));
        assert_eq!(c.draws.len(), 1);
        assert_eq!(c.draws[0].logical, 0);
        assert!(c.todo.is_empty() && c.stats.requested > 0);
    }

    #[test]
    fn recheck_sibling_hints_and_keep_the_parent_when_a_missing_side_enters() {
        let (mut c, mut p) = fixture();
        let nodes = &c.models[&0].catalog.nodes;
        let [a, b] = nodes[0].children;
        let delta = nodes[a as usize].center - nodes[b as usize].center;
        let axis = if delta.x.abs() > delta.z.abs() { 0 } else { 2 };
        let mut shifted = M4::IDENTITY;
        shifted.0[12 + axis] = 1.15 * delta.array()[axis].signum();
        c.work[0].clip = shifted;
        p.answers[0] = [1, 0];
        p.answers[2] = [1 << 30, 2f32.to_bits()];
        assert!(p.apply(&mut c));
        assert_eq!(c.draws[0].logical, 0);
        assert_eq!(c.todo.len(), 1);
        assert_eq!(c.todo[0].1, (0, b));
        let mesh = c.models[&0].catalog.mesh(b, &model()).unwrap();
        c.upload((0, b), &mesh);
        let mut check = |clip, expected| {
            c.work[0].clip = clip;
            c.todo.clear();
            c.draws.clear();
            c.wanted.clear();
            assert!(p.apply(&mut c));
            assert_eq!(c.draws.len(), 1);
            assert_eq!(c.draws[0].logical, expected);
            assert_eq!(c.todo.len(), usize::from(expected == 0));
            if expected == 0 {
                assert_eq!(c.todo[0].1, (0, a));
            }
        };
        check(shifted, b);
        check(M4::IDENTITY, 0);
        // A visible failed page should leave a full fallback in place.
        c.models
            .get_mut(&0)
            .unwrap()
            .failures
            .insert(a, c.stamp + 10);
        c.todo.clear();
        c.draws.clear();
        c.wanted.clear();
        assert!(p.apply(&mut c));
        assert!(c.todo.is_empty());
        assert_eq!(c.draws[0].logical, 0);
    }

    #[test]
    fn moving_past_a_proposed_subtree_drops_all_its_reads() {
        let (mut c, mut p) = fixture();
        c.work[0].clip = M4::IDENTITY;
        c.work[0].clip.0[12] = 4.;
        let [a, _] = c.models[&0].catalog.nodes[0].children;
        p.answers[0] = [MOVED | 2, 0];
        p.answers[2] = [0, 2f32.to_bits()];
        p.answers[3] = [a, 1f32.to_bits()];
        assert!(p.apply(&mut c));
        assert!(c.todo.is_empty() && c.wanted.is_empty());
        assert_eq!(c.draws.len(), 1);
        assert_eq!(c.draws[0].logical, 0);
        assert_eq!(c.stats.fallbacks, 0);
    }

    #[test]
    fn a_reset_can_reuse_residents_but_never_requests_stale_children() {
        let (mut c, mut p) = fixture();
        let revision = p.revision;
        assert!(p.prepare(&c));
        assert_eq!(revision, p.revision);
        c.work[0].focal += 1.;
        assert!(p.prepare(&c));
        assert_ne!(revision, p.revision);
        p.answers[0] = [0x8000_0001, 0];
        p.answers[1] = [3, 0];
        p.answers[2] = [0, 4f32.to_bits()];
        assert!(p.apply(&mut c));
        assert_eq!(c.draws.len(), 1);
        assert_eq!(c.draws[0].logical, 0);
        assert!(c.wanted.is_empty() && c.todo.is_empty() && c.stats.requested > 0);
    }

    #[test]
    fn a_teleport_with_one_sibling_evicts_detail_without_losing_the_cover() {
        let (mut c, mut p) = fixture();
        let data = model();
        let [a, b] = c.models[&0].catalog.nodes[0].children;
        let delta = {
            let nodes = &c.models[&0].catalog.nodes;
            nodes[a as usize].center - nodes[b as usize].center
        };
        let axis = if delta.x.abs() > delta.z.abs() { 0 } else { 2 };
        let mut away = M4::IDENTITY;
        away.0[12 + axis] = 1.15 * delta.array()[axis].signum();
        let mut back = away;
        back.0[12 + axis] *= -1.;
        let mesh = c.models[&0].catalog.mesh(b, &data).unwrap();
        c.upload((0, b), &mesh);

        // These proposals all came from the first view. On reversal, the
        // hinted-away page is necessary again but has not arrived.
        for (pose, expected) in [(away, b), (back, 0), (M4::IDENTITY, 0), (away, b)] {
            c.work[0].clip = pose;
            c.draws.clear();
            c.wanted.clear();
            c.todo.clear();
            assert!(p.prepare(&c));
            p.answers[0] = [MOVED | 1, 0];
            p.answers[1] = [0, 0];
            p.answers[2] = [1 << 30, 1f32.to_bits()];
            assert!(p.apply(&mut c));
            assert_eq!(c.draws.len(), 1);
            assert_eq!(c.draws[0].logical, expected);
            assert_eq!(c.draws[0].geometry, c.models[&0].handles[expected as usize]);
            assert_eq!(c.wanted.contains(&(0, a)), expected == 0);
        }

        // Force a single root while a stale deep answer is still in flight.
        // The host truncates the previous priority list to the new quota.
        c.set_budget(Budget {
            pages: 1,
            triangles: 1,
            ..c.budget
        })
        .unwrap();
        assert_eq!(c.models[&0].handles[b as usize], 0);
        for pose in [back, away, M4::IDENTITY] {
            c.work[0].clip = pose;
            c.draws.clear();
            c.wanted.clear();
            c.todo.clear();
            assert!(p.prepare(&c));
            assert_eq!(p.inputs[0][2], 0);
            p.answers[0] = [MOVED | PROVISIONAL, 0];
            p.answers[1] = [0, 0];
            assert!(p.apply(&mut c));
            assert!(c.wanted.is_empty() && c.todo.is_empty());
            assert_eq!(c.draws.len(), 1);
            assert_eq!(c.draws[0].logical, 0);
            assert_eq!(c.draws[0].geometry, c.models[&0].handles[0]);
            let mut plan = Plan::default();
            assert!(plan.build(&c.models, &c.work, &c.draws, 0, c.budget.error_px, false));
            assert_eq!(plan.groups[0].handle, c.models[&0].handles[0]);
            assert_eq!(plan.nodes[0].links[0], NONE);
            assert!(plan.nodes[0].extent_threshold[3] < 0.);
        }
    }
}
