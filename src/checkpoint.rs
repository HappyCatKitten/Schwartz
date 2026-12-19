//! Versioned checkpoints for the built-in runtime on native and WebAssembly.
//! The caller owns storage. A failed restore leaves the previous session and
//! all region overrides intact. See docs/checkpoint.md.
use crate::{
    partition::Stream,
    runtime::Game,
    scene::{field, Scatter, Scene, MAX_ACTORS},
};
pub(crate) mod codec;
use codec::{checksum, require, Reader, Tag, Writer};
#[cfg(test)]
mod tests;

/// Upper bound for an entire checkpoint, including user and partition data.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Upper bound for caller-defined inventory, quests or other game-specific data.
pub const MAX_USER_BYTES: usize = 1024 * 1024;

const MAGIC: &[u8; 8] = b"SCSAVE\0\x01";
const HEADER: usize = 48;

pub struct Restored {
    pub game: Game,
    pub user: Vec<u8>,
}

fn identity(scene: &Scene) -> Result<u64, String> {
    require(
        scene.actors.len() <= MAX_ACTORS,
        "scene exceeds actor limit",
    )?;
    let mut tag = Tag::default();
    tag.word(scene.preset.unwrap_or(u32::MAX));
    tag.word(scene.ground.kind);
    tag.word(scene.ground.seed);
    tag.word(u32::from(scene.ground.is_flat()));
    #[cfg(any(feature = "terrain", feature = "levels"))]
    for s in &scene.ground.strokes {
        tag.word(s.operation);
        for n in [s.x, s.z, s.radius, s.amount, s.target] {
            tag.scalar(n);
        }
    }
    // A spectator can move the editor camera or change exposure while the
    // authoritative player and simulation recipe remain exactly the same.
    for i in [
        field::WATER,
        field::WATER_ON,
        field::WALK,
        field::JUMP,
        field::GRAVITY,
        field::FLY,
    ] {
        require(scene.settings[i].is_finite(), "invalid scene settings")?;
        tag.scalar(scene.settings[i]);
    }
    tag.word(scene.actors.len() as u32);
    for a in &scene.actors {
        for n in a.encode() {
            require(n.is_finite(), "invalid scene actor")?;
            tag.scalar(n);
        }
        tag.vec(a.axis);
    }
    Ok(tag.0)
}

fn view_tag(stream: &Stream) -> u64 {
    let mut tag = Tag::default();
    for a in stream.actors() {
        tag.word(a.kind);
        tag.word(a.shape);
        tag.word(a.body);
        tag.vec(a.pos);
        tag.vec(a.rot);
        tag.vec(a.size);
        tag.scalar(a.friction);
        tag.scalar(a.bounce);
    }
    tag.0
}

/// Save one frame boundary. Supply the currently mounted stream, even if it
/// has no resident cells. User bytes are opaque and included in the checksum.
pub fn save(
    scene: &Scene,
    game: &Game,
    stream: Option<&Stream>,
    user: &[u8],
) -> Result<Vec<u8>, String> {
    require(
        user.len() <= MAX_USER_BYTES,
        "checkpoint user data exceeds 1 MiB",
    )?;
    require(
        stream.is_some() || !game.physics.partition_active(),
        "supply the mounted partition when saving",
    )?;
    let mut out = Writer::default();
    out.0.extend_from_slice(MAGIC);
    out.word(0);
    out.word(0);
    out.tag(identity(scene)?);
    out.word(0);
    out.word(0);
    out.word(user.len() as u32);
    out.word(0);
    out.tag(stream.map_or(0, view_tag));
    debug_assert_eq!(out.0.len(), HEADER);
    game.write_game(&mut out, scene)?;
    #[cfg(feature = "constraints")]
    if game.physics.write_systems(&mut out)? {
        out.0[36..40].copy_from_slice(&1u32.to_le_bytes());
    }
    let game_bytes = out.0.len() - HEADER;
    let region = stream.map_or_else(Vec::new, Stream::save_state);
    let len = out.0.len() + region.len() + user.len();
    require(len <= MAX_BYTES, "checkpoint exceeds 32 MiB")?;
    let bytes = &mut out.0;
    bytes[8..12].copy_from_slice(&(len as u32).to_le_bytes());
    bytes[24..28].copy_from_slice(&(game_bytes as u32).to_le_bytes());
    bytes[28..32].copy_from_slice(&(region.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&region);
    bytes.extend_from_slice(user);
    let crc = checksum(bytes);
    bytes[12..16].copy_from_slice(&crc.to_le_bytes());
    Ok(out.0)
}

/// Restore into a newly built game. Supply the original world recipe and
/// landscape collision cover. The previous game can stay live until success.
/// A mounted stream advances once at the restored camera on success.
pub fn restore(
    scene: &Scene,
    cover: &[Scatter],
    stream: Option<&mut Stream>,
    bytes: &[u8],
) -> Result<Restored, String> {
    require(
        (HEADER..=MAX_BYTES).contains(&bytes.len()),
        "invalid checkpoint size",
    )?;
    let mut data = Reader(bytes);
    require(data.take(8)? == MAGIC, "unknown checkpoint version")?;
    require(
        data.word()? as usize == bytes.len() && data.word()? == checksum(bytes),
        "checkpoint length or checksum mismatch",
    )?;
    require(
        data.tag()? == identity(scene)?,
        "checkpoint belongs to another scene",
    )?;
    let game_len = data.count(MAX_BYTES)?;
    let region_len = data.count(MAX_BYTES)?;
    let user_len = data.count(MAX_USER_BYTES)?;
    let flags = data.word()?;
    require(
        flags == 0 || (flags == 1 && cfg!(feature = "constraints")),
        "unsupported checkpoint flags or missing constraints",
    )?;
    let old_view = data.tag()?;
    require(
        stream.is_some() == (region_len != 0) && (stream.is_some() || old_view == 0),
        "checkpoint partition mount differs",
    )?;
    let mut state = Reader(data.take(game_len)?);
    let region = data.take(region_len)?;
    let user = data.take(user_len)?;
    data.end()?;

    let (mut game, support) = Game::read_game(&mut state, scene, cover)?;
    #[cfg(feature = "constraints")]
    let wheels = if flags == 1 {
        game.physics.read_systems(&mut state, stream.is_some())?
    } else {
        Vec::new()
    };
    state.end()?;
    require(
        support.is_none() || stream.is_some(),
        "missing streamed player support",
    )?;
    let user = user.to_vec();

    if let Some(stream) = stream {
        // This is the only externally observable commit. Stream::restore_state
        // validates every key, flag and material before replacing its map.
        stream.restore_state(region)?;
        stream.update(game.camera().pos);
        let same = old_view == view_tag(stream);
        let sleeps: Vec<_> = game
            .physics
            .moving
            .iter()
            .map(|&i| game.physics.bodies[i].sleep)
            .collect();
        game.sync_partition(stream);
        #[cfg(feature = "constraints")]
        game.physics.resolve_wheels(wheels);
        // Keep exact sleeping state when contact surfaces match. Otherwise
        // wake enabled objects so a removed floor cannot leave floating props.
        for (&idx, ticks) in game.physics.moving.iter().zip(sleeps) {
            let b = &mut game.physics.bodies[idx];
            b.sleep = if same || !b.enabled { ticks } else { 0 };
        }
        if let Some(tag) = support {
            game.player.support = game
                .physics
                .partition_bodies()
                .find(|&i| game.physics.bodies[i].support_tag() == tag);
        }
    }
    Ok(Restored { game, user })
}
