//! Optional directed waypoint navigation. Keep an immutable graph across
//! agents, one reusable search workspace per concurrent query, and assign
//! temporary access rules with `Search::find_with`.
//!
//! The A* heuristic scales straight-line distance by the cheapest cost per
//! metre seen on any edge. Shortcuts and fast links remain admissible.
//! Closures never invalidate node or link IDs.

use crate::math::V3;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

mod avoidance;
mod follower;
#[cfg(target_arch = "wasm32")]
mod wasm;
pub use avoidance::Obstacle;
pub use follower::{Follower, Status};

pub type NodeId = u32;
pub type LinkId = u32;
const NONE: u32 = u32::MAX;

struct Node {
    pos: V3,
    head: LinkId,
    blocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub from: NodeId,
    pub to: NodeId,
    pub cost: f32,
    pub blocked: bool,
    next: LinkId,
}

/// A forward-star adjacency list. IDs are local to a graph. All link
/// costs must be finite and positive. Coordinates may include elevation.
pub struct Graph {
    nodes: Vec<Node>,
    links: Vec<Link>,
    min_cost: f64,
    revision: u64,
}

fn distance(a: V3, b: V3) -> f64 {
    let d = |a: f32, b: f32| f64::from(a) - f64::from(b);
    (d(a.x, b.x).powi(2) + d(a.y, b.y).powi(2) + d(a.z, b.z).powi(2)).sqrt()
}

impl Default for Graph {
    fn default() -> Self {
        Self::new()
    }
}

impl Graph {
    pub fn new() -> Self {
        Self::with_capacity(0, 0)
    }
    pub fn with_capacity(nodes: usize, links: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(nodes),
            links: Vec::with_capacity(links),
            min_cost: f64::INFINITY,
            revision: 0,
        }
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn link_count(&self) -> usize {
        self.links.len()
    }
    /// Changes after additions, closures, reopenings or cost changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn add_node(&mut self, pos: V3) -> Option<NodeId> {
        if !pos.finite() || self.nodes.len() >= NONE as usize {
            return None;
        }
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            pos,
            head: NONE,
            blocked: false,
        });
        self.touch();
        Some(id)
    }
    pub fn position(&self, id: NodeId) -> Option<V3> {
        self.nodes.get(id as usize).map(|p| p.pos)
    }
    pub fn link(&self, id: LinkId) -> Option<&Link> {
        self.links.get(id as usize)
    }
    pub fn is_open(&self, node: NodeId) -> bool {
        self.nodes.get(node as usize).is_some_and(|p| !p.blocked)
    }
    fn account(&mut self, from: NodeId, to: NodeId, cost: f32) {
        let span = distance(self.nodes[from as usize].pos, self.nodes[to as usize].pos);
        if span > 0. {
            self.min_cost = self.min_cost.min(f64::from(cost) / span);
        }
    }
    pub fn connect(&mut self, from: NodeId, to: NodeId, cost: f32) -> Option<LinkId> {
        if from == to || self.links.len() >= NONE as usize || !cost.is_finite() || cost <= 0. {
            return None;
        }
        let next = self.nodes.get(from as usize)?.head;
        self.nodes.get(to as usize)?;
        let id = self.links.len() as u32;
        self.links.push(Link {
            from,
            to,
            cost,
            blocked: false,
            next,
        });
        self.nodes[from as usize].head = id;
        self.account(from, to, cost);
        self.touch();
        Some(id)
    }

    /// All authored links, including temporarily blocked ones.
    pub fn outgoing(&self, from: NodeId) -> impl Iterator<Item = (LinkId, &Link)> {
        let mut next = self.nodes.get(from as usize).map_or(NONE, |n| n.head);
        std::iter::from_fn(move || {
            let id = next;
            let edge = self.link(id)?;
            next = edge.next;
            Some((id, edge))
        })
    }

    /// Snap to the closest unblocked waypoint within `radius`.
    pub fn nearest(&self, point: V3, radius: f32) -> Option<NodeId> {
        if !point.finite() || radius.is_nan() || radius < 0. {
            return None;
        }
        let mut result = None;
        let mut best = f64::from(radius);
        for (i, p) in self.nodes.iter().enumerate() {
            if p.blocked {
                continue;
            }
            let d = distance(p.pos, point);
            if d < best || (d == best && result.is_none()) {
                result = Some(i as u32);
                best = d;
            }
        }
        result
    }

    pub fn set_blocked(&mut self, id: LinkId, blocked: bool) -> bool {
        let Some(link) = self.links.get_mut(id as usize) else {
            return false;
        };
        if link.blocked != blocked {
            link.blocked = blocked;
            self.touch();
        }
        true
    }
    pub fn set_node_blocked(&mut self, id: NodeId, blocked: bool) -> bool {
        let Some(node) = self.nodes.get_mut(id as usize) else {
            return false;
        };
        if node.blocked != blocked {
            node.blocked = blocked;
            self.touch();
        }
        true
    }
    pub fn set_cost(&mut self, id: LinkId, cost: f32) -> bool {
        if !cost.is_finite() || cost <= 0. {
            return false;
        }
        let Some(link) = self.links.get_mut(id as usize) else {
            return false;
        };
        if link.cost != cost {
            link.cost = cost;
            let (a, b) = (link.from, link.to);
            // Keeping an older lower bound after a cost increase can only
            // expand extra nodes. A decrease must lower it immediately.
            self.account(a, b, cost);
            self.touch();
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Candidate {
    id: NodeId,
    cost: f64,
    estimate: f64,
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap pops the largest key. Prefer deeper routes on ties.
        other
            .estimate
            .total_cmp(&self.estimate)
            .then_with(|| self.cost.total_cmp(&other.cost))
            .then_with(|| other.id.cmp(&self.id))
    }
}
#[derive(Default, Clone, Copy)]
struct Visit {
    stamp: u32,
    previous: NodeId,
    cost: f64,
}

#[derive(Default)]
pub struct Search {
    visits: Vec<Visit>,
    open: BinaryHeap<Candidate>,
    stamp: u32,
    expanded: usize,
}
impl Search {
    pub fn new() -> Self {
        Self::default()
    }
    /// Number of valid heap removals on the most recent query.
    pub fn expanded(&self) -> usize {
        self.expanded
    }

    /// Returns total cost and writes the inclusive start-to-goal path.
    /// On invalid or unreachable endpoints the output is always empty.
    pub fn find(
        &mut self,
        graph: &Graph,
        start: NodeId,
        goal: NodeId,
        path: &mut Vec<NodeId>,
    ) -> Option<f64> {
        self.find_with(graph, start, goal, path, |_, _| Some(0.))
    }

    /// Apply a per-agent cost on top of each open edge. Return `None`
    /// to exclude a link for this query. Nonfinite or negative penalties
    /// are treated as closed. Keep costs fixed for the duration of a query.
    pub fn find_with(
        &mut self,
        graph: &Graph,
        start: NodeId,
        goal: NodeId,
        path: &mut Vec<NodeId>,
        mut penalty: impl FnMut(LinkId, &Link) -> Option<f32>,
    ) -> Option<f64> {
        path.clear();
        self.open.clear();
        self.expanded = 0;
        if !graph.is_open(start) || !graph.is_open(goal) {
            return None;
        }
        if self.visits.len() < graph.nodes.len() {
            self.visits.resize(graph.nodes.len(), Visit::default());
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.visits.fill(Visit::default());
            self.stamp = 1;
        }
        let stamp = self.stamp;
        let end = graph.nodes[goal as usize].pos;
        let factor = if graph.min_cost.is_finite() {
            graph.min_cost
        } else {
            0.
        };
        self.visits[start as usize] = Visit {
            stamp,
            previous: NONE,
            cost: 0.,
        };
        self.open.push(Candidate {
            id: start,
            cost: 0.,
            estimate: 0.,
        });
        while let Some(Candidate { id, cost, .. }) = self.open.pop() {
            if self.visits[id as usize].cost != cost {
                continue;
            }
            self.expanded += 1;
            if id == goal {
                let mut at = goal;
                while at != NONE {
                    path.push(at);
                    at = self.visits[at as usize].previous;
                }
                path.reverse();
                return Some(cost);
            }
            for (edge_id, edge) in graph.outgoing(id) {
                let to = &graph.nodes[edge.to as usize];
                if edge.blocked || to.blocked {
                    continue;
                }
                let Some(extra) = penalty(edge_id, edge) else {
                    continue;
                };
                if !extra.is_finite() || extra < 0. {
                    continue;
                }
                let next = cost + f64::from(edge.cost) + f64::from(extra);
                let visit = &mut self.visits[edge.to as usize];
                if visit.stamp == stamp && visit.cost <= next {
                    continue;
                }
                *visit = Visit {
                    stamp,
                    previous: id,
                    cost: next,
                };
                self.open.push(Candidate {
                    id: edge.to,
                    cost: next,
                    estimate: next + factor * distance(to.pos, end),
                });
            }
        }
        None
    }
}
#[cfg(test)]
mod tests;
