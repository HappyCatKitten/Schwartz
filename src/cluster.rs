//! Fixed-border mesh hierarchies for bounded, demand-driven rendering.
//!
//! Build once with [build]. Fetch just the header and directory with
//! [Catalog::prefix_len] and [Catalog::parse]. The first page always covers
//! the whole mesh. Retain one [Cut] per view. Pass the known resident set to
//! [Cut::update], pin its `keep` IDs, draw the ready pages and queue the missing
//! ranges. A parent is replaced only once every visible child is ready.
//!
//! Attributes and positions are lossless by default. [build_compact]
//! optionally quantizes positions and normals. Adjacent patches
//! composed at different depths share exactly the same boundary edges.
use crate::{math::V3, mesh::Mesh};
use std::fmt;
use std::ops::Range;

mod bounded;
mod builder;
mod codec;
mod compact;
mod graph;
mod planes;
mod seams;
mod simplify;
mod strips;
mod traversal;
pub use builder::{
    build, build_compact, build_graph, build_graph_bounded, build_graph_compact,
    build_graph_with_proxy, build_with, remove_collapsed_faces, triplanar, BuildOptions,
};
pub use codec::repack_pages;
pub use traversal::{Cut, View};

/// Bytes needed to discover the size of the directory.
pub const HEADER_BYTES: usize = 64;
/// Each directory entry describes a single page.
pub const NODE_BYTES: usize = 64;
/// The only root, always the first page after the directory.
pub const ROOT: u32 = 0;
/// Encodes both a missing child and the root's parent.
pub const NONE: u32 = u32::MAX;
const MAGIC: &[u8; 8] = b"SCMESH\0\x01";
const MAX_NODES: usize = 262_143;
const MAX_DEPTH: u32 = 48;
const MAX_TRIANGLES: usize = 16_777_216;
const MAX_PAGE_TRIANGLES: usize = 65_536;
const MAX_FILE_BYTES: usize = 1 << 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error(pub &'static str);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Error {}

/// Bounds include the full detail of every descendant, even on coarse pages.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub center: V3,
    pub extent: V3,
    pub radius: f32,
    /// Nondecreasing geometric deviation estimate in local units, zero on leaves.
    pub error: f32,
    pub children: [u32; 2],
    pub parent: u32,
    pub depth: u32,
    /// Triangles in this page, excluding its descendants.
    pub triangles: u32,
    pub vertices: u32,
    /// Triangles in the corresponding full-resolution patch.
    pub source_triangles: u32,
    /// Absolute range in the container. Every page decodes independently.
    pub offset: u32,
    pub length: u32,
    pub checksum: u32,
}
impl Node {
    #[inline]
    pub fn is_leaf(&self) -> bool {
        self.children[0] == NONE
    }

    /// Unpacked vertex and 32-bit index buffer storage, excluding driver metadata.
    pub fn gpu_bytes(&self) -> u64 {
        u64::from(self.vertices) * std::mem::size_of::<crate::mesh::Vertex>() as u64
            + u64::from(self.triangles) * 12
    }

    pub fn range(&self) -> Range<usize> {
        self.offset as usize..self.offset.saturating_add(self.length) as usize
    }

    /// Approximate projected deviation at the nearest point of this box.
    /// Use the eye in mesh coordinates and the focal length in pixels.
    #[inline]
    pub fn projected_error(&self, eye: V3, focal_px: f32) -> f32 {
        let d = ((eye - self.center).abs() - self.extent).max(crate::math::ZERO);
        self.error * focal_px.max(0.) / d.len().max(1.0e-6)
    }
}

/// Validated metadata, independent of the file's lifetime and page storage.
#[derive(Clone, Debug)]
pub struct Catalog {
    pub nodes: Vec<Node>,
    pub source_triangles: u32,
    pub file_len: usize,
}

impl Catalog {
    /// Pass at least [HEADER_BYTES] bytes to discover the directory size.
    pub fn prefix_len(bytes: &[u8]) -> Result<usize, Error> {
        codec::prefix_len(bytes)
    }
    /// Parse a directory or a whole file. Page checksums are checked lazily by [Self::decode].
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        codec::parse(bytes)
    }
    /// Decode exactly the bytes from the node's [Node::range], after checking the checksum.
    pub fn decode(&self, id: u32, page: &[u8]) -> Result<Mesh, Error> {
        let node = self
            .nodes
            .get(id as usize)
            .ok_or(Error("unknown page id"))?;
        codec::decode(node, page)
    }
    /// Convenience for a host that already holds the entire file.
    pub fn mesh(&self, id: u32, bytes: &[u8]) -> Result<Mesh, Error> {
        let node = self
            .nodes
            .get(id as usize)
            .ok_or(Error("unknown page id"))?;
        self.decode(
            id,
            bytes.get(node.range()).ok_or(Error("page outside input"))?,
        )
    }
}

#[cfg(test)]
mod tests;
