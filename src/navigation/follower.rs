use super::{distance, Graph, NodeId, Search};
use crate::math::{v, V3};

/// Progress along a route. Waiting resumes when a graph edit opens a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Waiting,
    Moving,
    Arrived,
}

/// A reusable route cursor for one character. Share one search workspace
/// across sequential updates. Edits are checked before spending any distance.
pub struct Follower {
    anchor: NodeId,
    goal: NodeId,
    position: V3,
    revision: Option<u64>,
    path: Vec<NodeId>,
    next: usize,
    segment: Option<Segment>,
}

struct Segment {
    end: NodeId,
    length: f64,
    offset: f64,
}

impl Follower {
    /// Use the same graph for all subsequent calls. Blocked starts and goals
    /// are valid. The follower waits until the application opens a route.
    pub fn new(graph: &Graph, start: NodeId, goal: NodeId) -> Option<Self> {
        graph.position(goal)?;
        Some(Self {
            anchor: start,
            goal,
            position: graph.position(start)?,
            revision: None,
            path: Vec::new(),
            next: 1,
            segment: None,
        })
    }

    pub fn set_goal(&mut self, graph: &Graph, goal: NodeId) -> bool {
        if graph.position(goal).is_none() {
            return false;
        }
        if self.goal != goal {
            self.goal = goal;
            self.revision = None;
        }
        true
    }

    pub fn anchor(&self) -> NodeId {
        self.anchor
    }

    pub fn goal(&self) -> NodeId {
        self.goal
    }

    pub fn position(&self) -> V3 {
        self.position
    }

    /// The remaining destinations, excluding the last reached waypoint.
    /// A retreat to the anchor may precede the first destination.
    pub fn remaining(&self) -> &[NodeId] {
        self.path.get(self.next..).unwrap_or_default()
    }

    /// Spend a distance in world units. Edge cost selects the route while
    /// geometric length determines movement. Zero triggers a replan only.
    /// A changed first hop makes the agent retrace the travelled part of the
    /// old segment before taking its new path. This avoids jumping corners.
    pub fn advance(&mut self, graph: &Graph, search: &mut Search, metres: f32) -> Status {
        if self.revision != Some(graph.revision()) {
            self.revision = Some(graph.revision());
            search.find(graph, self.anchor, self.goal, &mut self.path);
            self.next = 1;
        }
        let mut left = if metres.is_finite() {
            f64::from(metres.max(0.))
        } else {
            0.
        };
        loop {
            let from = self.anchor;
            let Some(a) = graph.position(from) else {
                return Status::Waiting;
            };
            let next = self.path.get(self.next).copied();
            if self.segment.is_none() {
                let Some(end) = next else {
                    return if from == self.goal {
                        Status::Arrived
                    } else {
                        Status::Waiting
                    };
                };
                let Some(b) = graph.position(end) else {
                    return Status::Waiting;
                };
                self.segment = Some(Segment {
                    end,
                    length: distance(a, b),
                    offset: 0.,
                });
            }
            let segment = self.segment.as_mut().unwrap();
            let Some(b) = graph.position(segment.end) else {
                return Status::Waiting;
            };
            let forward = next == Some(segment.end);
            let needed = if forward {
                segment.length - segment.offset
            } else {
                segment.offset
            };
            if left < needed {
                segment.offset += if forward { left } else { -left };
                let t = segment.offset / segment.length;
                // Keep sub-unit progress even on long segments or large maps.
                let blend = |x: f32, y: f32| (f64::from(x) * (1. - t) + f64::from(y) * t) as f32;
                self.position = v(blend(a.x, b.x), blend(a.y, b.y), blend(a.z, b.z));
                return Status::Moving;
            }
            left -= needed;
            if forward {
                self.position = b;
                self.anchor = segment.end;
                self.next += 1;
            } else {
                self.position = a;
            }
            self.segment = None;
        }
    }
}
