use super::{Catalog, Node, ROOT};
use crate::math::{Frustum, V3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// All inputs are in the same space as the cluster coordinates.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub eye: V3,
    pub frustum: Option<&'a Frustum>,
    /// For a perspective view use 0.5 * height / tan(vertical_fov / 2).
    pub focal_px: f32,
    /// Split when the projected deviation exceeds this many pixels.
    pub threshold: f32,
    /// Desired visible triangle budget. An indivisible root can exceed it.
    pub triangles: u32,
    /// Working-set cap including ancestors and pending pages, at least one.
    pub pages: u32,
}
impl View<'_> {
    /// Convert a perspective camera's focal length to a conservative
    /// displacement scale for the entire viewport. Call once after setting
    /// focal_px in pixels. The radial estimate otherwise understates motion
    /// near a corner. Assumes square pixels and a centered pinhole camera.
    pub fn for_viewport(mut self, width: u32, height: u32) -> Self {
        let f = f64::from(self.focal_px);
        let x = f64::from(width) * 0.5;
        let y = f64::from(height) * 0.5;
        // The largest image slope per radian is f / cos^2(theta).
        // Normalized directions differ by at most displacement / distance.
        self.focal_px = if f.is_finite() && f > 0. && width > 0 && height > 0 {
            super::bounded::up(f + (x * x + y * y) / f)
        } else {
            // Invalid optics should request detail, never a coarse root.
            self.threshold = 0.;
            1.
        };
        self
    }
}

impl Default for View<'_> {
    fn default() -> Self {
        Self {
            eye: V3::default(),
            frustum: None,
            focal_px: 720.,
            threshold: 1.5,
            triangles: 100_000,
            pages: 256,
        }
    }
}

#[derive(Clone, Copy)]
struct Work {
    id: u32,
    score: f32,
    ready: bool,
}
impl Ord for Work {
    fn cmp(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| other.id.cmp(&self.id))
    }
}
impl PartialOrd for Work {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Work {}

/// One complete nonoverlapping front of the hierarchy and its paging decisions.
/// Reuse between frames for hysteresis and allocation-free steady state.
#[derive(Default)]
pub struct Cut {
    /// Ready pages to submit. A missing root is the only residency condition
    /// that can make a visible mesh disappear.
    pub draw: Vec<u32>,
    /// Outstanding ranges, prioritized by projected error.
    pub requests: Vec<u32>,
    /// Resident pages to pin (including fallback parents and one-sided loads).
    pub keep: Vec<u32>,
    pub triangles: u32,
    pub tested: u32,
    pub culled: u32,
    pub fallbacks: u32,
    pub limited: u32,
    pub max_error_px: f32,
    /// Unpacked GPU data for all visible ancestors and pending pages.
    pub working_bytes: u64,
    queue: BinaryHeap<Work>,
    last_split: Vec<u32>,
    frame: u32,
}
impl Cut {
    pub fn update(&mut self, catalog: &Catalog, view: View<'_>, resident: impl FnMut(u32) -> bool) {
        self.update_filtered(catalog, view, resident, |_| false);
    }

    /// The optional filter must return true only when the entire subtree box
    /// is hidden. It runs after the frustum test, independent of residency.
    pub fn update_filtered(
        &mut self,
        catalog: &Catalog,
        view: View<'_>,
        resident: impl FnMut(u32) -> bool,
        hidden: impl FnMut(u32) -> bool,
    ) {
        self.update_bounded(catalog, view, resident, hidden, u64::MAX);
    }

    /// As in [Self::update_filtered], with an additional GPU memory limit.
    /// The indivisible visible root always fits. Every subsequent split
    /// reserves all visible children, including pending loads, before use.
    pub fn update_bounded(
        &mut self,
        catalog: &Catalog,
        view: View<'_>,
        mut resident: impl FnMut(u32) -> bool,
        mut hidden: impl FnMut(u32) -> bool,
        bytes: u64,
    ) {
        self.draw.clear();
        self.working_bytes = 0;
        self.requests.clear();
        self.keep.clear();
        self.queue.clear();
        self.triangles = 0;
        self.tested = 0;
        self.culled = 0;
        self.fallbacks = 0;
        self.limited = 0;
        self.max_error_px = 0.;
        let nodes = &catalog.nodes;
        if self.last_split.len() != nodes.len() || self.frame >= u32::MAX - 1 {
            self.last_split.clear();
            self.last_split.resize(nodes.len(), 0);
            self.frame = 0;
        }
        self.frame += 1;
        if nodes.is_empty() || !self.visible(ROOT, &nodes[0], view, &mut hidden) {
            return;
        }
        self.working_bytes = nodes[0].gpu_bytes();
        if !resident(ROOT) {
            self.requests.push(ROOT);
            return;
        }
        self.keep.push(ROOT);
        self.consider(ROOT, &nodes[0], view, true);
        // Decide an ideal cover independently of which asynchronous reads
        // happened to finish this frame. Only the frontier below a ready
        // ancestor actually requests pages and takes ownership of them.
        let mut planned_pages = 1usize;
        let mut planned_bytes = self.working_bytes;
        let mut reserved = nodes[0].triangles;
        while let Some(Work {
            id,
            ready: parent_ready,
            ..
        }) = self.queue.pop()
        {
            let node = &nodes[id as usize];
            let mut active = [0; 2];
            let mut count = 0;
            let mut new_triangles = 0;
            let mut new_bytes = 0;
            for child in node.children {
                let info = &nodes[child as usize];
                if self.visible(child, info, view, &mut hidden) {
                    active[count] = child;
                    count += 1;
                    new_triangles += info.triangles;
                    new_bytes += info.gpu_bytes();
                }
            }
            // Reserve every sibling before issuing any I/O. One slot short
            // of a complete split must never turn into permanent cache churn.
            // Plan for any mixture of coarse parents and completed splits,
            // even if an off-screen child makes a split cheaper.
            let combined = reserved + new_triangles.saturating_sub(node.triangles);
            if planned_pages + count > view.pages.max(1) as usize
                || combined > view.triangles.max(reserved)
                || new_bytes > bytes.saturating_sub(planned_bytes)
            {
                self.limited += 1;
                if parent_ready {
                    self.emit(id, node, view);
                }
                continue;
            }
            planned_pages += count;
            planned_bytes += new_bytes;
            reserved = combined;
            let mut ready = parent_ready;
            if parent_ready {
                self.working_bytes += new_bytes;
                for &child in &active[..count] {
                    if resident(child) {
                        self.keep.push(child);
                    } else {
                        self.requests.push(child);
                        ready = false;
                    }
                }
                if !ready {
                    self.fallbacks += 1;
                    self.emit(id, node, view);
                }
            }
            self.last_split[id as usize] = self.frame;
            for &child in &active[..count] {
                self.consider(child, &nodes[child as usize], view, ready);
            }
        }
    }

    fn emit(&mut self, id: u32, node: &Node, view: View<'_>) {
        self.draw.push(id);
        self.triangles += node.triangles;
        self.max_error_px = self
            .max_error_px
            .max(node.projected_error(view.eye, view.focal_px));
    }

    fn visible(
        &mut self,
        id: u32,
        node: &Node,
        view: View<'_>,
        hidden: &mut impl FnMut(u32) -> bool,
    ) -> bool {
        self.tested += 1;
        let visible = view
            .frustum
            .is_none_or(|f| f.box_visible(node.center, node.extent))
            && !hidden(id);
        self.culled += u32::from(!visible);
        visible
    }

    fn consider(&mut self, id: u32, node: &Node, view: View<'_>, ready: bool) {
        let was_split = self.frame > 1 && self.last_split[id as usize] == self.frame - 1;
        // A 15% band around the stopping criterion resists camera jitter.
        // Favoring the previous cut also stabilizes a nearly full budget.
        let score =
            node.projected_error(view.eye, view.focal_px) * if was_split { 1. / 0.85 } else { 1. };
        if !node.is_leaf() && (score > view.threshold || view.threshold <= 0.) {
            self.queue.push(Work { id, score, ready });
        } else if ready {
            self.emit(id, node, view);
        }
    }
}
