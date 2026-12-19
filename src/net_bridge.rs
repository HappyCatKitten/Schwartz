//! A browser transport hands the same packets to these endpoints as native
//! Rust. No sockets or rendering context are required by the Wasm module.
use crate::math::{v, V3};
use crate::multiplayer::{
    Body, Client, Error, Input, Packet, Server, Snapshot, MAX_OBJECTS, MAX_PACKET, MAX_PLAYERS,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

enum Endpoint {
    Host(Server),
    Peer(Client),
}
#[derive(Default)]
struct Registry {
    serial: u32,
    endpoints: BTreeMap<u32, Endpoint>,
}
const WORDS: usize = 3 + (MAX_OBJECTS + MAX_PLAYERS) * 10;
thread_local! {
    static REGISTRY:RefCell<Registry> = RefCell::default();
    static PACKET:RefCell<Vec<u8>> = RefCell::new(Vec::with_capacity(MAX_PACKET));
    static META:RefCell<[f64;WORDS]> = const { RefCell::new([0.;WORDS]) };
}
#[no_mangle]
pub extern "C" fn net_buffer() -> *mut u8 {
    PACKET.with_borrow_mut(|b| {
        b.resize(MAX_PACKET, 0);
        b.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn net_bytes() -> *const u8 {
    PACKET.with_borrow(|b| b.as_ptr())
}
#[no_mangle]
pub extern "C" fn net_info() -> *const f64 {
    META.with_borrow(|b| b.as_ptr())
}
fn encode(packet: Packet) -> i32 {
    PACKET.with_borrow_mut(|p| packet.encode_into(p).map_or(-1, |_| p.len() as i32))
}
fn decode(len: usize) -> Option<Packet> {
    PACKET.with_borrow(|p| Packet::decode(p.get(..len)?).ok())
}

fn add(endpoint: Endpoint) -> u32 {
    REGISTRY.with_borrow_mut(|r| {
        if r.endpoints.len() >= 128 || r.serial >= i32::MAX as u32 {
            return 0;
        }
        r.serial += 1;
        r.endpoints.insert(r.serial, endpoint);
        r.serial
    })
}
fn host(key: u32, f: impl FnOnce(&mut Server) -> i32) -> i32 {
    REGISTRY.with_borrow_mut(|r| match r.endpoints.get_mut(&key) {
        Some(Endpoint::Host(s)) => f(s),
        _ => -1,
    })
}
fn peer(key: u32, f: impl FnOnce(&mut Client) -> i32) -> i32 {
    REGISTRY.with_borrow_mut(|r| match r.endpoints.get_mut(&key) {
        Some(Endpoint::Peer(c)) => f(c),
        _ => -1,
    })
}

#[no_mangle]
pub extern "C" fn net_host() -> u32 {
    add(Endpoint::Host(Server::new()))
}
#[no_mangle]
pub extern "C" fn net_connect(len: usize, lead: u32) -> u32 {
    let Some(Packet::Welcome { welcome, .. }) = decode(len) else {
        return 0;
    };
    let Ok(lead) = u8::try_from(lead) else {
        return 0;
    };
    let Ok(c) = Client::from_welcome(welcome, lead) else {
        return 0;
    };
    META.with_borrow_mut(|b| b[0] = f64::from(c.owner()));
    add(Endpoint::Peer(c))
}
#[no_mangle]
pub extern "C" fn net_drop(key: u32) {
    REGISTRY.with_borrow_mut(|r| {
        r.endpoints.remove(&key);
    });
}
#[no_mangle]
pub extern "C" fn net_join(key: u32, x: f32, y: f32, z: f32, nonce: u64, owner: u32) -> i32 {
    if nonce == 0 {
        return -1;
    }
    host(key, |s| {
        let welcome = if owner == 0 {
            Body::at(v(x, y, z)).and_then(|b| s.join(b))
        } else {
            s.welcome(owner)
        };
        let Ok(welcome) = welcome else { return -1 };
        META.with_borrow_mut(|b| b[0] = f64::from(welcome.owner));
        encode(Packet::Welcome { nonce, welcome })
    })
}

#[no_mangle]
pub extern "C" fn net_receive(key: u32, bound_owner: u32, len: usize) -> i32 {
    let Some(Packet::Inputs(batch)) = decode(len) else {
        return -1;
    };
    host(key, |s| {
        let Ok(receipt) = s.receive(bound_owner, &batch) else {
            return -1;
        };
        META.with_borrow_mut(|r| {
            r[..3].copy_from_slice(&[
                receipt.accepted as f64,
                receipt.duplicates as f64,
                receipt.late as f64,
            ])
        });
        1
    })
}
#[no_mangle]
pub extern "C" fn net_step(key: u32) -> i32 {
    host(key, |s| {
        let Ok(removed) = s.step() else { return -1 };
        META.with_borrow_mut(|r| {
            for (dst, id) in r.iter_mut().zip(&removed) {
                *dst = f64::from(*id)
            }
        });
        removed.len() as i32
    })
}
#[no_mangle]
pub extern "C" fn net_snapshot(key: u32) -> i32 {
    host(key, |s| encode(Packet::Snapshot(s.snapshot())))
}

#[no_mangle]
pub extern "C" fn net_control(
    key: u32,
    op: u32,
    id: u32,
    x: f32,
    y: f32,
    z: f32,
    value: i32,
) -> i32 {
    host(key, |s| {
        let body = || Body::at(v(x, y, z));
        let result = match op {
            0 => s.disconnect(id),
            1 => body().and_then(|b| s.correct_player(id, b)),
            2 => body().and_then(|b| s.teleport(id, b)),
            3 => s.set_score(id, value),
            4 => {
                let Ok(id) = body().and_then(|b| s.spawn_object(b, value)) else {
                    return -1;
                };
                META.with_borrow_mut(|b| b[0] = f64::from(id));
                return 1;
            }
            5 => body().and_then(|b| s.set_object(id, b, value)),
            6 => body().and_then(|b| s.teleport_object(id, b)),
            7 => s.despawn_object(id),
            _ => return -1,
        };
        result.map_or(-1, |_| 1)
    })
}
#[no_mangle]
pub extern "C" fn net_predict(key: u32, x: f32, z: f32, jump: bool) -> i32 {
    peer(key, |c| {
        match Input::axes(x, z, jump).and_then(|cmd| c.predict(cmd)) {
            Ok(batch) => encode(Packet::Inputs(batch)),
            Err(_) => -1,
        }
    })
}
#[no_mangle]
pub extern "C" fn net_reconcile(key: u32, len: usize) -> i32 {
    let Some(Packet::Snapshot(world)) = decode(len) else {
        return -1;
    };
    peer(key, |c| match c.reconcile(world) {
        Err(Error::Stale) => 0,
        Err(_) => -1,
        Ok(correction) => {
            META.with_borrow_mut(|b| {
                vector(b, correction.error);
                b[3] = correction.replayed as f64;
                b[4] = u8::from(correction.snapped) as f64;
            });
            1
        }
    })
}
fn vector(out: &mut [f64], p: V3) {
    out[..3].copy_from_slice(&p.array().map(f64::from))
}
fn roster(snapshot: &Snapshot, b: &mut [f64]) {
    b[0] = snapshot.tick as f64;
    b[1] = snapshot.players.len() as f64;
    b[2] = snapshot.objects.len() as f64;
    let players = snapshot
        .players
        .iter()
        .map(|p| (p.id, p.body, p.score, p.epoch, p.acknowledged));
    let objects = snapshot
        .objects
        .iter()
        .map(|o| (o.id, o.body, o.value, o.epoch, 0));
    for (row, (id, body, value, epoch, ack)) in b[3..]
        .as_chunks_mut::<10>()
        .0
        .iter_mut()
        .zip(players.chain(objects))
    {
        row[0] = f64::from(id);
        vector(&mut row[1..], body.position());
        vector(&mut row[4..], body.velocity());
        row[7] = f64::from(value);
        row[8] = f64::from(epoch);
        row[9] = ack as f64;
    }
}
#[no_mangle]
pub extern "C" fn net_state(key: u32, full: bool) -> bool {
    REGISTRY.with_borrow(|r| {
        META.with_borrow_mut(|b| {
            match r.endpoints.get(&key) {
                Some(Endpoint::Host(s)) if full => roster(&s.snapshot(), b),
                Some(Endpoint::Peer(c)) if full => roster(c.latest(), b),
                Some(Endpoint::Host(s)) => {
                    b[0] = s.tick() as f64;
                    b[1] = f64::from(u8::from(s.snapshot_due()));
                }
                Some(Endpoint::Peer(c)) => {
                    b[0] = c.predicted_tick() as f64;
                    vector(&mut b[1..], c.position());
                    vector(&mut b[4..], c.predicted_body().position());
                    vector(&mut b[7..], c.predicted_body().velocity());
                }
                None => return false,
            }
            true
        })
    })
}
#[no_mangle]
pub extern "C" fn net_render_tick(key: u32, delay: u8, fraction: f32) -> f64 {
    REGISTRY.with_borrow(|r| match r.endpoints.get(&key) {
        Some(Endpoint::Peer(c)) => c.render_tick(delay, fraction),
        _ => -1.,
    })
}
#[no_mangle]
pub extern "C" fn net_sample(key: u32, object: bool, id: u32, tick: f64) -> i32 {
    peer(key, |c| {
        let p = if object {
            c.sample_object(id, tick)
        } else {
            c.sample_player(id, tick)
        };
        let Some(p) = p else { return 0 };
        META.with_borrow_mut(|b| vector(b, p));
        1
    })
}
