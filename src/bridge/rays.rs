//! Both the GPU and CPU use one layout. Transfer data is borrowed only for
//! the duration of a call. A rejected build never updates the host's tree.
use super::{buffer, reset_transfer};
use crate::ray_mesh;

#[no_mangle]
pub extern "C" fn trace_mesh_build(floats: usize) -> usize {
    buffer(|b| {
        let Some(input) = b.get(..floats) else {
            return 0;
        };
        let Ok(tree) = ray_mesh::build(input) else {
            return 0;
        };
        *b = tree;
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn trace_mesh_batch(tree_len: usize, count: usize) -> usize {
    if count > 131_072 {
        return 0;
    }
    buffer(|b| {
        let Some((tree, data)) = b.split_at_checked(tree_len) else {
            return 0;
        };
        let Some(rays) = data.get(..count * 8) else {
            return 0;
        };
        let Ok(hits) = ray_mesh::trace(tree, rays) else {
            return 0;
        };
        *b = hits;
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn trace_mesh_release() {
    reset_transfer();
}

#[cfg(feature = "surface_cache")]
#[no_mangle]
pub extern "C" fn trace_mesh_lighting(active: u32) {
    super::with(|e| e.trace_overlay_changed(active != 0));
}
