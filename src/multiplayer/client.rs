use super::{
    Body, Error, Ground, Input, InputBatch, Movement, Result, Snapshot, Welcome, HZ, MAX_LEAD,
    MAX_PENDING, REDUNDANCY, SNAPSHOT_INTERVAL,
};
use crate::math::{V3, ZERO};
use std::collections::VecDeque;

const HISTORY: usize = 32;

/// Change at the predicted tick after replaying outstanding inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    /// Corrected simulation position minus the previous simulation position, in metres.
    pub error: V3,
    pub replayed: usize,
    /// True for teleports, large accumulated errors, or a discontinuous clock.
    pub snapped: bool,
}

/// Local input prediction and presentation history. Supply only snapshots from
/// the authority for this connection. The host chooses how often to render.
pub struct Client<M = Ground> {
    movement: M,
    owner: u32,
    lead: u8,
    predicted: Body,
    offset: V3,
    // These are always consecutive, starting at latest.tick + 1.
    pending: VecDeque<Input>,
    history: VecDeque<Snapshot>,
}

impl Client {
    /// Seed the input lead with neutral commands. This gives a datagram time
    /// to reach the server before its target tick without adding local lag.
    pub fn from_welcome(welcome: Welcome, lead: u8) -> Result<Self> {
        Self::with_movement(welcome, lead, Ground)
    }
}

impl<M: Movement> Client<M> {
    pub fn with_movement(welcome: Welcome, lead: u8, movement: M) -> Result<Self> {
        welcome.validate()?;
        if usize::from(lead) >= MAX_LEAD {
            return Err(Error::TooEarly);
        }
        let tick = welcome.world.tick;
        tick.checked_add(u64::from(lead))
            .ok_or(Error::InvalidTick)?;
        let predicted = welcome
            .world
            .player(welcome.owner)
            .ok_or(Error::UnknownId)?
            .body;
        let mut client = Self {
            movement,
            owner: welcome.owner,
            lead,
            predicted,
            offset: ZERO,
            pending: VecDeque::with_capacity(MAX_PENDING),
            history: VecDeque::with_capacity(HISTORY),
        };
        client.history.push_back(welcome.world);
        for i in 1..=u64::from(lead) {
            client.advance(tick + i, Input::default());
        }
        Ok(client)
    }

    pub fn owner(&self) -> u32 {
        self.owner
    }

    /// The latest *authoritative* state. Use [`Self::position`] to display the owner.
    pub fn latest(&self) -> &Snapshot {
        self.history
            .back()
            .expect("a client always retains its welcome or a newer snapshot")
    }

    pub fn predicted_tick(&self) -> u64 {
        self.latest().tick + self.pending.len() as u64
    }

    pub fn predicted_body(&self) -> Body {
        self.predicted
    }

    /// Local presentation blends small corrections. Never feed this back into simulation.
    pub fn position(&self) -> V3 {
        self.predicted.position() + self.offset
    }

    fn advance(&mut self, tick: u64, command: Input) {
        self.predicted = self
            .movement
            .step(self.owner, tick, self.predicted, command);
        self.pending.push_back(command);
    }

    /// Run once per simulation tick and forward the returned batch to the host.
    /// A full history pauses prediction until [`Self::reconcile`] makes room.
    pub fn predict(&mut self, command: Input) -> Result<InputBatch> {
        if self.pending.len() >= MAX_PENDING {
            return Err(Error::HistoryFull);
        }
        let tick = self
            .predicted_tick()
            .checked_add(1)
            .ok_or(Error::InvalidTick)?;
        self.advance(tick, command);
        self.offset *= 0.7;
        if self.offset.len2() < 1e-8 {
            self.offset = ZERO;
        }
        let n = self.pending.len().min(REDUNDANCY);
        let mut commands = [Input::default(); REDUNDANCY];
        for (i, dst) in commands[..n].iter_mut().enumerate() {
            *dst = self.pending[self.pending.len() - n + i];
        }
        InputBatch::new(self.owner, tick - (n as u64 - 1), &commands[..n])
    }

    /// Rewind to an authoritative state and replay all still-future inputs.
    /// The server has already integrated every tick through `world.tick`, even
    /// when a lost command forced it to fall back and its ACK is older.
    pub fn reconcile(&mut self, world: Snapshot) -> Result<Correction> {
        world.validate()?;
        if world.tick <= self.latest().tick {
            return Err(Error::Stale);
        }
        let local = *world.player(self.owner).ok_or(Error::UnknownId)?;
        let prev = self.latest().player(self.owner).ok_or(Error::UnknownId)?;
        if local.acknowledged < prev.acknowledged || local.epoch < prev.epoch {
            return Err(Error::InvalidTick);
        }
        let target = world
            .tick
            .checked_add(u64::from(self.lead))
            .ok_or(Error::InvalidTick)?;
        let jump = prev.epoch != local.epoch || world.tick > self.predicted_tick();
        let before = self.predicted;
        let consumed = (world.tick - self.latest().tick).min(self.pending.len() as u64);
        self.pending.drain(..consumed as usize);
        self.predicted = local.body;
        for (i, &command) in self.pending.iter().enumerate() {
            self.predicted = self.movement.step(
                self.owner,
                world.tick + 1 + i as u64,
                self.predicted,
                command,
            );
        }
        let replayed = self.pending.len();
        for tick in (world.tick + replayed as u64)..target {
            self.advance(tick + 1, Input::default());
        }
        let error = self.predicted.position() - before.position();
        self.offset -= error;
        let snapped = jump || self.offset.len2() > 4.;
        if snapped {
            self.offset = ZERO;
        }
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(world);
        Ok(Correction {
            error,
            replayed,
            snapped,
        })
    }

    /// Suggested remote sample time. `fraction` is the fractional part of a
    /// simulation tick at display time. Use 6–12 ticks of playout delay on a LAN.
    pub fn render_tick(&self, delay: u8, fraction: f32) -> f64 {
        let base = self.predicted_tick() as f64 - f64::from(self.lead) - f64::from(delay);
        let oldest = self.history[0].tick;
        let fraction = if fraction.is_finite() {
            f64::from(fraction.clamp(0., 1.))
        } else {
            0.
        };
        (base + fraction).max(oldest as f64)
    }

    /// Interpolated remote player position in metres. Membership changes and
    /// teleports cut at their snapshot tick. Missing history returns `None`.
    pub fn sample_player(&self, id: u32, tick: f64) -> Option<V3> {
        self.sample(tick, |s| s.player(id).map(|p| (p.body, p.epoch)))
    }

    pub fn sample_object(&self, id: u32, tick: f64) -> Option<V3> {
        self.sample(tick, |s| s.object(id).map(|o| (o.body, o.epoch)))
    }

    fn sample(&self, tick: f64, get: impl Fn(&Snapshot) -> Option<(Body, u32)>) -> Option<V3> {
        if !tick.is_finite() {
            return None;
        }
        let index = self.history.partition_point(|s| s.tick as f64 <= tick);
        let a = self.history.get(index.checked_sub(1)?)?;
        let (body, epoch) = get(a)?;
        let start = body.position();
        let elapsed = tick - a.tick as f64;
        if let Some(b) = self.history.get(index) {
            if let Some((end, next_epoch)) = get(b) {
                if epoch == next_epoch {
                    let t = (elapsed / (b.tick - a.tick) as f64) as f32;
                    return Some(start.lerp(end.position(), t));
                }
            }
            return Some(start);
        }
        // Extrapolate at most one snapshot interval, then hold during loss.
        let dt = elapsed.min(SNAPSHOT_INTERVAL as f64) as f32 / HZ as f32;
        Some(start + body.velocity() * dt)
    }
}
