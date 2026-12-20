//! Build a finite forest of alternatives for the primary WebGPU pass.
//! The CPU cut is a complete cover. Its rootward closure is exactly the
//! set of ways a GPU can coarsen it without using any unpinned sibling.
use super::*;
use crate::cluster::NONE;
use std::mem::size_of;

#[cfg(feature = "geometry_feedback")]
mod feedback;
#[cfg(feature = "geometry_residency")]
mod residency;
#[cfg(feature = "geometry_traversal")]
mod traversal;

const MAX_NODES: usize = 8192;
const GROUP_SIZE: usize = 32;
const PAGE_MASK: u32 = (1 << 18) - 1;

/// Mirrored in web/gpu/geometry-jobs.wgsl. The transform is indexed in
/// the regular instance buffer, after any per-frame motion IDs are added.
#[repr(C)]
struct JobView {
    eye_focal: [f32; 4],
    // Input instance, object ID, mount generation, debug colors.
    meta: [u32; 4],
}

#[repr(C)]
struct JobNode {
    center_error: [f32; 4],
    // Negative threshold means this page is a terminal member of the
    // admitted cover. Its children are unavailable at this frame's budget.
    extent_threshold: [f32; 4],
    // Direct parent index (or NONE), view, logical (slot + page), depth.
    links: [u32; 4],
}

#[repr(C)]
struct Group {
    handle: u32,
    indices: u32,
    first: u32,
    count: u32,
}

const _: () = {
    assert!(size_of::<JobView>() == 32);
    assert!(size_of::<JobNode>() == 48);
    assert!(size_of::<Group>() == 16);
};

struct Link {
    logical: u32,
    instance: u32,
    ordinal: u32,
    parent: u32,
    child_triangles: u32,
}

#[derive(Default)]
pub(super) struct Plan {
    views: Vec<JobView>,
    nodes: Vec<JobNode>,
    groups: Vec<Group>,
    links: Vec<Link>,
    lookup: Vec<u32>,
    triangles: u32,
    #[cfg(feature = "geometry_residency")]
    resident: residency::Table,
    #[cfg(feature = "geometry_feedback")]
    feedback: feedback::Refinements,
    #[cfg(all(feature = "geometry_traversal", target_arch = "wasm32"))]
    traversal: traversal::Planner,
}

fn fits(instances: usize, pages: u32) -> bool {
    // At most one root per placement plus the complete budget for all
    // admitted intermediate and terminal pages, including shared copies.
    instances > 0 && instances.saturating_add(pages as usize) <= MAX_NODES
}

#[cfg(target_arch = "wasm32")]
pub(super) fn enabled(instances: usize, pages: u32) -> bool {
    use std::ptr::null;
    // SAFETY: An empty call is a capability query and reads no memory.
    fits(instances, pages) && unsafe { gpu::geometry_jobs(null(), 0, null(), 0, null(), 0, 0) != 0 }
}

impl Plan {
    fn build(
        &mut self,
        models: &BTreeMap<u32, Model>,
        work: &[Placement],
        draws: &[PageDraw],
        first_instance: u32,
        error_px: f32,
        debug: bool,
    ) -> bool {
        #[cfg(feature = "geometry_residency")]
        self.resident.invalidate();
        self.views.clear();
        self.nodes.clear();
        self.groups.clear();
        self.links.clear();
        self.triangles = 0;
        if draws.is_empty() || draws.len() > MAX_NODES || work.len() > MAX_NODES {
            return false;
        }
        for (i, t) in work.iter().enumerate() {
            self.views.push(JobView {
                eye_focal: t.eye.with(t.focal),
                meta: [
                    first_instance + i as u32,
                    t.object,
                    models[&t.slot].generation,
                    debug as u32,
                ],
            });
        }
        // The planner emits a contiguous run of terminal nodes per instance.
        // Ascend to the first previously visited ancestor, adding each unique
        // alternative once. Validate scratch hits against *both* placement
        // and logical page, so reused tables need no per-view clearing.
        for terminal in draws {
            let slot = terminal.logical >> 18;
            let model = &models[&slot];
            let catalog = &model.catalog.nodes;
            if self.lookup.len() < catalog.len() {
                self.lookup.resize(catalog.len(), NONE);
            }
            let mut page = terminal.logical & PAGE_MASK;
            let mut child: Option<(usize, u32)> = None;
            while page != NONE {
                let key = (slot << 18) | page;
                let scratch = &mut self.lookup[page as usize];
                let known = self
                    .links
                    .get(*scratch as usize)
                    .is_some_and(|link| link.instance == terminal.instance && link.logical == key);
                let node = catalog[page as usize];
                if !known {
                    if self.links.len() >= MAX_NODES {
                        return false;
                    }
                    *scratch = self.links.len() as u32;
                    self.links.push(Link {
                        logical: key,
                        instance: terminal.instance,
                        ordinal: *scratch,
                        parent: NONE,
                        child_triangles: 0,
                    });
                }
                let index = *scratch as usize;
                if let Some((child, triangles)) = child {
                    if known && self.links[index].child_triangles == 0 {
                        return false; // A terminal page must never overlap a descendant.
                    }
                    self.links[child].parent = *scratch;
                    self.links[index].child_triangles += triangles;
                } else if known {
                    return false;
                }
                if known {
                    break;
                }
                child = Some((index, node.triangles));
                page = node.parent;
            }
        }

        // Stable key order permits history lookup after a camera cut. Physical
        // buffer slots may change without changing this order.
        self.links.sort_unstable_by_key(|link| {
            (
                link.logical,
                work[link.instance as usize].object,
                link.instance,
            )
        });
        if self.lookup.len() < self.links.len() {
            self.lookup.resize(self.links.len(), NONE);
        }
        for (i, link) in self.links.iter().enumerate() {
            self.lookup[link.ordinal as usize] = i as u32;
        }
        for page in self.links.chunk_by(|a, b| a.logical == b.logical) {
            let logical = page[0].logical;
            let model = &models[&(logical >> 18)];
            let id = (logical & PAGE_MASK) as usize;
            let handle = model.handles[id];
            if handle == 0 {
                return false;
            }
            let n = model.catalog.nodes[id];
            for group in page.chunks(GROUP_SIZE) {
                self.groups.push(Group {
                    handle,
                    indices: n.triangles * 3,
                    first: self.nodes.len() as u32,
                    count: group.len() as u32,
                });
                for link in group {
                    let parent = if link.parent == NONE {
                        self.triangles = self.triangles.saturating_add(n.triangles);
                        NONE
                    } else {
                        self.lookup[link.parent as usize]
                    };
                    // A partially visible pair can be cheaper than its parent.
                    // Reserve only positive increases, just like Cut::update_bounded.
                    self.triangles = self
                        .triangles
                        .saturating_add(link.child_triangles.saturating_sub(n.triangles));
                    let threshold = if link.child_triangles == 0 {
                        -1.
                    } else {
                        error_px
                    };
                    self.nodes.push(JobNode {
                        center_error: n.center.with(n.error),
                        extent_threshold: n.extent.with(threshold),
                        links: [parent, link.instance, logical, n.depth],
                    });
                }
            }
        }
        true
    }

    #[cfg(target_arch = "wasm32")]
    fn stage(&self) -> u32 {
        // SAFETY: The host synchronously copies all three initialized repr(C)
        // arrays into its own GPU/CPU buffers before returning.
        unsafe {
            gpu::geometry_jobs(
                self.views.as_ptr().cast(),
                self.views.len(),
                self.nodes.as_ptr().cast(),
                self.nodes.len(),
                self.groups.as_ptr().cast(),
                self.groups.len(),
                self.triangles,
            )
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Cache {
    fn stage_jobs(&mut self, first: u32, labels: bool) -> bool {
        #[cfg(not(any(feature = "geometry_residency", feature = "geometry_feedback")))]
        let _ = labels;
        // A terminal feedback label is a per-frame request index. Never
        // reuse a table across that mutation, even at the same frontier.
        #[cfg(feature = "geometry_residency")]
        if !labels && self.reuse_jobs(first) {
            return true;
        }
        if !self.jobs.build(
            &self.models,
            &self.work,
            &self.draws,
            first,
            self.budget.error_px,
            self.debug_clusters,
        ) {
            return false;
        }
        #[cfg(feature = "geometry_feedback")]
        if labels {
            self.jobs.feedback.mark(
                &self.models,
                &self.todo,
                &mut self.jobs.nodes,
                self.budget.error_px,
            );
        }
        let accepted = self.jobs.stage();
        #[cfg(feature = "geometry_residency")]
        if accepted == 2 && !labels {
            self.jobs
                .resident
                .remember(&self.draws, self.total_evictions, self.budget.error_px);
        }
        accepted != 0
    }

    #[cfg(feature = "geometry_traversal")]
    pub(super) fn traverse(&mut self, list: &mut List, instances: &mut Vec<Instance>) -> bool {
        let mode = traversal::Planner::mode();
        if mode == 0 {
            return false;
        }
        let mut planner = std::mem::take(&mut self.jobs.traversal);
        let ready = planner.plan(self, mode);
        self.jobs.traversal = planner;
        if ready && self.stage_jobs(instances.len() as u32, false) {
            self.publish(list, instances);
            return true;
        }
        // No service occurred. Discard partial staging decisions and use
        // the ordinary planner, including the previous feedback preference.
        traversal::Planner::rejected();
        self.stats = Stats::default();
        self.todo.clear();
        self.wanted.clear();
        self.draws.clear();
        false
    }

    pub(super) fn indirect(&mut self, list: &mut List, instances: &mut Vec<Instance>) -> bool {
        #[cfg(feature = "geometry_feedback")]
        let feedback = !self.todo.is_empty() && feedback::Refinements::active();
        #[cfg(not(feature = "geometry_feedback"))]
        let feedback = false;
        if !self.stage_jobs(instances.len() as u32, feedback) {
            return false;
        }
        #[cfg(feature = "geometry_feedback")]
        if feedback && self.jobs.feedback.gather() {
            self.jobs
                .feedback
                .prioritize(&self.models, &mut self.todo, &mut self.stats);
        }
        self.publish(list, instances);
        true
    }
    fn publish(&mut self, list: &mut List, instances: &mut Vec<Instance>) {
        instances.extend(self.work.iter().map(|t| t.data));
        // Reserve one command marker per indirect call. They only occur in
        // the primary solid pass. No valid ordinary mesh has this handle.
        list.calls.resize(
            list.calls.len() + self.jobs.groups.len(),
            Draw {
                geometry: NONE,
                ..Draw::default()
            },
        );
        self.stats.drawn_triangles = self.jobs.triangles;
        self.stats.drawn_pages = self.draws.len() as u32;
        self.stats.draw_calls = self.jobs.groups.len() as u32;
        self.stats.worst_error_px = self.stats.worst_error_px.max(self.budget.error_px);
        list.triangles = list.triangles.saturating_add(self.stats.drawn_triangles);
        list.visible += self.stats.instances;
    }
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests;
