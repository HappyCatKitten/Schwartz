//! Fixed-tick authoritative multiplayer with transport-independent binary messages.
//!
//! The host owns the clock and associates each connection with a player. Route
//! decoded commands through [`Server::receive`] using that trusted association.
//! Use the same [`Movement`] implementation on both ends. See `docs/multiplayer.md`
//! and the `multiplayer` example for a complete two-client UDP loopback.
#![forbid(unsafe_code)]

mod client;
mod movement;
mod server;
mod wire;

pub use client::{Client, Correction};
pub use movement::{Body, Ground, Input, Movement};
pub use server::{Receipt, Server};
pub use wire::{Packet, MAX_PACKET, VERSION};

/// Integrate once per tick, independent of render and packet cadence.
pub const HZ: u64 = 60;
pub const SNAPSHOT_INTERVAL: u64 = 3;
pub const MAX_PLAYERS: usize = 12;
pub const MAX_OBJECTS: usize = 20;
/// Maximum ticks into the future for input scheduling.
pub const MAX_LEAD: usize = 32;
/// Include recent inputs in later datagrams to recover from isolated loss.
pub const REDUNDANCY: usize = 8;
/// Maximum unconfirmed local inputs. More requires a fresh snapshot first.
pub const MAX_PENDING: usize = 128;
/// Idle peers expire after three seconds without a new usable command.
pub const TIMEOUT_TICKS: u64 = HZ * 3;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Malformed,
    Version,
    Capacity,
    InvalidBody,
    InvalidInput,
    InvalidId,
    InvalidTick,
    UnknownId,
    WrongOwner,
    TooEarly,
    Conflict,
    Stale,
    HistoryFull,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "malformed multiplayer packet",
            Self::Version => "unsupported multiplayer protocol version",
            Self::Capacity => "multiplayer capacity exceeded",
            Self::InvalidBody => "invalid body position or velocity",
            Self::InvalidInput => "invalid movement command",
            Self::InvalidId => "invalid or unordered entity identifier",
            Self::InvalidTick => "invalid simulation tick",
            Self::UnknownId => "unknown or disconnected entity",
            Self::WrongOwner => "input does not belong to this connection",
            Self::TooEarly => "input exceeds server scheduling window",
            Self::Conflict => "conflicting commands for the same tick",
            Self::Stale => "snapshot is not newer than the last accepted snapshot",
            Self::HistoryFull => "prediction paused until a fresh snapshot arrives",
        })
    }
}
impl std::error::Error for Error {}

/// Consecutive commands, oldest first. The first is for `first_tick`, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputBatch {
    owner: u32,
    first_tick: u64,
    count: u8,
    commands: [Input; REDUNDANCY],
}

impl InputBatch {
    pub fn new(owner: u32, first_tick: u64, inputs: &[Input]) -> Result<Self> {
        if owner == 0 {
            return Err(Error::InvalidId);
        }
        if !(1..=REDUNDANCY).contains(&inputs.len()) {
            return Err(Error::InvalidInput);
        }
        if first_tick == 0 || first_tick.checked_add(inputs.len() as u64 - 1).is_none() {
            return Err(Error::InvalidTick);
        }
        let mut commands = [Input::default(); REDUNDANCY];
        commands[..inputs.len()].copy_from_slice(inputs);
        Ok(Self {
            owner,
            first_tick,
            count: inputs.len() as u8,
            commands,
        })
    }
    pub fn owner(&self) -> u32 {
        self.owner
    }
    pub fn first_tick(&self) -> u64 {
        self.first_tick
    }
    pub fn inputs(&self) -> &[Input] {
        &self.commands[..self.count as usize]
    }
    pub fn last_tick(&self) -> u64 {
        self.first_tick + (self.count as u64 - 1)
    }
}

/// `acknowledged` is the last tick for which a real command was consumed.
/// The enclosing snapshot tick includes any server-side fallback ticks too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    pub id: u32,
    pub acknowledged: u64,
    pub body: Body,
    pub score: i32,
    /// Changes on teleport. Interpolation never bridges an epoch boundary.
    pub epoch: u32,
}

/// A server-owned non-player entity, such as a moving platform or switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Object {
    pub id: u32,
    pub body: Body,
    pub value: i32,
    pub epoch: u32,
}

/// Full snapshots are self-contained. Losing a packet cannot break a delta chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub tick: u64,
    pub players: Vec<Player>,
    pub objects: Vec<Object>,
}

impl Snapshot {
    pub fn player(&self, id: u32) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }
    pub fn object(&self, id: u32) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }
    pub fn validate(&self) -> Result<()> {
        if self.players.len() > MAX_PLAYERS || self.objects.len() > MAX_OBJECTS {
            return Err(Error::Capacity);
        }
        let mut last = 0;
        for player in &self.players {
            if player.id <= last {
                return Err(Error::InvalidId);
            }
            if player.acknowledged > self.tick {
                return Err(Error::InvalidTick);
            }
            last = player.id;
        }
        last = 0;
        for object in &self.objects {
            if object.id <= last || self.player(object.id).is_some() {
                return Err(Error::InvalidId);
            }
            last = object.id;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome {
    pub owner: u32,
    pub world: Snapshot,
}

impl Welcome {
    fn validate(&self) -> Result<()> {
        self.world.validate()?;
        self.world.player(self.owner).ok_or(Error::UnknownId)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
