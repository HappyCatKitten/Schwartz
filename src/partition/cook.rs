//! Offline packer shared by command-line tools and procedural games.
use super::{bounds::*, codec::*, *};
use crate::scene::{kind, Actor, GHOST, NO_SHADOW};

/// Signed logical grid address and the two levels of detail for a region.
/// Positions are absolute metres. Buildings may span adjacent grid squares.
#[derive(Clone, Debug)]
pub struct Cell {
    pub x: i32,
    pub z: i32,
    pub actors: Vec<Actor>,
    pub proxies: Vec<Actor>,
}
impl Cell {
    pub fn new(x: i32, z: i32) -> Self {
        Self {
            x,
            z,
            actors: vec![],
            proxies: vec![],
        }
    }
    /// Assign a stable local ID, one plus the insertion index.
    pub fn push(&mut self, mut actor: Actor) -> Result<u32, String> {
        let id = self.actors.len() as u32 + 1;
        if id as usize > MAX_DETAILS {
            return Err("Too many actors in partition cell".into());
        }
        if actor.id != 0 && actor.id != id {
            return Err("Expected zero or next local actor ID".into());
        }
        actor.id = id;
        check_actor(&actor)?;
        self.actors.push(actor);
        Ok(id)
    }
    /// Zero means an aggregate. A positive ID inherits that local actor's
    /// sparse visibility and material overrides while the cell is unloaded.
    pub fn proxy(&mut self, mut actor: Actor) -> Result<(), String> {
        if self.proxies.len() >= MAX_CELL_PROXIES {
            return Err("Too many proxies in partition cell".into());
        }
        actor.flags |= NO_SHADOW;
        actor.body = GHOST;
        check_actor(&actor)?;
        self.proxies.push(actor);
        Ok(())
    }
}
/// Cook ordinary built-in actor kinds into one region pack.
pub fn cook(cell_size: f32, cells: &[Cell]) -> Result<Vec<u8>, String> {
    encode(cell_size, cells, |_| {
        Err("Custom meshes require cook_with_level".into())
    })
}

/// Reference meshes registered in a shared level by slot. Geometry remains
/// in that level and never needs to be duplicated in individual cells.
#[cfg(feature = "levels")]
pub fn cook_with_level(
    cell_size: f32,
    cells: &[Cell],
    level: &crate::level::Level,
) -> Result<Vec<u8>, String> {
    encode(cell_size, cells, |slot| MeshInfo::of(slot, level))
}

fn encode(
    cell_size: f32,
    cells: &[Cell],
    lookup: impl Fn(u32) -> Result<MeshInfo, String>,
) -> Result<Vec<u8>, String> {
    if cells.is_empty() || cells.len() > MAX_CELLS || !(1.0..=8192.).contains(&cell_size) {
        return Err("Invalid partition cell count or pitch".into());
    }
    let mut order: Vec<&Cell> = cells.iter().collect();
    order.sort_unstable_by_key(|c| (c.z, c.x));
    if order
        .windows(2)
        .any(|p| (p[0].x, p[0].z) == (p[1].x, p[1].z))
    {
        return Err("Duplicate partition grid address".into());
    }
    let mut custom = [false; 256];
    let mut primitives = 0u32;
    let (mut nactors, mut nproxies) = (0usize, 0usize);
    for c in &order {
        if !(1..=MAX_DETAILS).contains(&c.actors.len())
            || !(1..=MAX_CELL_PROXIES).contains(&c.proxies.len())
        {
            return Err("Each partition cell needs 1–4096 details and 1–256 proxies".into());
        }
        nactors += c.actors.len();
        nproxies += c.proxies.len();
        if nproxies > MAX_PROXIES {
            return Err("Partition proxy directory too large".into());
        }
        for (i, a) in c.actors.iter().enumerate() {
            if a.id != 0 && a.id != i as u32 + 1 {
                return Err("Nonsequential partition actor ID".into());
            }
        }
        for a in c.actors.iter().chain(&c.proxies) {
            check_actor(a)?;
            if a.id as usize > c.actors.len() {
                return Err("Partition proxy refers to missing local actor".into());
            }
            if a.kind >= kind::CUSTOM {
                custom[(a.kind - kind::CUSTOM) as usize] = true
            } else {
                primitives |= 1 << a.kind;
            }
        }
    }
    let meshes = custom
        .iter()
        .enumerate()
        .filter(|(_, used)| **used)
        .map(|(slot, _)| lookup(slot as u32))
        .collect::<Result<Vec<_>, String>>()?;
    let records = HEADER_BYTES + meshes.len() * MESH_BYTES;
    let proxy_base = records + cells.len() * CELL_BYTES;
    let directory = proxy_base + nproxies * ACTOR_BYTES;
    let length = directory as u64 + nactors as u64 * ACTOR_BYTES as u64;
    if length > MAX_FILE {
        return Err("Partition exceeds 2 GiB file limit".into());
    }
    let mut out = vec![0; length as usize];
    out[..8].copy_from_slice(MAGIC);
    put(&mut out, 52, primitives);
    for (i, n) in [
        directory as u32,
        length as u32,
        cells.len() as u32,
        cell_size.to_bits(),
        nproxies as u32,
        nactors as u32,
        meshes.len() as u32,
        ACTOR_BYTES as u32,
        CELL_BYTES as u32,
        MESH_BYTES as u32,
    ]
    .iter()
    .enumerate()
    {
        put(&mut out, 8 + 4 * i, *n);
    }
    for (m, chunk) in meshes
        .iter()
        .zip(out[HEADER_BYTES..records].as_chunks_mut::<MESH_BYTES>().0)
    {
        put(chunk, 0, m.slot);
        put_vec3(chunk, 4, m.center);
        put_vec3(chunk, 16, m.half);
        put(chunk, 28, m.tag);
    }
    let (mut proxy, mut payload) = (0usize, directory);
    for (i, c) in order.into_iter().enumerate() {
        let mut bounds = Bounds::empty();
        let start = payload;
        for (j, source) in c.actors.iter().enumerate() {
            let mut a = *source;
            a.id = j as u32 + 1;
            bounds.add(Bounds::actor(&a, &meshes)?);
            encode_actor(&a, &mut out[payload..payload + ACTOR_BYTES]);
            payload += ACTOR_BYTES;
        }
        let first = proxy;
        for source in &c.proxies {
            let mut p = *source;
            p.body = GHOST;
            p.flags |= NO_SHADOW;
            bounds.add(Bounds::actor(&p, &meshes)?);
            let at = proxy_base + proxy * ACTOR_BYTES;
            encode_actor(&p, &mut out[at..at + ACTOR_BYTES]);
            proxy += 1;
        }
        let crc = checksum(&out[start..payload]);
        let at = records + i * CELL_BYTES;
        let record = &mut out[at..at + CELL_BYTES];
        put(record, 0, c.x as u32);
        put(record, 4, c.z as u32);
        put_vec3(record, 8, bounds.min);
        put_vec3(record, 20, bounds.max);
        put(record, 32, start as u32);
        put(record, 36, (payload - start) as u32);
        put(record, 40, c.actors.len() as u32);
        put(record, 44, first as u32);
        put(record, 48, c.proxies.len() as u32);
        put(record, 52, crc);
    }
    let crc = excluding(&out[..directory], CHECKSUM);
    put(&mut out, CHECKSUM, crc);
    Ok(out)
}
