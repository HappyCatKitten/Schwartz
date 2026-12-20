//! Synchronous ABI. Network activity stays on the host. A generation identifies
//! an attachment and late responses cannot alter its replacement.
use super::{buffer, with};
use crate::{
    cluster::{Catalog, HEADER_BYTES},
    virtual_geometry::{Asset, Budget, Request},
};

#[cfg(feature = "delivery")]
mod delivery;

fn bytes<R>(n: usize, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    buffer(|b| {
        if n > size_of_val(b.as_slice()) {
            return None;
        }
        // No Wasm callback or reallocation touches this buffer while f borrows it.
        let s = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), n) };
        Some(f(s))
    })
}
#[no_mangle]
pub extern "C" fn vg_directory() -> u32 {
    bytes(HEADER_BYTES, |s| {
        Catalog::prefix_len(s).unwrap_or_default() as u32
    })
    .unwrap_or(0)
}
#[no_mangle]
pub extern "C" fn vg_mount(slot: u32, prefix: usize, page: usize) -> u32 {
    mount(prefix, page, |asset| {
        with(|ctx| ctx.mount_geometry(slot, asset).unwrap_or(0))
    })
}
#[cfg(feature = "instancing")]
#[no_mangle]
pub extern "C" fn vg_mount_detail(slot: u32, prefix: usize, page: usize) -> u32 {
    mount(prefix, page, |asset| {
        with(|ctx| ctx.mount_detail_geometry(slot, asset).unwrap_or(0))
    })
}
fn mount(prefix: usize, page: usize, install: impl FnOnce(Asset) -> u32) -> u32 {
    let Some(n) = prefix.checked_add(page) else {
        return 0;
    };
    let Some(Ok(asset)) = bytes(n, |s| Asset::external(&s[..prefix], &s[prefix..])) else {
        return 0;
    };
    let generation = install(asset);
    // A many-megabyte directory should not pin a separate transfer allocation.
    buffer(|b| {
        if b.len() > 65536 {
            *b = vec![0.; 256]
        }
    });
    generation
}
#[no_mangle]
pub extern "C" fn vg_config(
    pages: u32,
    gpu_bytes: u32,
    triangles: u32,
    error_px: f32,
    uploads: u32,
    transfer_bytes: u32,
) -> u32 {
    with(|ctx| {
        u32::from(
            ctx.renderer
                .visibility
                .virtual_geometry
                .set_budget(Budget {
                    pages,
                    bytes: gpu_bytes,
                    triangles,
                    error_px,
                    uploads,
                    transfer_bytes,
                })
                .is_ok(),
        )
    })
}
#[no_mangle]
pub extern "C" fn vg_mode(enable: u32, debug: u32, flush: u32) {
    with(|ctx| {
        let cache = &mut ctx.renderer.visibility.virtual_geometry;
        cache.set_enabled(enable != 0);
        cache.debug_clusters = debug != 0;
        if flush != 0 {
            cache.flush();
        }
        ctx.renderer.reset = true;
    })
}
#[no_mangle]
pub extern "C" fn vg_requests() -> u32 {
    let requests = with(|ctx| ctx.renderer.visibility.virtual_geometry.take_requests());
    buffer(|b| {
        if b.len() < requests.len() * 5 {
            b.resize(requests.len() * 5, 0.);
        }
        for (row, r) in b.as_chunks_mut::<5>().0.iter_mut().zip(requests.iter()) {
            row.copy_from_slice(
                &[r.slot, r.generation, r.page, r.offset, r.length].map(f32::from_bits),
            );
        }
    });
    requests.len() as u32
}
#[no_mangle]
pub extern "C" fn vg_reply(
    slot: u32,
    generation: u32,
    page: u32,
    offset: u32,
    length: u32,
    n: usize,
) -> i32 {
    let req = Request {
        slot,
        generation,
        page,
        offset,
        length,
    };
    bytes(n, |data| {
        with(|ctx| {
            match ctx
                .renderer
                .visibility
                .virtual_geometry
                .finish_request(req, data)
            {
                Ok(done) => i32::from(done),
                Err(_) => -1,
            }
        })
    })
    .unwrap_or(-1)
}
#[cfg(feature = "geometry_views")]
#[no_mangle]
pub extern "C" fn vg_views(enabled: u32) {
    with(|ctx| {
        ctx.renderer
            .visibility
            .virtual_geometry
            .set_views(enabled != 0)
    });
}
#[no_mangle]
pub extern "C" fn vg_stats() {
    with(|ctx| {
        buffer(|b| {
            let cache = &ctx.renderer.visibility.virtual_geometry;
            let s = cache.stats();
            let k = cache.budget();
            b[..27].copy_from_slice(&[
                s.models as f32,
                s.instances as f32,
                s.source_triangles as f32,
                s.drawn_triangles as f32,
                s.draw_calls as f32,
                s.drawn_pages as f32,
                s.tested as f32,
                s.culled as f32,
                s.fallbacks as f32,
                s.limited as f32,
                s.resident as f32,
                s.gpu_bytes as f32,
                s.requested as f32,
                s.pending as f32,
                s.uploads as f32,
                s.evictions as f32,
                s.bytes_read as f32,
                s.total_read as f32,
                s.total_evictions as f32,
                s.faults as f32,
                s.worst_error_px,
                k.pages as f32,
                k.bytes as f32,
                k.triangles as f32,
                k.error_px,
                k.uploads as f32,
                k.transfer_bytes as f32,
            ]);
            #[cfg(feature = "geometry_views")]
            {
                let v = cache.view_stats();
                b[27..40].copy_from_slice(
                    &[
                        u32::from(cache.views_enabled()),
                        v.camera,
                        v.shadow,
                        v.reflection,
                        v.capture,
                        v.shared,
                        v.resident,
                        v.requested,
                        v.issued,
                        v.limited,
                        v.shadow_draws,
                        v.reflection_draws,
                        v.capture_draws,
                    ]
                    .map(|x| x as f32),
                );
            }
        })
    })
}
