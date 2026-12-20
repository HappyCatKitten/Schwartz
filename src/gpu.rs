//! Minimal platform boundary. The core decides resource layouts, visibility,
//! draw order, render targets, shaders and passes. The host owns GL handles.
use crate::math::*;
use crate::mesh::*;
use crate::scene::{Surface, MAX_LIGHTS};

#[cfg(target_arch = "wasm32")]
mod host {
    #[link(wasm_import_module = "gpu")]
    extern "C" {
        pub fn program(id: u32, vs: *const u8, vlen: usize, fs: *const u8, flen: usize);
        pub fn mesh(id: u32, v: *const u8, vlen: usize, i: *const u32, ilen: usize);
        pub fn release(id: u32);
        pub fn target(id: u32, w: u32, h: u32, format: u32);
        pub fn submit(global: *const u8, bytes: usize, instances: *const u8, size: usize);
        pub fn pass(shader: u32, target: u32, flags: u32, x: f32, y: f32, z: f32, w: f32);
        pub fn draws(ptr: *const u32, count: usize);
        #[cfg(feature = "gpu_geometry")]
        pub fn geometry_jobs(
            views: *const u8,
            view_count: usize,
            nodes: *const u8,
            node_count: usize,
            groups: *const u8,
            group_count: usize,
            triangle_limit: u32,
        ) -> u32;
        #[cfg(feature = "texture_stream")]
        pub fn tile_field(w: u32, h: u32, layers: u32);
        #[cfg(feature = "material_tiles")]
        pub fn tile_bc3() -> u32;
        #[cfg(feature = "material_tiles")]
        pub fn tile_field_bc3(w: u32, h: u32, layers: u32);
        #[cfg(feature = "texture_stream")]
        pub fn tile_upload(x: u32, y: u32, layer: u32, data: *const u8);
        #[cfg(any(feature = "reflection_maps", feature = "surface_cache"))]
        pub fn max_texture_size() -> u32;
        #[cfg(any(
            feature = "texture_stream",
            feature = "radiance",
            feature = "reflection_maps"
        ))]
        pub fn upload_rgba8(slot: u32, w: u32, h: u32, data: *const u8);
        #[cfg(feature = "card_occluders")]
        pub fn card_boxes(data: *const u8, size: usize);
        #[cfg(feature = "card_guides")]
        pub fn card_guides(data: *const u8, size: usize);
        #[cfg(feature = "transport_links")]
        pub fn transport_links(bytes: u32) -> u32;
        pub fn finish();
    }
}
#[cfg(all(not(target_arch = "wasm32"), feature = "desktop"))]
#[path = "../native/gl.rs"]
pub mod host;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "desktop")))]
mod host {
    // Core tests and headless simulation can run without a graphics context.
    pub unsafe fn program(_: u32, _: *const u8, _: usize, _: *const u8, _: usize) {}
    pub unsafe fn mesh(_: u32, _: *const u8, _: usize, _: *const u32, _: usize) {}
    pub unsafe fn release(_: u32) {}
    pub unsafe fn target(_: u32, _: u32, _: u32, _: u32) {}
    pub unsafe fn submit(_: *const u8, _: usize, _: *const u8, _: usize) {}
    pub unsafe fn pass(_: u32, _: u32, _: u32, _: f32, _: f32, _: f32, _: f32) {}
    pub unsafe fn draws(_: *const u32, _: usize) {}
    #[cfg(feature = "texture_stream")]
    pub unsafe fn tile_field(_: u32, _: u32, _: u32) {}
    #[cfg(feature = "texture_stream")]
    pub unsafe fn tile_upload(_: u32, _: u32, _: u32, _: *const u8) {}
    #[cfg(any(feature = "reflection_maps", feature = "surface_cache"))]
    pub unsafe fn max_texture_size() -> u32 {
        8192
    }
    #[cfg(any(
        feature = "texture_stream",
        feature = "radiance",
        feature = "reflection_maps"
    ))]
    pub unsafe fn upload_rgba8(_: u32, _: u32, _: u32, _: *const u8) {}
    #[cfg(feature = "card_occluders")]
    pub unsafe fn card_boxes(_: *const u8, _: usize) {}
    #[cfg(feature = "card_guides")]
    pub unsafe fn card_guides(_: *const u8, _: usize) {}
    pub unsafe fn finish() {}
}

#[cfg(feature = "card_occluders")]
pub(crate) use host::card_boxes;
#[cfg(feature = "card_guides")]
pub(crate) use host::card_guides;
#[cfg(all(feature = "gpu_geometry", target_arch = "wasm32"))]
pub(crate) use host::geometry_jobs;
#[cfg(all(feature = "transport_links", target_arch = "wasm32"))]
pub(crate) use host::transport_links;

pub const COLOR: u32 = 1;
pub const SHADOW: u32 = 2;
pub const G_BUFFER: u32 = 3;
pub const COLOR8: u32 = 4;
pub const CAPTURE: u32 = 5;
#[cfg(feature = "rect_lights")]
pub const LOCAL_DEPTH: u32 = 6;
pub const GEOMETRY: u32 = 1;
pub const DEPTH_ONLY: u32 = 2;
pub const MIRROR: u32 = 4;
pub const BLEND: u32 = 8;
pub const PRESERVE: u32 = 16;
pub const PROCEDURAL: u32 = 32;
#[cfg(feature = "transmission")]
pub const GLASS_COPY: u32 = 64;

#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Light {
    pub pos_radius: [f32; 4],
    pub power: [f32; 4],
    #[cfg(feature = "spotlights")]
    pub cone: [f32; 4],
    #[cfg(feature = "rect_lights")]
    pub rect_u: [f32; 4],
    #[cfg(feature = "rect_lights")]
    pub rect_v: [f32; 4],
}

/// std140 layout, mirrored in shaders/frame.glsl.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Frame {
    pub clip: M4,
    pub world: M4,
    pub previous: M4,
    pub shadow0: M4,
    pub shadow1: M4,
    pub eye: [f32; 4],
    pub sun: [f32; 4],
    pub sunlight: [f32; 4],
    pub sky: [f32; 4],
    pub air: [f32; 4],
    pub lake: [f32; 4],
    pub water_color: [f32; 4],
    pub grade: [f32; 4],
    pub lens: [f32; 4],
    pub effects: [f32; 4],
    pub size: [f32; 4],
    pub options: [f32; 4],
    pub debug: [f32; 4],
    pub focus: [f32; 4],
    pub cursor: [f32; 4],
    pub lights: [Light; MAX_LIGHTS],
    pub splashes: [[f32; 4]; crate::scene::SPLASH_COUNT],
    pub light_mask: [[[u32; 16]; 8]; 2],
    #[cfg(feature = "taa")]
    pub resolve: [f32; 4],
    #[cfg(feature = "upscale")]
    pub motion: crate::motion::Matrices,
    #[cfg(feature = "radiance")]
    pub radiance: [f32; 4],
    #[cfg(feature = "shadow_pages")]
    pub shadow_pages: crate::shadow_pages::PageTable,
    #[cfg(feature = "texture_stream")]
    pub tiled: [f32; 4],
    #[cfg(feature = "weather")]
    pub weather: crate::weather::Uniforms,
    #[cfg(feature = "probes")]
    pub probe: crate::render::probes::Uniforms,
    #[cfg(feature = "contact_shadows")]
    pub contacts: [[f32; 4]; 25],
    #[cfg(feature = "surfaces")]
    pub sky_tint: [f32; 4],
    #[cfg(feature = "reflection_maps")]
    pub captures: crate::render::captures::Uniforms,
    #[cfg(feature = "exposure")]
    pub exposure: [[f32; 4]; 6],
    #[cfg(feature = "surface_cache")]
    pub cards: crate::render::cache::Uniforms,
    #[cfg(feature = "horizon_ao")]
    pub horizon: [f32; 4],
    #[cfg(feature = "swell")]
    pub swell: [u32; 4],
    #[cfg(feature = "buoyancy")]
    pub wake: [[u32; 4]; 2],
    #[cfg(feature = "stellar")]
    pub stellar: [[f32; 4]; 3],
    #[cfg(feature = "satellite")]
    pub satellite: [f32; 4],
    #[cfg(feature = "canopy")]
    pub canopy: [f32; 4],
    #[cfg(feature = "aerial")]
    pub aerial: [[f32; 4]; 2],
}

// Keep even the combined feature set within the WebGL 2 uniform block floor.
const _: () = assert!(std::mem::size_of::<Frame>() <= 16 * 1024);

#[cfg(all(test, feature = "canopy", feature = "aerial"))]
#[test]
fn atmosphere_uniforms_fit_the_webgl_block() {
    use std::mem::{offset_of, size_of};
    let size = size_of::<Frame>();
    assert!(size <= 16 * 1024);
    assert_eq!(size % 16, 0);
    assert_eq!(offset_of!(Frame, canopy), size - 48);
    assert_eq!(offset_of!(Frame, aerial), size - 32);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Instance {
    pub rows: [[f32; 4]; 3],
    pub color_id: [f32; 4],
    pub material: [f32; 4],
}
impl Instance {
    pub fn new(m: M4, mat: Surface, id: u32) -> Self {
        Self {
            rows: [m.row(0), m.row(1), m.row(2)],
            color_id: mat.color.with(id as f32),
            material: [mat.rough, mat.metal, mat.glow, mat.texture as f32],
        }
    }
}
#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Draw {
    pub geometry: u32,
    pub first: u32,
    pub count: u32,
    pub indices: u32,
    pub offset: u32,
}

pub fn program(id: u32, vs: &str, fs: &str) {
    // Hosts synchronously copy shader sources and upload data before returning.
    unsafe { host::program(id, vs.as_ptr(), vs.len(), fs.as_ptr(), fs.len()) }
}
pub fn mesh(id: u32, mesh: &Mesh) {
    unsafe {
        host::mesh(
            id,
            mesh.verts.as_ptr().cast(),
            std::mem::size_of_val(mesh.verts.as_slice()),
            mesh.indices.as_ptr(),
            mesh.indices.len(),
        )
    }
}
/// Replace positions/normals of a live mesh without re-uploading its
/// triangle list. The host sees a null index pointer for a vertex-only write.
pub fn stream(id: u32, vertices: &[Vertex]) {
    unsafe {
        host::mesh(
            id,
            vertices.as_ptr().cast(),
            std::mem::size_of_val(vertices),
            std::ptr::null(),
            0,
        )
    }
}
pub fn release(id: u32) {
    unsafe { host::release(id) }
}
pub fn target(id: u32, w: u32, h: u32, format: u32) {
    unsafe { host::target(id, w.max(1), h.max(1), format) }
}
#[cfg(feature = "texture_stream")]
pub(crate) fn tile_field([w, h, layers]: [u32; 3], compressed: bool) {
    #[cfg(all(feature = "material_tiles", target_arch = "wasm32"))]
    if compressed {
        unsafe { host::tile_field_bc3(w, h, layers) }
        return;
    }
    debug_assert!(!compressed);
    assert!((1..=528).contains(&w) && (1..=528).contains(&h) && (1..=256).contains(&layers));
    unsafe { host::tile_field(w, h, layers) }
}
#[cfg(feature = "material_tiles")]
pub(crate) fn tile_bc3() -> bool {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        host::tile_bc3() != 0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}
#[cfg(feature = "texture_stream")]
pub(crate) fn tile_upload([x, y, layer]: [u32; 3], bytes: &[u8]) {
    #[cfg(all(feature = "material_tiles", target_arch = "wasm32"))]
    let valid = bytes.len() == crate::texture_stream::PLANE_BYTES
        || bytes.len() == crate::texture_stream::PAGE_BYTES;
    #[cfg(not(all(feature = "material_tiles", target_arch = "wasm32")))]
    let valid = bytes.len() == crate::texture_stream::PAGE_BYTES;
    assert!(valid);
    unsafe { host::tile_upload(x, y, layer, bytes.as_ptr()) }
}
#[cfg(any(feature = "reflection_maps", feature = "surface_cache"))]
pub(crate) fn max_texture_size() -> u32 {
    unsafe { host::max_texture_size() }
}
/// Upload the CPU illumination field, material table, surface cards or reflection atlas.
#[cfg(any(
    feature = "texture_stream",
    feature = "radiance",
    feature = "reflection_maps"
))]
pub fn upload_rgba8(slot: u32, w: u32, h: u32, bytes: &[u8]) {
    assert!(
        matches!(slot, 26 | 28)
            || (cfg!(feature = "reflection_maps") && slot == 44)
            || (cfg!(feature = "surface_cache") && matches!(slot, 49..=53))
    );
    assert!(w > 0 && h > 0 && w <= 8192 && h <= 8192);
    assert_eq!(bytes.len(), (w * h * 4) as usize);
    unsafe { host::upload_rgba8(slot, w, h, bytes.as_ptr()) }
}
pub fn submit(frame: &Frame, instances: &[Instance]) {
    unsafe {
        host::submit(
            (frame as *const Frame).cast(),
            std::mem::size_of::<Frame>(),
            instances.as_ptr().cast(),
            std::mem::size_of_val(instances),
        )
    }
}
pub fn pass(shader: u32, target: u32, flags: u32, [x, y, z, w]: [f32; 4]) {
    unsafe { host::pass(shader, target, flags, x, y, z, w) }
}
pub fn draws(list: &[Draw]) {
    unsafe { host::draws(list.as_ptr().cast(), list.len()) }
}
/// An opaque pass generated from vertex and instance IDs. The vertex shader
/// receives a contiguous virtual vertex range across equal-sized batches.
pub fn procedural(program: u32, target: u32, vertices: u32, instances: u32, batches: u32) {
    assert!(vertices > 0 && instances > 0 && batches > 0 && instances.is_multiple_of(batches));
    assert!(vertices as u64 * instances as u64 <= 1 << 24);
    pass(
        program,
        target,
        PROCEDURAL,
        [
            vertices as f32,
            (instances / batches) as f32,
            batches as f32,
            0.,
        ],
    );
}

pub fn finish() {
    unsafe { host::finish() }
}
