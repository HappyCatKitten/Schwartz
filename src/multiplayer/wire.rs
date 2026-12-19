use super::{
    Body, Error, Input, InputBatch, Object, Player, Result, Snapshot, Welcome, MAX_OBJECTS,
    MAX_PLAYERS, REDUNDANCY,
};

const MAGIC: [u8; 4] = *b"SCMP";
pub const VERSION: u8 = 1;
/// Upper bound for a single wire message, including the header.
pub const MAX_PACKET: usize = 1200;
const PLAYER_BYTES: usize = 38;
const OBJECT_BYTES: usize = 30;
const _: () = assert!(28 + MAX_PLAYERS * PLAYER_BYTES + MAX_OBJECTS * OBJECT_BYTES <= MAX_PACKET);

/// Exactly one binary message per transport frame. The nonce correlates an
/// initial hello with its welcome. It provides no authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Hello { nonce: u64 },
    Welcome { nonce: u64, welcome: Welcome },
    Inputs(InputBatch),
    Snapshot(Snapshot),
    Leave { owner: u32 },
    Closed { owner: u32 },
}

impl Packet {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }

    /// Reuse a host-owned transmission buffer. Invalid messages leave it empty.
    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<()> {
        out.clear();
        let kind = match self {
            Self::Hello { nonce } => {
                valid_nonce(*nonce)?;
                1
            }
            Self::Welcome { nonce, welcome } => {
                valid_nonce(*nonce)?;
                welcome.validate()?;
                2
            }
            Self::Inputs(_) => 3,
            Self::Snapshot(world) => {
                world.validate()?;
                4
            }
            Self::Leave { owner } | Self::Closed { owner } => {
                valid_owner(*owner)?;
                if matches!(self, Self::Leave { .. }) {
                    5
                } else {
                    6
                }
            }
        };
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[VERSION, kind]);
        match self {
            Self::Hello { nonce } => out.extend_from_slice(&nonce.to_le_bytes()),
            Self::Welcome { nonce, welcome } => {
                out.extend_from_slice(&nonce.to_le_bytes());
                out.extend_from_slice(&welcome.owner.to_le_bytes());
                write_world(out, &welcome.world);
            }
            Self::Inputs(batch) => {
                out.extend_from_slice(&batch.owner().to_le_bytes());
                out.extend_from_slice(&batch.first_tick().to_le_bytes());
                out.push(batch.inputs().len() as u8);
                for input in batch.inputs() {
                    out.extend_from_slice(&[
                        input.x() as u8,
                        input.z() as u8,
                        u8::from(input.jump()),
                    ]);
                }
            }
            Self::Snapshot(world) => write_world(out, world),
            Self::Leave { owner } | Self::Closed { owner } => {
                out.extend_from_slice(&owner.to_le_bytes());
            }
        }
        Ok(())
    }

    /// Strict little-endian decoder. Counts and lengths are checked before
    /// allocation. This validates data structure, not the sender's authority.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_PACKET {
            return Err(Error::Capacity);
        }
        let mut r = Reader(bytes);
        if r.take()? != MAGIC {
            return Err(Error::Malformed);
        }
        if r.byte()? != VERSION {
            return Err(Error::Version);
        }
        let packet = match r.byte()? {
            1 => Self::Hello {
                nonce: valid_nonce(r.u64()?)?,
            },
            2 => {
                let nonce = valid_nonce(r.u64()?)?;
                let owner = valid_owner(r.u32()?)?;
                let world = r.world()?;
                let welcome = Welcome { owner, world };
                welcome.validate()?;
                Self::Welcome { nonce, welcome }
            }
            3 => {
                let owner = r.u32()?;
                let first = r.u64()?;
                let count = usize::from(r.byte()?);
                if !(1..=REDUNDANCY).contains(&count) || r.0.len() != count * 3 {
                    return Err(Error::Malformed);
                }
                let mut inputs = [Input::default(); REDUNDANCY];
                for command in &mut inputs[..count] {
                    let [x, z, jump] = r.take()?;
                    if jump > 1 {
                        return Err(Error::InvalidInput);
                    }
                    *command = Input::new(x as i8, z as i8, jump != 0)?;
                }
                Self::Inputs(InputBatch::new(owner, first, &inputs[..count])?)
            }
            4 => Self::Snapshot(r.world()?),
            5 => Self::Leave {
                owner: valid_owner(r.u32()?)?,
            },
            6 => Self::Closed {
                owner: valid_owner(r.u32()?)?,
            },
            _ => return Err(Error::Malformed),
        };
        if !r.0.is_empty() {
            return Err(Error::Malformed);
        }
        Ok(packet)
    }
}

fn valid_nonce(nonce: u64) -> Result<u64> {
    (nonce != 0).then_some(nonce).ok_or(Error::InvalidId)
}

fn valid_owner(owner: u32) -> Result<u32> {
    (owner != 0).then_some(owner).ok_or(Error::InvalidId)
}

fn write_body(out: &mut Vec<u8>, body: Body) {
    for p in body.position_mm() {
        out.extend_from_slice(&p.to_le_bytes());
    }
    for speed in body.velocity_per_tick() {
        out.extend_from_slice(&speed.to_le_bytes());
    }
}

fn write_world(out: &mut Vec<u8>, world: &Snapshot) {
    out.reserve(10 + world.players.len() * PLAYER_BYTES + world.objects.len() * OBJECT_BYTES);
    out.extend_from_slice(&world.tick.to_le_bytes());
    out.extend_from_slice(&[world.players.len() as u8, world.objects.len() as u8]);
    for p in &world.players {
        out.extend_from_slice(&p.id.to_le_bytes());
        out.extend_from_slice(&p.acknowledged.to_le_bytes());
        write_body(out, p.body);
        out.extend_from_slice(&p.score.to_le_bytes());
        out.extend_from_slice(&p.epoch.to_le_bytes());
    }
    for o in &world.objects {
        out.extend_from_slice(&o.id.to_le_bytes());
        write_body(out, o.body);
        out.extend_from_slice(&o.value.to_le_bytes());
        out.extend_from_slice(&o.epoch.to_le_bytes());
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = *self.0.first_chunk::<N>().ok_or(Error::Malformed)?;
        self.0 = &self.0[N..];
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn body(&mut self) -> Result<Body> {
        let position = [self.i32()?, self.i32()?, self.i32()?];
        let mut velocity = [0; 3];
        for speed in &mut velocity {
            *speed = i16::from_le_bytes(self.take()?);
        }
        Body::new(position, velocity)
    }
    fn world(&mut self) -> Result<Snapshot> {
        let tick = self.u64()?;
        let np = usize::from(self.byte()?);
        let no = usize::from(self.byte()?);
        if np > MAX_PLAYERS || no > MAX_OBJECTS {
            return Err(Error::Capacity);
        }
        if self.0.len() != np * PLAYER_BYTES + no * OBJECT_BYTES {
            return Err(Error::Malformed);
        }
        let mut players = Vec::with_capacity(np);
        let mut objects = Vec::with_capacity(no);
        for _ in 0..np {
            players.push(Player {
                id: self.u32()?,
                acknowledged: self.u64()?,
                body: self.body()?,
                score: self.i32()?,
                epoch: self.u32()?,
            });
        }
        for _ in 0..no {
            objects.push(Object {
                id: self.u32()?,
                body: self.body()?,
                value: self.i32()?,
                epoch: self.u32()?,
            });
        }
        let world = Snapshot {
            tick,
            players,
            objects,
        };
        world.validate()?;
        Ok(world)
    }
}
