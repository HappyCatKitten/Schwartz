//! Wasm boundary for the city streamer. The host owns asynchronous ranges,
//! gzip decompression and texture storage. All ticket and slot decisions stay here.
use super::{buffer, install, with};
use crate::{
    level::Level,
    math::v,
    partition::city::{Budget, Kind, Range, Stream, Upload},
    scene::kind::CUSTOM,
};
use std::cell::RefCell;

thread_local! {
    static CITY: RefCell<Option<Stream>> = const { RefCell::new(None) };
    static NEXT: RefCell<Option<(Stream, Level)>> = const { RefCell::new(None) };
}
#[link(wasm_import_module = "gpu")]
extern "C" {
    fn city_layer(slot: u32, data: *const u8, len: usize) -> u32;
}

fn read<T>(length: usize, op: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    buffer(|b| {
        if length > b.len() * 4 {
            return None;
        }
        // JS has returned control. The transfer vector remains borrowed
        // throughout the synchronous decoder and upload.
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), length) };
        op(bytes)
    })
}
fn city<T: Default>(op: impl FnOnce(&mut Stream) -> T) -> T {
    CITY.with(|c| c.borrow_mut().as_mut().map(op).unwrap_or_default())
}

#[no_mangle]
pub extern "C" fn city_prepare(
    total: f64,
    length: usize,
    near: f32,
    far: f32,
    lookahead: f32,
    cells: usize,
    meshes: usize,
    layers: usize,
    geometry_bytes: usize,
    texture_bytes: usize,
    instances: usize,
    proxies: usize,
    pending: usize,
    staging_bytes: usize,
) -> u32 {
    NEXT.with(|slot| {
        *slot.borrow_mut() = None;
        let budget = Budget {
            near,
            far,
            lookahead,
            cells,
            meshes,
            layers,
            geometry_bytes,
            texture_bytes,
            instances,
            proxies,
            pending,
            staging_bytes,
        };
        let Some((stream, level)) = read(length, |data| {
            let (header, bytes) = data.split_at_checked(32)?;
            let dir = Range::directory(header, total as u64).ok()?;
            Stream::open(dir, bytes, budget).ok()
        }) else {
            return 0;
        };
        let [side, layers] = stream.texture_shape();
        buffer(|b| *b = vec![side as f32, layers as f32]);
        *slot.borrow_mut() = Some((stream, level));
        1
    })
}
#[no_mangle]
pub extern "C" fn city_discard() {
    NEXT.with(|slot| *slot.borrow_mut() = None);
}
#[no_mangle]
pub extern "C" fn city_commit() -> u32 {
    let Some((stream, level)) = NEXT.with(|slot| slot.borrow_mut().take()) else {
        return 0;
    };
    install(level);
    CITY.with(|c| *c.borrow_mut() = Some(stream));
    1
}
#[no_mangle]
pub extern "C" fn city_forget(clear: u32) {
    city_discard();
    let mounted = CITY.with(|c| c.borrow_mut().take().is_some());
    if mounted && clear != 0 {
        install(Level::new(crate::terrain::STAGE, 0));
    }
}

#[no_mangle]
pub extern "C" fn city_update(x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32) {
    city(|s| {
        s.update(v(x, y, z), v(dx, dy, dz));
        let released = s.take_releases();
        if !released.is_empty() {
            with(|e| {
                for model in released {
                    e.renderer.visibility.release_city_model(model);
                }
            });
        }
    })
}
#[no_mangle]
pub extern "C" fn city_request(max: usize) -> usize {
    city(|s| {
        let requests = s.requests(max);
        buffer(|b| {
            b.clear();
            for r in &requests {
                b.extend_from_slice(
                    &[
                        r.key as u32,
                        r.ticket,
                        r.range.offset as u32,
                        (r.range.offset >> 32) as u32,
                        r.range.length,
                        r.range.decoded,
                        match r.kind {
                            Kind::Layer => 0,
                            Kind::Mesh => 1,
                            Kind::Placements => 2,
                        },
                    ]
                    .map(f32::from_bits),
                );
            }
        });
        requests.len()
    })
}
#[no_mangle]
pub extern "C" fn city_pending(key: usize, ticket: u32) -> u32 {
    city(|s| u32::from(s.pending(key, ticket)))
}
#[no_mangle]
pub extern "C" fn city_failed(key: usize, ticket: u32) {
    city(|s| {
        s.fail(key, ticket);
    })
}
#[no_mangle]
pub extern "C" fn city_finish(key: usize, ticket: u32, len: usize) -> u32 {
    city(|s| {
        let reply = read(len, |bytes| {
            s.finish(key, ticket, bytes, |upload| match upload {
                Upload::Mesh(slot, mesh) => {
                    with(|e| e.renderer.visibility.custom(CUSTOM + slot, &mesh));
                    true
                }
                // The import reads directly from the live immutable slice. It may
                // not re-enter Wasm or keep its backing memory past this call.
                Upload::Layer(slot, data) => unsafe {
                    city_layer(slot, data.as_ptr(), data.len()) != 0
                },
            })
            .ok()
        });
        match reply {
            Some(true) => 1,
            Some(false) => 0,
            None => {
                s.fail(key, ticket);
                2
            }
        }
    })
}
#[no_mangle]
pub extern "C" fn city_moving(length: usize) -> u32 {
    city(|s| buffer(|b| u32::from(b.get(..length).is_some_and(|v| s.set_moving(v).is_ok()))))
}
#[no_mangle]
pub extern "C" fn city_publish() -> u32 {
    city(|s| {
        with(|e| match e.renderer.visibility.sync_city(s) {
            Ok(true) => {
                e.renderer.invalidate();
                2
            }
            Ok(false) => 1,
            Err(_) => 0,
        })
    })
}
#[no_mangle]
pub extern "C" fn city_table() -> usize {
    city(|s| {
        let Some(data) = s.take_table() else {
            return 0;
        };
        let len = data.len();
        buffer(|b| *b = data);
        len
    })
}
#[no_mangle]
pub extern "C" fn city_coverage() -> usize {
    city(|s| {
        buffer(|b| {
            b.clear();
            b.extend(s.coverage().flatten());
            b.len()
        })
    })
}
#[no_mangle]
pub extern "C" fn city_stats() {
    city(|s| {
        let a = s.stats();
        let [cells, models, layers] = s.counts();
        buffer(|b| {
            b.clear();
            b.extend_from_slice(
                &[
                    cells,
                    models,
                    layers,
                    a.selected,
                    a.detailed,
                    a.visible,
                    a.proxies,
                    a.limited,
                    a.omitted,
                    a.instances,
                    a.meshes,
                    a.layers,
                    a.materials,
                    a.geometry_bytes,
                    a.texture_bytes,
                    a.staging_bytes,
                    a.pending,
                ]
                .map(|x| x as f32),
            );
            for value in [a.evicted, a.canceled, a.faults, a.bytes_read, a.uploaded] {
                b.extend_from_slice(&[
                    f32::from_bits(value as u32),
                    f32::from_bits((value >> 32) as u32),
                ]);
            }
            b.push(a.moving as f32);
        })
    })
}
