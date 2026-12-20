//! Secondary demand belongs to the cached image it serves. An unchanged
//! shadow map or mirror keeps its frontier without rerunning visibility.
//! All decisions below concern physical pages, never primary draw commands.
use super::*;
use crate::{cluster::Node, visibility::View as Pass};

#[derive(Default, Debug, Clone, Copy)]
pub struct ViewStats {
    /// Unique optional pages held or requested by the camera.
    pub camera: u32,
    /// Optional pages demanded by the latest image of each class.
    pub shadow: u32,
    pub reflection: u32,
    pub capture: u32,
    /// Unique pages used by more than one class, including the camera.
    pub shared: u32,
    pub resident: u32,
    pub requested: u32,
    pub issued: u32,
    pub limited: u32,
    pub shadow_draws: u32,
    pub reflection_draws: u32,
    pub capture_draws: u32,
}

const NEAR: usize = 0;
const FAR: usize = 1;
const MOVING: usize = 2;
const MIRROR: usize = 3;
const CAPTURE: usize = 4;
const SHADOW: u8 = 1;
const REFLECTION: u8 = 2;
const LIGHTING: u8 = 4;
const CAMERA: u8 = 8;

#[derive(Default, Clone, Copy)]
struct Need {
    users: [u8; 2],
    error: f32,
}
#[derive(Default)]
struct Demand {
    visited: bool,
    nodes: BTreeMap<Key, Need>,
}
#[derive(Default)]
pub(super) struct ViewSet {
    disabled: bool,
    demand: [Demand; CAPTURE + 6],
    /// Pending keys added only by auxiliary passes, excluding camera demand.
    extra: Vec<Key>,
    #[cfg(feature = "probes")]
    face: usize,
    current: usize,
    height: f32,
    stats: ViewStats,
    reads: u32,
    bytes: u32,
    secondary: bool,
}

impl ViewSet {
    pub(super) fn reset(&mut self) {
        *self = Self {
            disabled: self.disabled,
            ..Self::default()
        };
    }
    pub(super) fn begin(&mut self) {
        self.extra.clear();
        self.stats = ViewStats::default();
        for demand in &mut self.demand {
            demand.visited = false;
        }
        self.reads = 0;
        self.bytes = 0;
        self.secondary = false;
    }
    pub(super) fn allowance(&self) -> (u32, u32, usize) {
        // Keep 24 out of 32 external slots free for fresh camera work, even
        // if the application has deliberately delayed all auxiliary replies.
        (
            self.reads,
            self.bytes,
            if self.secondary {
                MAX_IN_FLIGHT / 4
            } else {
                MAX_IN_FLIGHT
            },
        )
    }
    pub(super) fn spent(&mut self, reads: u32, bytes: u32) {
        if self.secondary {
            self.stats.issued = reads - self.reads;
        }
        self.reads = reads;
        self.bytes = bytes;
    }
    pub(super) fn drawn(&mut self, count: u32) {
        match self.current {
            MIRROR => self.stats.reflection_draws += count,
            CAPTURE.. => self.stats.capture_draws += count,
            _ => self.stats.shadow_draws += count,
        }
    }
    pub(super) fn visit(
        &mut self,
        key: Key,
        node: &Node,
        clip: M4,
        visible: [bool; 2],
        threshold: f32,
    ) -> bool {
        if self.disabled {
            return true;
        }
        if !visible[0] && !visible[1] {
            return true;
        }
        // Project the local error at the nearest possible depth. A light's
        // orthographic matrix has w = 1. A reflected eye needs no special case.
        let w = clip.row(3);
        let axis = V3::from(&w);
        let nearest = (axis.dot(node.center) + w[3] - axis.abs().dot(node.extent)).max(1e-5);
        let focal = 0.5 * self.height * V3::from(&clip.row(1)).len();
        let error = node.error * focal / nearest;
        if threshold > 0. && error <= threshold {
            return false;
        }
        let nodes = &mut self.demand[self.current].nodes;
        if nodes.len() >= MAX_SLOTS as usize && !nodes.contains_key(&key) {
            self.stats.limited += 1;
            return false;
        }
        let need = nodes.entry(key).or_default();
        let class = match self.current {
            MIRROR => REFLECTION,
            CAPTURE.. => LIGHTING,
            _ => SHADOW,
        };
        for (i, seen) in visible.into_iter().enumerate() {
            if seen {
                need.users[i] |= class;
            }
        }
        need.error = need.error.max(error);
        true
    }
}

impl Cache {
    pub fn views_enabled(&self) -> bool {
        !self.views.disabled
    }
    pub fn view_stats(&self) -> ViewStats {
        self.views.stats
    }
    pub fn set_views(&mut self, enabled: bool) {
        if self.views_enabled() == enabled {
            return;
        }
        for key in &self.views.extra {
            self.wanted.remove(key);
        }
        self.views.disabled = !enabled;
        self.views.reset();
        self.secondary_dirty = Some(self.stamp);
    }
    #[cfg(feature = "probes")]
    pub(crate) fn view_face(&mut self, face: usize) {
        self.views.face = face;
    }
    pub(crate) fn view_pass(&mut self, view: Pass, quality: u32) {
        if self.views.disabled || !self.active || self.models.is_empty() {
            return;
        }
        let q = quality.min(3) as usize;
        let side = [1024, 1536, 2048, 3072][q];
        let (index, height) = match view {
            Pass::Primary => return,
            Pass::Reflection => (MIRROR, self.height / [4, 3, 2, 2][q]),
            Pass::SunNear => (NEAR, side),
            Pass::SunFar => (FAR, side),
            Pass::MovingShadow => (MOVING, side / 2),
            #[cfg(feature = "probes")]
            Pass::Probe => (CAPTURE + self.views.face, [96, 144, 224, 320][q]),
        };
        let bucket = &mut self.views.demand[index];
        // Atlas updates share demand. Cubemap faces persist independently.
        if !bucket.visited {
            bucket.nodes.clear();
            bucket.visited = true;
        }
        self.views.current = index;
        self.views.height = height.max(1) as f32;
    }

    pub(crate) fn finish_views(&mut self, mirror: bool, probes: bool) {
        if !self.active || self.views.disabled || self.models.is_empty() {
            return;
        }
        if !mirror {
            self.views.demand[MIRROR].nodes.clear();
        }
        if !probes {
            for view in &mut self.views.demand[CAPTURE..] {
                view.nodes.clear();
            }
        }
        let mut pairs = BTreeMap::<Key, Need>::new();
        for view in &self.views.demand {
            for (&key, demand) in &view.nodes {
                let need = pairs.entry(key).or_default();
                for i in 0..2 {
                    need.users[i] |= demand.users[i];
                }
                need.error = need.error.max(demand.error);
            }
        }
        // Reserve every camera page including delayed and still unissued
        // requests before admitting optional pairs. Physical pages shared by
        // several instances or passes are charged exactly once.
        let mut admitted = self.wanted.clone();
        for resident in self.slots.iter().flatten() {
            if resident.last == self.stamp {
                admitted.insert(resident.key);
            }
        }
        let mut pages =
            (self.budget.pages - self.models.len() as u32).saturating_sub(admitted.len() as u32);
        let mut bytes = self.budget.bytes - self.root_bytes;
        for &(slot, page) in &admitted {
            bytes = bytes.saturating_sub(size_of_page(
                &self.models[&slot].catalog.nodes[page as usize],
            ));
        }
        self.views.stats.camera = admitted.len() as u32;
        // Breadth before depth preserves a complete fallback for all classes.
        // On ties, favor shared pages, projected error, then archive order.
        let mut ranked = pairs.into_iter().collect::<Vec<_>>();
        let rank = |&(key, need): &(Key, Need)| {
            let node = &self.models[&key.0].catalog.nodes[key.1 as usize];
            (
                node.depth,
                std::cmp::Reverse((need.users[0] | need.users[1]).count_ones()),
                std::cmp::Reverse(need.error.to_bits()),
                key,
            )
        };
        ranked.sort_unstable_by_key(rank);
        self.todo.clear();
        for ((slot, parent), need) in ranked {
            let model = &self.models[&slot];
            let children = model.catalog.nodes[parent as usize].children;
            let mut required = 0;
            let mut size = 0;
            for (id, &users) in children.into_iter().zip(&need.users) {
                if users == 0 {
                    continue;
                }
                let shared = admitted.contains(&(slot, id));
                let stats = &mut self.views.stats;
                stats.shadow += u32::from(users & SHADOW != 0);
                stats.reflection += u32::from(users & REFLECTION != 0);
                stats.capture += u32::from(users & LIGHTING != 0);
                let roles = users | if shared { CAMERA } else { 0 };
                stats.shared += u32::from(roles.count_ones() > 1);
                if !shared {
                    required += 1;
                    size += size_of_page(&model.catalog.nodes[id as usize]);
                }
            }
            if (parent != 0 && !admitted.contains(&(slot, parent)))
                || required > pages
                || size > bytes
            {
                self.views.stats.limited += 1;
                continue;
            }
            pages -= required;
            bytes -= size;
            for (id, users) in children.into_iter().zip(need.users) {
                if users == 0 {
                    continue;
                }
                let key = (slot, id);
                let handle = model.handles[id as usize];
                admitted.insert(key);
                if handle != 0 {
                    self.slots[(handle - BASE) as usize].as_mut().unwrap().last = self.stamp;
                    self.views.stats.resident += 1;
                } else if self.wanted.insert(key) {
                    self.views.extra.push(key);
                    self.views.stats.requested += 1;
                    if !self.pending.contains_key(&key)
                        && model
                            .failures
                            .get(&id)
                            .is_none_or(|&until| self.stamp >= until)
                    {
                        // service sorts descending. Keep the assigned pair order.
                        self.todo.push((-(self.todo.len() as f32), key));
                    }
                }
            }
        }
        // Preserve the planner's asynchronous traversal tokens too.
        self.stats.requested += self.views.stats.requested;
        self.views.secondary = true;
        self.service();
        self.views.secondary = false;
    }
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests;
