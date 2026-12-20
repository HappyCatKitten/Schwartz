//! Top-down spatial partition, bottom-up replacement. Original vertex IDs
//! survive every simplification step. Siblings can unlock their common seam
//! when merged, while the parent still holds its own exterior untouched.
use super::{
    bounded, codec, simplify, Error, Mesh, Node, MAX_DEPTH, MAX_FILE_BYTES, MAX_NODES,
    MAX_PAGE_TRIANGLES, MAX_TRIANGLES, NONE, ROOT,
};
use crate::math::{ONE, V3};
use std::collections::HashMap;

/// Requested detail per leaf and budget for each internal page.
#[derive(Clone, Copy, Debug)]
pub struct BuildOptions {
    /// 32 to 4,096 triangles, or up to 65,536 with [build_graph_with_proxy].
    /// Internal pages may exceed this to preserve seams.
    pub leaf_triangles: u32,
    /// Weld vertices whose full position, normal, UV, tint and style match.
    pub weld: bool,
}
impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            leaf_triangles: 768,
            weld: true,
        }
    }
}

/// Optional import transform for triplanar shading. Equal positions with the
/// same tint and style join even across source UV or hard-normal seams.
/// This deliberately drops UV coordinates and computes smooth area-weighted
/// normals once on the full mesh. Skip it on textured or hard-edged models.
pub fn triplanar(mesh: &Mesh) -> Result<Mesh, Error> {
    if !mesh.indices.len().is_multiple_of(3)
        || mesh.indices.is_empty()
        || mesh.indices.len() / 3 > MAX_TRIANGLES
        || mesh.verts.len() > MAX_TRIANGLES * 3
    {
        return Err(Error("invalid triangle count"));
    }
    let mut result = Mesh::empty(mesh.verts.len(), mesh.indices.len());
    let mut unique = HashMap::with_capacity(mesh.verts.len());
    let mut remap = Vec::with_capacity(mesh.verts.len());
    for x in &mesh.verts {
        if !codec::valid(x) {
            return Err(Error("nonfinite or out-of-range vertex attribute"));
        }
        let key = [x.p.x, x.p.y, x.p.z, x.tint.x, x.tint.y, x.tint.z, x.style].map(|w| {
            if w == 0. {
                0
            } else {
                w.to_bits()
            }
        });
        let id = *unique.entry(key).or_insert_with(|| {
            let id = result.verts.len() as u32;
            result.verts.push(crate::mesh::Vertex { uv: [0.; 2], ..*x });
            id
        });
        remap.push(id);
    }
    for &index in &mesh.indices {
        result.indices.push(
            *remap
                .get(index as usize)
                .ok_or(Error("invalid vertex index"))?,
        );
    }
    result.normals();
    for x in &mut result.verts {
        if x.n.len2() < 0.5 {
            x.n = crate::math::Y;
        }
    }
    Ok(result)
}

pub fn build(mesh: &Mesh) -> Result<Vec<u8>, Error> {
    build_with(mesh, BuildOptions::default())
}

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub corners: [u32; 3],
    pub centroid: V3,
    pub ordinal: u32,
}
/// A face retains its initial orientation through every ancestor. The
/// legacy cook leaves the optional lineage empty.
#[derive(Default)]
struct Patch {
    triangles: Vec<[u32; 3]>,
    original: Vec<bounded::Lineage>,
}

#[derive(Clone, Copy)]
enum Mode {
    Spatial,
    Graph,
    Bounded,
}

struct Builder<'a> {
    bounded: bool,
    compact_pages: bool,
    mesh: &'a Mesh,
    grid: Option<super::compact::Grid>,
    graph: Option<super::graph::Graph>,
    leaf_limit: usize,
    nodes: Vec<Node>,
    pages: Vec<Vec<u8>>,
    payload_bytes: usize,
    // Source vertex -> page-local ID, recycled for the next page.
    remap: Vec<u32>,
}
pub fn build_with(mesh: &Mesh, opts: BuildOptions) -> Result<Vec<u8>, Error> {
    make(mesh, opts, false, Mode::Spatial, None)
}

/// Pack position offsets on a globally aligned grid and normals in 22-bit
/// octahedral form. Full-precision UV coordinates, tint and style survive.
/// For assets with extremely thin features, fall back to [build_with] if
/// the lattice fails the triangle orientation check.
pub fn build_compact(mesh: &Mesh, opts: BuildOptions) -> Result<Vec<u8>, Error> {
    make(mesh, opts, true, Mode::Spatial, None)
}

/// Split a weighted face graph and contract internal chart edges in
/// matched pairs. Leaves keep all vertex attributes at source precision.
pub fn build_graph(mesh: &Mesh, opts: BuildOptions) -> Result<Vec<u8>, Error> {
    make(mesh, opts, false, Mode::Graph, None)
}

/// The graph cooker with the aligned position and normal codec used by
/// [build_compact]. Connectivity is established before quantization.
pub fn build_graph_compact(mesh: &Mesh, opts: BuildOptions) -> Result<Vec<u8>, Error> {
    make(mesh, opts, true, Mode::Graph, None)
}

/// Conservative graph cook for rigid geometry. Preserve straight material
/// boundaries, test every triangle against its initial orientation and bound
/// displacement of complete fans. If compact is enabled only safe interior
/// coordinates on internal pages may move. Leaves stay lossless.
///
/// Use [super::View::for_viewport] for a perspective-space budget.
pub fn build_graph_bounded(
    mesh: &Mesh,
    opts: BuildOptions,
    compact: bool,
) -> Result<Vec<u8>, Error> {
    make(mesh, opts, compact, Mode::Bounded, None)
}

/// Use a separately authored whole-object fallback when dense UV islands
/// prevent a useful coarse page. The caller must supply a compatible mesh
/// in the same model space and an estimated surface error in those units.
/// Only the root uses this mesh. It never shares a cut with any descendant.
/// The finer pages keep the ordinary graph boundary and chart guarantees.
pub fn build_graph_with_proxy(
    mesh: &Mesh,
    opts: BuildOptions,
    proxy: &Mesh,
    error: f32,
) -> Result<Vec<u8>, Error> {
    validate(proxy, MAX_PAGE_TRIANGLES)?;
    if !(0.0..=1.0e9).contains(&error) || mesh.indices.len() / 3 <= opts.leaf_triangles as usize {
        return Err(Error(
            "expected a finite proxy error and at least two detail pages",
        ));
    }
    make(mesh, opts, false, Mode::Graph, Some((proxy, error)))
}

fn validate(mesh: &Mesh, maximum: usize) -> Result<(), Error> {
    if mesh.indices.is_empty()
        || !mesh.indices.len().is_multiple_of(3)
        || mesh.indices.len() / 3 > maximum
        || mesh.verts.len() > maximum * 3
        || mesh.indices.iter().any(|&i| i as usize >= mesh.verts.len())
    {
        return Err(Error("invalid triangle count or vertex index"));
    }
    if mesh.verts.iter().any(|x| !codec::valid(x)) {
        return Err(Error("nonfinite or out-of-range vertex attribute"));
    }
    Ok(())
}

/// Explicit import cleanup for static meshes with zero-area faces.
/// Keeps original vertices, attributes, winding and the order of retained
/// triangles. Reject malformed or entirely collapsed input without edits.
/// No area threshold is applied to small triangles. The bounded builder
/// can still reject a surviving face whose normal is unstable in f32.
pub fn remove_collapsed_faces(mesh: &mut Mesh) -> Result<usize, Error> {
    validate(mesh, MAX_TRIANGLES)?;
    let mut kept = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| mesh.verts[i as usize].p);
        if !bounded::collapsed(a, b, c) {
            kept.extend_from_slice(tri);
        }
    }
    if kept.is_empty() {
        return Err(Error("mesh has no nondegenerate faces"));
    }
    let removed = (mesh.indices.len() - kept.len()) / 3;
    if removed > 0 {
        mesh.indices = kept;
    }
    Ok(removed)
}

fn make(
    mesh: &Mesh,
    opts: BuildOptions,
    compact: bool,
    mode: Mode,
    proxy: Option<(&Mesh, f32)>,
) -> Result<Vec<u8>, Error> {
    if proxy.is_none() && !(32..=4096).contains(&opts.leaf_triangles) {
        return Err(Error("leaf_triangles must be between 32 and 4096"));
    }
    if !(32..=MAX_PAGE_TRIANGLES).contains(&(opts.leaf_triangles as usize)) {
        return Err(Error("leaf_triangles outside the supported page size"));
    }
    validate(mesh, MAX_TRIANGLES)?;
    let count = mesh.indices.len() / 3;
    let limit = opts.leaf_triangles as usize;
    if count.div_ceil(limit).next_power_of_two() * 2 - 1 > MAX_NODES {
        return Err(Error("too many clusters, increase leaf_triangles"));
    }
    let mut remap = (0..mesh.verts.len() as u32).collect::<Vec<_>>();
    if opts.weld {
        // IDs are assigned in index order. Iteration order of the hash map
        // does not influence page layout or topology.
        let mut unique = HashMap::with_capacity(mesh.verts.len());
        for (i, x) in mesh.verts.iter().enumerate() {
            let key = codec::components(x);
            remap[i] = *unique.entry(key).or_insert(i as u32);
        }
    }
    let original = mesh;
    let snapped;
    let bounded = matches!(mode, Mode::Bounded);
    let (mesh, grid) = if compact && !bounded {
        let (quantized, grid) = super::compact::Grid::snap(mesh)?;
        snapped = quantized;
        (&snapped, Some(grid))
    } else {
        (mesh, None)
    };
    let mut faces = Vec::with_capacity(count);
    for (i, face) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let ids = face.map(|id| remap[id as usize]);
        let [a, b, c] = ids.map(|j| mesh.verts[j as usize].p);
        faces.push(Face {
            corners: ids,
            centroid: (a + b + c) * (1. / 3.),
            ordinal: i as u32,
        });
    }
    remap.fill(NONE);
    let graph = (!matches!(mode, Mode::Spatial))
        .then(|| super::graph::Graph::new(original, &faces, opts.weld));
    let mut state = Builder {
        bounded,
        compact_pages: bounded && compact,
        mesh,
        grid,
        graph,
        leaf_limit: limit,
        nodes: vec![],
        pages: vec![],
        remap,
        payload_bytes: 0,
    };
    state.reserve(NONE, 0);
    state.visit(ROOT, &mut faces, proxy)?;
    codec::finish(state.nodes, state.pages)
}

pub(super) fn split_axis(faces: &[Face]) -> usize {
    let mut lo = ONE * f32::INFINITY;
    let mut hi = -lo;
    for f in faces.iter() {
        lo = lo.min(f.centroid);
        hi = hi.max(f.centroid);
    }
    let span = hi - lo;
    if span.x >= span.y && span.x >= span.z {
        0
    } else if span.y >= span.z {
        1
    } else {
        2
    }
}

fn split(faces: &mut [Face]) -> (&mut [Face], &mut [Face]) {
    let axis = split_axis(faces);
    let middle = faces.len() / 2;
    faces.select_nth_unstable_by(middle, |a, b| {
        a.centroid.array()[axis]
            .total_cmp(&b.centroid.array()[axis])
            .then_with(|| a.ordinal.cmp(&b.ordinal))
    });
    faces.split_at_mut(middle)
}

impl Builder<'_> {
    fn reserve(&mut self, parent: u32, depth: u32) -> u32 {
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            center: V3::default(),
            extent: V3::default(),
            radius: 0.,
            error: 0.,
            children: [NONE; 2],
            parent,
            depth,
            triangles: 0,
            vertices: 0,
            source_triangles: 0,
            offset: 0,
            length: 0,
            checksum: 0,
        });
        self.pages.push(Vec::new());
        id
    }

    fn visit(
        &mut self,
        id: u32,
        faces: &mut [Face],
        proxy: Option<(&Mesh, f32)>,
    ) -> Result<Patch, Error> {
        let mut node = self.nodes[id as usize];
        if node.depth > MAX_DEPTH || self.nodes.len() > MAX_NODES {
            return Err(Error("SCMESH hierarchy limit exceeded"));
        }
        node.source_triangles = faces.len() as u32;
        let mut lo = ONE * f32::INFINITY;
        let mut hi = -lo;
        let Patch {
            triangles,
            mut original,
        } = if faces.len() <= self.leaf_limit {
            let triangles = faces.iter().map(|f| f.corners).collect::<Vec<_>>();
            let mut original = Vec::new();
            if self.bounded {
                original.reserve(triangles.len());
                for &face in &triangles {
                    let [a, b, c] = face.map(|id| self.mesh.verts[id as usize].p);
                    original.push(bounded::Lineage {
                        normal: simplify::normal(a, b, c)
                            .ok_or(Error("bounded cook requires nondegenerate faces"))?,
                        error: 0.,
                    });
                }
            }
            Patch {
                triangles,
                original,
            }
        } else {
            let (left, right) = if let Some(graph) = &mut self.graph {
                graph.split(faces, self.leaf_limit)
            } else {
                split(faces)
            };
            node.children = [
                self.reserve(id, node.depth + 1),
                self.reserve(id, node.depth + 1),
            ];
            let mut list = self.visit(node.children[0], left, None)?;
            let other = self.visit(node.children[1], right, None)?;
            list.triangles.extend(other.triangles);
            list.original.extend(other.original);
            for child in node.children {
                let c = self.nodes[child as usize];
                lo = lo.min(c.center - c.extent);
                hi = hi.max(c.center + c.extent);
                node.error = node.error.max(c.error);
            }
            list
        };
        if let Some((proxy, error)) = proxy {
            if proxy.indices.len() / 3 > triangles.len() {
                return Err(Error("fallback is heavier than its replacement"));
            }
            let mut root = Mesh {
                verts: proxy.verts.clone(),
                indices: proxy.indices.clone(),
            };
            compact(&mut root);
            node.error = node.error.max(error);
            for v in &root.verts {
                lo = lo.min(v.p);
                hi = hi.max(v.p);
            }
            bounds(&mut node, lo, hi);
            self.store(id, node, &mut root, self.grid)?;
            return Ok(Patch::default());
        }
        let mut local = Mesh::empty(triangles.len(), triangles.len() * 3);
        let mut source = Vec::with_capacity(triangles.len());
        for tri in &triangles {
            for &i in tri {
                let entry = &mut self.remap[i as usize];
                if *entry == NONE {
                    let vertex = self.mesh.verts[i as usize];
                    *entry = source.len() as u32;
                    source.push(i);
                    local.verts.push(vertex);
                    lo = lo.min(vertex.p);
                    hi = hi.max(vertex.p);
                }
                local.indices.push(*entry);
            }
        }
        for &global in &source {
            self.remap[global as usize] = NONE;
        }
        bounds(&mut node, lo, hi);
        let triangles = if node.is_leaf() {
            triangles
        } else {
            let target = self.leaf_limit.min(4096).min(triangles.len().div_ceil(2));
            node.error = if let Some(graph) = &mut self.graph {
                node.error
                    .max(graph.reduce(&mut local, &source, target, &mut original))
            } else {
                node.error.hypot(simplify::reduce(&mut local, target))
            };
            let global = local
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| source[i as usize]))
                .collect();
            compact(&mut local);
            global
        };
        let mut grid = self.grid;
        if self.compact_pages && !node.is_leaf() {
            if let Some((snapped, lattice, error)) = bounded::compact_page(&local, &original) {
                for v in &snapped.verts {
                    lo = lo.min(v.p);
                    hi = hi.max(v.p);
                }
                bounds(&mut node, lo, hi);
                node.error = bounded::up(f64::from(node.error) + f64::from(error));
                local = snapped;
                grid = Some(lattice);
            }
        }
        self.store(id, node, &mut local, grid)?;
        Ok(Patch {
            triangles,
            original,
        })
    }
    fn store(
        &mut self,
        id: u32,
        mut node: Node,
        local: &mut Mesh,
        grid: Option<super::compact::Grid>,
    ) -> Result<(), Error> {
        let count = local.indices.len() / 3;
        if count == 0 || count > MAX_PAGE_TRIANGLES {
            return Err(Error(
                "patch has too many fixed seams, split disconnected mesh islands",
            ));
        }
        node.triangles = count as u32;
        node.vertices = local.verts.len() as u32;
        if grid.is_some() {
            super::strips::reorder(local);
        }
        let page = codec::encode(local, grid);
        self.payload_bytes += page.len();
        if self.payload_bytes > MAX_FILE_BYTES {
            return Err(Error("SCMESH exceeds 1 GiB"));
        }
        self.nodes[id as usize] = node;
        self.pages[id as usize] = page;
        Ok(())
    }
}

fn bounds(node: &mut Node, lo: V3, hi: V3) {
    node.center = (hi + lo) * 0.5;
    let ext = (hi - node.center).max(node.center - lo);
    // Round outward by one ULP. Restoring center +/- extent must contain
    // the original interval even when subtracting very different scales.
    node.extent = V3::from(&ext.array().map(|x| if x == 0. { 0. } else { x.next_up() }));
    node.radius = node.extent.len();
}

fn compact(mesh: &mut Mesh) {
    let mut map = vec![NONE; mesh.verts.len()];
    let mut verts = Vec::with_capacity(mesh.verts.len());
    for id in &mut mesh.indices {
        let index = &mut map[*id as usize];
        if *index == NONE {
            *index = verts.len() as u32;
            verts.push(mesh.verts[*id as usize]);
        }
        *id = *index;
    }
    mesh.verts = verts;
}
