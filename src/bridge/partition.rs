//! Range transfers cross the Wasm boundary synchronously. Catalog validation,
//! selection, reservation, late reply rejection and edits all live in Stream.
use super::{buffer, with};
use crate::{
    math::v,
    partition::{Asset, Budget, Catalog, Request, Stream, HEADER_BYTES},
    scene::Surface,
};

fn input<R>(len: usize, read: impl FnOnce(&[u8]) -> R) -> Option<R> {
    buffer(|b| {
        if len > size_of_val(b.as_slice()) {
            return None;
        }
        // BUFFER is borrowed for this call. No host callbacks or writes to
        // the transfer allocation occur while this byte view is live.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast(), len) };
        Some(read(bytes))
    })
}

#[no_mangle]
pub extern "C" fn wp_directory() -> u32 {
    input(HEADER_BYTES, Catalog::prefix_len)
        .and_then(Result::ok)
        .unwrap_or_default() as u32
}

#[no_mangle]
pub extern "C" fn wp_mount(prefix: usize) -> u32 {
    let asset = input(prefix, Asset::external);
    // Keep an ordinary working buffer, not a second resident directory.
    buffer(|b| {
        if b.capacity() > 65536 {
            *b = vec![0.; 256];
        }
    });
    let Some(Ok(asset)) = asset else { return 0 };
    with(|ctx| ctx.mount_partition(asset).unwrap_or_default())
}

#[no_mangle]
pub extern "C" fn wp_unmount() {
    with(|ctx| ctx.unmount_partition())
}

#[no_mangle]
pub extern "C" fn wp_config(
    near: f32,
    far: f32,
    hysteresis: f32,
    cells: u32,
    actors: u32,
    bytes: u32,
    proxies: u32,
    requests: u32,
    pending: u32,
    transfer_bytes: u32,
) -> u32 {
    let budget = Budget {
        near,
        far,
        hysteresis,
        cells,
        actors,
        bytes,
        proxies,
        requests,
        pending,
        transfer_bytes,
    };
    with(|ctx| {
        u32::from(
            ctx.partition_mut()
                .is_some_and(|s| s.set_budget(budget).is_ok()),
        )
    })
}

#[no_mangle]
pub extern "C" fn wp_requests() -> u32 {
    let requests = with(|ctx| {
        ctx.partition_mut()
            .map(Stream::take_requests)
            .unwrap_or_default()
    });
    if !requests.is_empty() {
        buffer(|b| {
            if b.len() < requests.len() * 5 {
                b.resize(requests.len() * 5, 0.);
            }
            for (row, r) in b.as_chunks_mut::<5>().0.iter_mut().zip(&requests) {
                row.copy_from_slice(
                    &[r.generation, r.ticket, r.cell, r.offset, r.length].map(f32::from_bits),
                );
            }
        });
    }
    requests.len() as u32
}

#[no_mangle]
pub extern "C" fn wp_pending(
    generation: u32,
    ticket: u32,
    cell: u32,
    offset: u32,
    length: u32,
) -> u32 {
    let r = Request {
        generation,
        ticket,
        cell,
        offset,
        length,
    };
    with(|ctx| u32::from(ctx.partition().is_some_and(|s| s.pending(r))))
}

// 1 committed, 0 ignored stale response, -1 transfer failure (retry enabled).
#[no_mangle]
pub extern "C" fn wp_reply(
    generation: u32,
    ticket: u32,
    cell: u32,
    offset: u32,
    length: u32,
    len: usize,
) -> i32 {
    let r = Request {
        generation,
        ticket,
        cell,
        offset,
        length,
    };
    with(|ctx| {
        let Some(s) = ctx.partition_mut() else {
            return 0;
        };
        if len == length as usize {
            if let Some(result) = input(len, |data| s.finish_request(r, data)) {
                return result.map_or(-1, i32::from);
            }
        }
        -i32::from(s.fail_request(r))
    })
}

#[no_mangle]
pub extern "C" fn wp_find(x: i32, z: i32) -> i32 {
    with(|ctx| {
        ctx.partition()
            .and_then(|s| s.catalog().find(x, z))
            .map_or(-1, |id| id as i32)
    })
}

// Flags 1/2 mean visible/hidden and 4 means material. Zero clears both.
// A combined visibility + material patch commits as one validated edit.
#[no_mangle]
pub extern "C" fn wp_edit(
    cell: u32,
    local: u32,
    flags: u32,
    red: f32,
    green: f32,
    blue: f32,
    rough: f32,
    metal: f32,
    glow: f32,
    texture: i32,
) -> i32 {
    with(|ctx| {
        let Some(s) = ctx.partition_mut() else {
            return -1;
        };
        if flags == 0 {
            return s.clear_override(cell, local).map_or(-1, i32::from);
        }
        if flags > 6 || flags == 3 {
            return -1;
        }
        let mut edit = s.get_override(cell, local).unwrap_or_default();
        if flags & 3 != 0 {
            edit.hidden = Some(flags & 2 != 0);
        }
        if flags & 4 != 0 {
            edit.material = Some(Surface {
                color: v(red, green, blue),
                rough,
                metal,
                glow,
                texture,
            });
        }
        s.set_override(cell, local, edit).map_or(-1, i32::from)
    })
}

#[no_mangle]
pub extern "C" fn wp_save() -> usize {
    let Some(bytes) = with(|ctx| ctx.partition().map(Stream::save_state)) else {
        return 0;
    };
    buffer(|b| {
        // Both the state header and each entry are word-aligned. Copy raw
        // words without numeric casts so a checksum can have any bit pattern.
        let words = bytes.as_chunks::<4>().0;
        if b.len() < words.len() {
            b.resize(words.len(), 0.);
        }
        for (dst, src) in b.iter_mut().zip(words) {
            *dst = f32::from_le_bytes(*src);
        }
    });
    bytes.len()
}

#[no_mangle]
pub extern "C" fn wp_restore(len: usize) -> u32 {
    with(|ctx| {
        u32::from(ctx.partition_mut().is_some_and(|s| {
            input(len, |bytes| s.restore_state(bytes).is_ok()).unwrap_or_default()
        }))
    })
}

#[no_mangle]
pub extern "C" fn wp_stats() {
    with(|ctx| {
        let stream = ctx.partition();
        let s = stream.map(Stream::stats).unwrap_or_default();
        let k = stream.map(Stream::budget).unwrap_or_default();
        buffer(|b| {
            // Integer bit views preserve byte counters above 16 MiB. Keep
            // both halves of cumulative totals across long browser sessions.
            b[..28].copy_from_slice(
                &[
                    stream.map_or(0, Stream::generation),
                    s.cells,
                    s.source_actors,
                    s.candidates,
                    s.wanted,
                    s.resident,
                    s.pending,
                    s.requested,
                    s.loaded,
                    s.evicted,
                    s.canceled,
                    s.faults,
                    s.limited,
                    s.actors,
                    s.proxies,
                    s.proxy_cells,
                    s.fallbacks,
                    s.bytes,
                    s.bytes_read,
                    s.overrides,
                    s.total_read as u32,
                    (s.total_read >> 32) as u32,
                    s.total_evictions as u32,
                    (s.total_evictions >> 32) as u32,
                    s.total_requests as u32,
                    (s.total_requests >> 32) as u32,
                    s.total_faults as u32,
                    (s.total_faults >> 32) as u32,
                ]
                .map(f32::from_bits),
            );
            b[28..31].copy_from_slice(&[k.near, k.far, k.hysteresis]);
            b[38] = f32::from_bits(s.supports);
            b[39] = f32::from_bits(s.movers);
            b[40] = f32::from_bits(s.promoted);
            b[31..38].copy_from_slice(
                &[
                    k.cells,
                    k.actors,
                    k.bytes,
                    k.proxies,
                    k.requests,
                    k.pending,
                    k.transfer_bytes,
                ]
                .map(f32::from_bits),
            );
        });
    });
}

#[no_mangle]
pub extern "C" fn wp_link(cell: u32, structural: u32, support: u32, horizon: f32) -> u32 {
    with(|ctx| {
        u32::from(
            ctx.partition_mut()
                .is_some_and(|s| s.link_cell(cell, structural, support, horizon).is_ok()),
        )
    })
}

#[no_mangle]
pub extern "C" fn wp_level(cell: u32) -> i32 {
    use crate::partition::CellLevel;
    with(|ctx| {
        let Some(s) = ctx.partition() else {
            return -1;
        };
        if s.catalog().cell(cell).is_none() {
            return -1;
        }
        match s.cell_level(cell) {
            CellLevel::Culled => 0,
            CellLevel::Horizon => 1,
            CellLevel::Proxy => 2,
            CellLevel::Fallback => 3,
            CellLevel::Detail => 4,
        }
    })
}

#[no_mangle]
pub extern "C" fn wp_origin(x: f64, y: f64, z: f64) -> u32 {
    with(|ctx| {
        u32::from(
            ctx.partition_mut()
                .is_some_and(|s| s.set_origin([x, y, z]).is_ok()),
        )
    })
}

#[no_mangle]
pub extern "C" fn wp_relative(x: f64, y: f64, z: f64) -> u32 {
    with(|ctx| {
        let Some(s) = ctx.partition() else {
            return 0;
        };
        let p = s.local_position([x, y, z]);
        if !p.finite() {
            return 0;
        }
        buffer(|b| b[..3].copy_from_slice(&[p.x, p.y, p.z]));
        1
    })
}

#[no_mangle]
pub extern "C" fn wp_handoff(cell: u32, local: u32, x: f64, y: f64, z: f64) -> u32 {
    with(|ctx| {
        u32::from(
            ctx.partition_mut()
                .is_some_and(|s| s.handoff(cell, local, [x, y, z]).is_ok()),
        )
    })
}

#[no_mangle]
pub extern "C" fn wp_grid(cell: u32, local: u32) -> u32 {
    with(|ctx| {
        let Some((x, z)) = ctx.partition().and_then(|s| s.actor_grid(cell, local)) else {
            return 0;
        };
        buffer(|b| b[..2].copy_from_slice(&[f32::from_bits(x as u32), f32::from_bits(z as u32)]));
        1
    })
}

#[no_mangle]
pub extern "C" fn wp_home(cell: u32, local: u32) -> u32 {
    with(|ctx| {
        u32::from(
            ctx.partition_mut()
                .is_some_and(|s| s.return_actor(cell, local)),
        )
    })
}
