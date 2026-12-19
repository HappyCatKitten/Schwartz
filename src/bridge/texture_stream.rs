//! Range I/O for the texture cache. Wasm owns the directory, ticket checks,
//! upload limits, backing pixels and cache residency.
use super::{buffer, with};
use crate::texture_stream::{Asset, Budget, Cache, Catalog, Request, HEADER_BYTES, PAGE_BYTES};

fn input<R>(len: usize, read: impl FnOnce(&[u8]) -> R) -> Option<R> {
    buffer(|b| {
        if len > size_of_val(b.as_slice()) {
            return None;
        }
        // The entire range is initialized. Keep the byte view inside the
        // buffer borrow and never invoke JS while using it.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast(), len) };
        Some(read(bytes))
    })
}

#[no_mangle]
pub extern "C" fn vt_directory() -> u32 {
    input(HEADER_BYTES, Catalog::prefix_len)
        .and_then(Result::ok)
        .unwrap_or_default() as u32
}

#[no_mangle]
pub extern "C" fn vt_validate(slots: u32, uploads: u32, pending: u32, transfer_bytes: u32) -> u32 {
    u32::from(
        Budget {
            slots,
            uploads,
            pending,
            transfer_bytes,
        }
        .validate()
        .is_ok(),
    )
}

#[no_mangle]
pub extern "C" fn vt_mount(
    prefix: usize,
    slots: u32,
    uploads: u32,
    pending: u32,
    transfer_bytes: u32,
) -> u32 {
    let Some(len) = prefix.checked_add(PAGE_BYTES) else {
        return 0;
    };
    let Some(Ok(asset)) = input(len, |data| {
        Asset::external(&data[..prefix], &data[prefix..])
    }) else {
        return 0;
    };
    let budget = Budget {
        slots,
        uploads,
        pending,
        transfer_bytes,
    };
    with(|ctx| ctx.mount_texture(asset, budget).unwrap_or_default())
}

#[no_mangle]
pub extern "C" fn vt_unmount() {
    with(|ctx| ctx.unmount_texture());
}

#[no_mangle]
pub extern "C" fn vt_config(slots: u32, uploads: u32, pending: u32, transfer_bytes: u32) -> u32 {
    let budget = Budget {
        slots,
        uploads,
        pending,
        transfer_bytes,
    };
    with(|ctx| {
        u32::from(
            ctx.texture_mut()
                .is_some_and(|c| c.set_budget(budget).is_ok()),
        )
    })
}

#[no_mangle]
pub extern "C" fn vt_requests() -> u32 {
    let requests = with(|ctx| {
        ctx.texture_mut()
            .map(Cache::take_requests)
            .unwrap_or_default()
    });
    if !requests.is_empty() {
        buffer(|b| {
            if b.len() < requests.len() * 5 {
                b.resize(requests.len() * 5, 0.)
            }
            for (row, r) in b.as_chunks_mut::<5>().0.iter_mut().zip(&requests) {
                row.copy_from_slice(
                    &[r.generation, r.ticket, r.page, r.offset, r.length].map(f32::from_bits),
                );
            }
        });
    }
    requests.len() as u32
}

#[no_mangle]
pub extern "C" fn vt_pending(
    generation: u32,
    ticket: u32,
    page: u32,
    offset: u32,
    length: u32,
) -> u32 {
    let r = Request {
        generation,
        ticket,
        page,
        offset,
        length,
    };
    with(|ctx| u32::from(ctx.texture().is_some_and(|cache| cache.pending(r))))
}

// 1 accepted, 0 stale request, -1 transfer error. The cache owns retries.
#[no_mangle]
pub extern "C" fn vt_reply(
    generation: u32,
    ticket: u32,
    page: u32,
    offset: u32,
    length: u32,
    len: usize,
) -> i32 {
    let r = Request {
        generation,
        ticket,
        page,
        offset,
        length,
    };
    with(|ctx| {
        let Some(cache) = ctx.texture_mut() else {
            return 0;
        };
        if len == PAGE_BYTES && length as usize == len {
            if let Some(result) = input(len, |data| cache.finish_request(r, data)) {
                return result.map_or(-1, i32::from);
            }
        }
        -i32::from(cache.fail_request(r))
    })
}

#[no_mangle]
pub extern "C" fn vt_stats() {
    with(|ctx| {
        let cache = ctx.texture();
        let s = cache.map(Cache::stats).unwrap_or_default();
        let b = cache.map(Cache::budget).unwrap_or_default();
        let d = Budget::default();
        let words = [
            cache.map_or(0, Cache::generation),
            s.pages,
            s.resident,
            s.bytes,
            s.demanded,
            s.wanted,
            s.pending,
            s.ready,
            s.requested,
            s.uploads,
            s.evicted,
            s.canceled,
            s.limited,
            s.fallbacks,
            s.faults,
            s.bytes_read,
            s.total_read as u32,
            (s.total_read >> 32) as u32,
            s.total_requests as u32,
            (s.total_requests >> 32) as u32,
            s.total_uploads as u32,
            (s.total_uploads >> 32) as u32,
            s.total_evictions as u32,
            (s.total_evictions >> 32) as u32,
            s.total_faults as u32,
            (s.total_faults >> 32) as u32,
            b.slots,
            b.uploads,
            b.pending,
            b.transfer_bytes,
            d.slots,
            d.uploads,
            d.pending,
            d.transfer_bytes,
        ];
        // Integer bit views avoid rounding large byte counts to f32.
        buffer(|v| {
            if v.len() < words.len() {
                v.resize(words.len(), 0.)
            }
            v[..words.len()].copy_from_slice(&words.map(f32::from_bits));
        });
    });
}
