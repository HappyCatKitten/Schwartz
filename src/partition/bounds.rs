//! Bounds, shared mesh references and a compact binary spatial index.
use super::*;
use crate::{
    math::{Quat, ONE, V3, ZERO},
    scene::{kind, Actor},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MeshInfo {
    pub slot: u32,
    pub center: V3,
    pub half: V3,
    pub tag: u32,
}
impl MeshInfo {
    pub fn valid(self) -> bool {
        self.slot < 256
            && self.center.finite()
            && self.half.finite()
            && self.half.min_component() >= 0.
            && self.half.max_component() > 0.
            && self.center.abs().max_component() <= 100_000.
            && self.half.max_component() <= 100_000.
    }
    #[cfg(feature = "levels")]
    pub fn of(slot: u32, level: &crate::level::Level) -> Result<Self, String> {
        let mesh = level
            .meshes
            .get(slot as usize)
            .ok_or("Missing partition mesh in the base level")?;
        if mesh.verts.is_empty()
            || mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh.indices.iter().any(|&i| i as usize >= mesh.verts.len())
        {
            return Err("Invalid shared partition mesh".into());
        }
        let (center, half) = mesh.bounds();
        if mesh.verts.iter().any(|v| !v.p.finite()) {
            return Err("Nonfinite shared mesh position".into());
        }
        let result = Self {
            slot,
            center,
            half,
            tag: mesh_tag(mesh),
        };
        if !result.valid() {
            return Err("Invalid partition mesh bounds".into());
        }
        Ok(result)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub min: V3,
    pub max: V3,
}
impl Bounds {
    pub fn empty() -> Self {
        Self {
            min: ONE * f32::INFINITY,
            max: ONE * f32::NEG_INFINITY,
        }
    }
    pub fn of(data: &CellInfo) -> Self {
        Self {
            min: data.min,
            max: data.max,
        }
    }
    pub fn add(&mut self, other: Self) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }
    pub fn valid(self) -> bool {
        self.min.finite()
            && self.max.finite()
            && (self.max - self.min).min_component() >= 0.
            && self.min.abs().max(self.max.abs()).max_component() <= 2_000_000.
    }
    pub fn contains(self, b: Self) -> bool {
        // Sine and cosine need not give identical last bits across native
        // and Wasm targets. At a distant origin, rounding the translation
        // alone can move an otherwise identical bound by a whole float step.
        let extent = (b.max - b.min).max_component();
        let position = b.min.abs().max(b.max.abs()).max_component();
        let eps = 0.0001 + 0.000002 * extent + 2. * f32::EPSILON * position;
        (b.min - self.min).min_component() >= -eps && (self.max - b.max).min_component() >= -eps
    }
    pub fn actor(a: &Actor, meshes: &[MeshInfo]) -> Result<Self, String> {
        let (origin, half) = if a.kind >= kind::CUSTOM {
            let slot = a.kind - kind::CUSTOM;
            let index = meshes
                .binary_search_by_key(&slot, |m| m.slot)
                .map_err(|_| "Partition mesh slot is absent from the shared level manifest")?;
            (meshes[index].center, meshes[index].half)
        } else {
            // Most built-ins are centred unit primitives. Flora, rocks and
            // compound prefabs may grow above or below the actor pivot.
            let r = match a.kind {
                kind::BOX
                | kind::SPHERE
                | kind::CYLINDER
                | kind::CONE
                | kind::RING
                | kind::CHARGE
                | kind::BEAM => 0.5,
                // Include trim, end caps and the outermost scan vertices
                // even in headless builds that do not link the meshes.
                kind::CRATE
                | kind::PLATFORM
                | kind::BOULDER
                | kind::CLIFF
                | kind::SLAB
                | kind::GATE
                | kind::BARREL
                | kind::STAIR => 0.55,
                _ => 1.5,
            };
            (ZERO, ONE * r)
        };
        let q = Quat::euler(a.rot);
        let c = a.pos + q.rotate(origin * a.size);
        let h = half * a.size;
        let [x, y, z] = q.axes();
        let size = x.abs() * h.x + y.abs() * h.y + z.abs() * h.z;
        let result = Self {
            min: c - size,
            max: c + size,
        };
        if !result.valid() {
            return Err("Invalid transformed partition bounds".into());
        }
        Ok(result)
    }
    /// Horizontal projection lets a high flying camera see the streets below.
    pub fn distance2(self, p: V3) -> f32 {
        let dx = (self.min.x - p.x).max(p.x - self.max.x).max(0.);
        let dz = (self.min.z - p.z).max(p.z - self.max.z).max(0.);
        dx * dx + dz * dz
    }
}
enum Children {
    Branch(usize, usize),
    Leaf(usize, usize),
}
struct Node {
    bounds: Bounds,
    children: Children,
}
pub(super) struct Index {
    nodes: Vec<Node>,
    ids: Vec<u32>,
}
pub(super) trait Bounded {
    fn bounds(&self) -> Bounds;
}
impl Bounded for CellInfo {
    fn bounds(&self) -> Bounds {
        Bounds::of(self)
    }
}
impl Index {
    pub fn new(cells: &[impl Bounded]) -> Self {
        fn build(
            cells: &[impl Bounded],
            nodes: &mut Vec<Node>,
            ids: &mut [u32],
            base: usize,
        ) -> usize {
            let mut bounds = Bounds::empty();
            for &i in ids.iter() {
                bounds.add(cells[i as usize].bounds());
            }
            let children = if ids.len() <= 8 {
                Children::Leaf(base, base + ids.len())
            } else {
                let middle = ids.len() / 2;
                let extent = bounds.max - bounds.min;
                let key = |i: u32| {
                    let c = cells[i as usize].bounds();
                    if extent.x >= extent.z {
                        c.min.x + c.max.x
                    } else {
                        c.min.z + c.max.z
                    }
                };
                ids.select_nth_unstable_by(middle, |&a, &b| {
                    key(a).total_cmp(&key(b)).then(a.cmp(&b))
                });
                let (left, right) = ids.split_at_mut(middle);
                Children::Branch(
                    build(cells, nodes, left, base),
                    build(cells, nodes, right, base + middle),
                )
            };
            let index = nodes.len();
            nodes.push(Node { bounds, children });
            index
        }
        let mut ids = (0..cells.len() as u32).collect::<Vec<_>>();
        let mut nodes = Vec::new();
        build(cells, &mut nodes, &mut ids, 0);
        Self { nodes, ids }
    }
    pub fn visit(
        &self,
        cells: &[impl Bounded],
        eye: V3,
        radius: f32,
        mut on_hit: impl FnMut(u32, f32),
    ) {
        // Median splits, eight cells per leaf and MAX_CELLS bound this to 15 levels.
        let mut stack = [0usize; 32];
        stack[0] = self.nodes.len() - 1;
        let mut n = 1;
        let d2 = radius * radius;
        while n > 0 {
            n -= 1;
            let node = &self.nodes[stack[n]];
            if node.bounds.distance2(eye) > d2 {
                continue;
            }
            match node.children {
                Children::Branch(a, b) => {
                    stack[n] = a;
                    stack[n + 1] = b;
                    n += 2;
                }
                Children::Leaf(from, to) => {
                    for &id in &self.ids[from..to] {
                        let distance = cells[id as usize].bounds().distance2(eye);
                        if distance <= d2 {
                            on_hit(id, distance);
                        }
                    }
                }
            }
        }
    }
}
