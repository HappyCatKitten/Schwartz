//! All bytes are little-endian. Fixed-size records are sliced only after
//! checking counts and lengths at the boundary of the containing section.
use super::*;
use crate::{
    math::{v, V3},
    scene::{kind, Actor, Surface, FIXED, GHOST, HIDDEN, LOCKED, NO_SHADOW, STILL},
};

pub(super) fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
pub(super) fn scalar(data: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(data, at))
}
pub(super) fn vec3(data: &[u8], at: usize) -> V3 {
    v(scalar(data, at), scalar(data, at + 4), scalar(data, at + 8))
}
pub(super) fn put(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
pub(super) fn put_vec3(data: &mut [u8], at: usize, value: V3) {
    for (i, c) in value.array().iter().enumerate() {
        put(data, at + 4 * i, c.to_bits());
    }
}

// CRC-32 catches damaged ranges and accidental mixing of packs. Treat external
// data as untrusted even with a matching checksum and validate every record.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut j = 0;
        while j < 8 {
            x = if x & 1 != 0 {
                (x >> 1) ^ 0xedb88320
            } else {
                x >> 1
            };
            j += 1;
        }
        table[i] = x;
        i += 1;
    }
    table
};
pub(super) fn extend(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc = (crc >> 8) ^ CRC_TABLE[((crc as u8) ^ b) as usize];
    }
    !crc
}
pub(super) fn checksum(bytes: &[u8]) -> u32 {
    extend(0, bytes)
}
pub(super) fn excluding(bytes: &[u8], at: usize) -> u32 {
    extend(checksum(&bytes[..at]), &bytes[at + 4..])
}
pub(super) fn check_material(m: Surface) -> Result<(), String> {
    if !m.color.finite()
        || m.color.min_component() < 0.
        || m.color.max_component() > 2.
        || !(0.025..=1.).contains(&m.rough)
        || !(0.0..=1.).contains(&m.metal)
        || !(0.0..=250.).contains(&m.glow)
        || !(crate::scene::finish::MIN_TEXTURE..=6).contains(&m.texture)
    {
        return Err("Invalid partition material".into());
    }
    Ok(())
}
pub(super) fn check_actor(a: &Actor) -> Result<(), String> {
    if a.id > MAX_DETAILS as u32
        || !(a.kind <= kind::BARREL || (kind::CUSTOM..kind::CUSTOM + 256).contains(&a.kind))
        || matches!(a.kind, kind::SPAWN | kind::POINT)
        || a.flags & !(HIDDEN | NO_SHADOW | LOCKED) != 0
        || a.shape > 2
        || !matches!(a.body, GHOST | FIXED)
        || a.action != STILL
        || a.link != 0
    {
        return Err("Partition records require static, unlinked scenery".into());
    }
    if !a.pos.finite()
        || a.pos.abs().max_component() > 1_000_000.
        || !a.rot.finite()
        || a.rot.abs().max_component() > 36000.
        || !a.size.finite()
        || a.size.min_component() < 0.005
        || a.size.max_component() > 1000.
        || !(0.05..=500.).contains(&a.range)
        || !(0.0..=2.).contains(&a.friction)
        || !(0.0..=1.).contains(&a.bounce)
    {
        return Err("Nonfinite or out-of-range partition actor transform or property".into());
    }
    check_material(a.mat)
}
pub(super) fn encode_actor(a: &Actor, out: &mut [u8]) {
    debug_assert_eq!(out.len(), ACTOR_BYTES);
    put(out, 0, a.id | (a.kind << 16));
    out[4] = a.flags as u8;
    out[5] = a.body as u8;
    out[6] = a.shape as u8;
    out[7] = a.mat.texture as i8 as u8;
    put_vec3(out, 8, a.pos);
    put_vec3(out, 20, a.rot);
    put_vec3(out, 32, a.size);
    put_vec3(out, 44, a.mat.color);
    for (i, value) in [
        a.mat.rough,
        a.mat.metal,
        a.mat.glow,
        a.range,
        a.friction,
        a.bounce,
    ]
    .iter()
    .enumerate()
    {
        put(out, 56 + 4 * i, value.to_bits())
    }
    put(out, 80, a.group);
}
pub(super) fn decode_actor(bytes: &[u8]) -> Result<Actor, String> {
    debug_assert_eq!(bytes.len(), ACTOR_BYTES);
    let mix = u32_at(bytes, 0);
    let mut a = Actor::new(mix >> 16, vec3(bytes, 8));
    a.id = mix & 65535;
    a.flags = bytes[4] as u32;
    a.body = bytes[5] as u32;
    a.shape = bytes[6] as u32;
    a.action = STILL;
    a.rot = vec3(bytes, 20);
    a.size = vec3(bytes, 32);
    a.mat = Surface {
        texture: bytes[7] as i8 as i32,
        color: vec3(bytes, 44),
        rough: scalar(bytes, 56),
        metal: scalar(bytes, 60),
        glow: scalar(bytes, 64),
    };
    a.range = scalar(bytes, 68);
    a.friction = scalar(bytes, 72);
    a.bounce = scalar(bytes, 76);
    a.group = u32_at(bytes, 80);
    check_actor(&a)?;
    Ok(a)
}
