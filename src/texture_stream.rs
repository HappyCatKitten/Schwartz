//! Demand-driven virtual textures for headless, desktop and browser hosts.
//!
//! Build a mip pyramid with [cook]. Open an [Asset], update a [Cache] with
//! this frame's [Demand] rectangles, upload [Cache::take_uploads] and publish
//! [Cache::page_table] in that order. External hosts service [Request] ranges
//! asynchronously. The root tile always lives in atlas slot zero.
mod archive;
#[cfg(feature = "material_tiles")]
mod bc3;
#[cfg(feature = "material_tiles")]
pub use bc3::{decode_plane, PLANE_BYTES};
#[cfg(feature = "material_tiles")]
pub use cook::materials::{cook_materials, Material, MAX_MATERIALS};
mod cache;
mod cook;
mod plan;

pub use archive::{Asset, Catalog, Options};
pub use cache::{Budget, Cache, Demand, Mapping, Request, Stats, Upload};
pub use cook::{cook, cook_with};

pub const HEADER_BYTES: usize = 64;
/// Source texels along one edge of a virtual tile.
pub const TILE: u32 = 128;
/// Neighbour texels copied around each tile at its own mip.
pub const GUTTER: u32 = 2;
/// Physical texels per tile edge, including both gutters.
pub const STRIDE: u32 = TILE + 2 * GUTTER;
pub const PAGE_BYTES: usize = (STRIDE * STRIDE * 4) as usize;
#[cfg(test)]
mod tests;
