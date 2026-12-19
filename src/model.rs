//! Model import for native and WebAssembly hosts. No file or network access.
//!
//! Static imports return one indexed opaque mesh with style 0. Enable
//! `animation` to import GLB skins and clips. See `docs/models.md`.
use crate::math::{v, V3};
use crate::mesh::Mesh;

mod accessor;
mod glb;
mod json;
mod obj;
#[cfg(feature = "animation")]
pub use glb::animated::{from_animated_glb, AnimatedModel};
#[cfg(test)]
mod tests;

/// Hosts can reject oversized inputs before allocating a transfer buffer.
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_VERTICES: usize = 1_000_000;
const MAX_INDICES: usize = 6_000_000;
type Load<T> = Result<T, String>;

/// Flatten the selected scene of a binary glTF 2.0 asset, baking node transforms,
/// material base color factors and vertex colors. Uses embedded geometry only.
pub fn from_glb(bytes: &[u8]) -> Result<Mesh, String> {
    import(bytes.len(), "GLB", || glb::read(bytes))
}

/// Parse Wavefront OBJ faces, including relative indices and planar polygons.
/// Material libraries and other external resources are ignored.
pub fn from_obj(source: &str) -> Result<Mesh, String> {
    import(source.len(), "OBJ", || obj::read(source))
}

fn import(len: usize, format: &str, load: impl FnOnce() -> Load<Mesh>) -> Load<Mesh> {
    if len > MAX_INPUT_BYTES {
        return Err(format!("{format} exceeds 64 MiB"));
    }
    let mesh = load().map_err(|why| format!("{format}: {why}"))?;
    if mesh.indices.is_empty() {
        return Err(format!("{format} contains no triangles"));
    }
    Ok(mesh)
}

/// Check expansion before copying vertices from a repeated node or splitting faces.
fn reserve(mesh: &mut Mesh, vertices: usize, indices: usize) -> Load<()> {
    if vertices > MAX_VERTICES - mesh.verts.len() || indices > MAX_INDICES - mesh.indices.len() {
        return Err("model exceeds 1,000,000 vertices or 6,000,000 indices".into());
    }
    mesh.verts
        .try_reserve(vertices)
        .map_err(|_| "out of memory for vertices")?;
    mesh.indices
        .try_reserve(indices)
        .map_err(|_| "out of memory for indices")?;
    Ok(())
}

fn position(p: V3) -> Load<V3> {
    if !p.finite() || p.abs().max_component() > 1e6 {
        return Err("position outside the supported range of ±1,000,000 units".into());
    }
    Ok(p)
}

// Scale first to avoid overflow or underflow when normalizing face cross products.
fn unit(n: V3) -> Load<V3> {
    let scale = n.abs().max_component();
    if !n.finite() || scale == 0. {
        return Err("invalid or zero-length normal".into());
    }
    Ok(v(n.x / scale, n.y / scale, n.z / scale).norm())
}
