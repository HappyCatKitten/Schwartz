//! Range-addressed static world partitions for native, browser and headless games.
//!
//! Cook cells with [cook] or `cook_with_level`. Mount an [Asset], update a
//! [Stream] once per frame, then consume its active near and proxy actor slices.
//! Rendering, collision and network scheduling are host responsibilities.
mod bounds;
#[cfg(feature = "city_stream")]
pub mod city;
mod catalog;
mod codec;
mod cook;
mod state;
mod stream;
#[cfg(test)]
mod tests;

pub use catalog::{Asset, Catalog, CellInfo};
#[cfg(feature = "levels")]
pub use cook::cook_with_level;
pub use cook::{cook, Cell};
pub use state::Override;
pub use stream::{Budget, CellLevel, Request, Stats, Stream, MAX_MOVERS};

/// Read this much before consulting [Catalog::prefix_len].
pub const HEADER_BYTES: usize = 64;
/// Range descriptor in the resident directory.
pub const CELL_BYTES: usize = 64;
/// Static actor payload, including placement, material and collision fields.
pub const ACTOR_BYTES: usize = 84;
const MESH_BYTES: usize = 32;
const MAGIC: &[u8; 8] = b"SCPART\0\x01";
const MAX_CELLS: usize = 131_072;
const MAX_PROXIES: usize = 131_072;
const MAX_DETAILS: usize = 4096;
const MAX_CELL_PROXIES: usize = 256;
const MAX_FILE: u64 = 2_147_483_647;
const CHECKSUM: usize = 48;
const MAX_OVERRIDES: usize = 131_072;

/// CRC-32 of the vertex count, XYZ positions and triangle indices. Surface
/// attributes are deliberately excluded so material edits keep their slots.
#[cfg(feature = "geometry")]
pub fn mesh_tag(mesh: &crate::mesh::Mesh) -> u32 {
    let mut tag = codec::checksum(&(mesh.verts.len() as u32).to_le_bytes());
    for v in &mesh.verts {
        for p in v.p.array() {
            tag = codec::extend(tag, &p.to_le_bytes());
        }
    }
    for i in &mesh.indices {
        tag = codec::extend(tag, &i.to_le_bytes());
    }
    tag
}
