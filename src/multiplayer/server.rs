use super::{
    Body, Error, Ground, Input, InputBatch, Movement, Object, Player, Result, Snapshot, Welcome,
    MAX_LEAD, MAX_OBJECTS, MAX_PLAYERS, SNAPSHOT_INTERVAL, TIMEOUT_TICKS,
};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Receipt {
    pub accepted: usize,
    pub duplicates: usize,
    pub late: usize,
}

struct Peer {
    player: Player,
    last_fresh: u64,
    queue: [Option<Input>; MAX_LEAD],
    held: Input,
    misses: u8,
}

fn slot(tick: u64) -> usize {
    (tick % MAX_LEAD as u64) as usize
}

impl Peer {
    fn command(&mut self, tick: u64) -> Input {
        if let Some(input) = self.queue[slot(tick)].take() {
            self.player.acknowledged = tick;
            self.held = input.held();
            self.misses = 0;
            input
        } else if self.misses < 3 {
            self.misses += 1;
            self.held
        } else {
            Input::default()
        }
    }
}

/// One server represents one session. Host code owns the clock, endpoints,
/// join policy, transport, and distribution of snapshots.
pub struct Server<M = Ground> {
    movement: M,
    tick: u64,
    next_id: u32,
    peers: Vec<Peer>,
    objects: Vec<Object>,
}

impl Server {
    pub fn new() -> Self {
        Self::with_movement(Ground)
    }
}
impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Movement> Server<M> {
    pub fn with_movement(movement: M) -> Self {
        Self {
            movement,
            tick: 0,
            next_id: 1,
            peers: Vec::new(),
            objects: Vec::new(),
        }
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    fn allocate(&mut self) -> Result<u32> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Error::Capacity)?;
        Ok(id)
    }

    fn peer_mut(&mut self, owner: u32) -> Result<&mut Peer> {
        self.peers
            .iter_mut()
            .find(|peer| peer.player.id == owner)
            .ok_or(Error::UnknownId)
    }

    pub fn player(&self, id: u32) -> Option<&Player> {
        self.peers
            .iter()
            .find(|peer| peer.player.id == id)
            .map(|p| &p.player)
    }

    pub fn join(&mut self, spawn: Body) -> Result<Welcome> {
        if self.peers.len() == MAX_PLAYERS {
            return Err(Error::Capacity);
        }
        let id = self.allocate()?;
        self.peers.push(Peer {
            player: Player {
                id,
                body: spawn,
                acknowledged: 0,
                score: 0,
                epoch: 0,
            },
            last_fresh: self.tick,
            queue: [None; MAX_LEAD],
            held: Input::default(),
            misses: 0,
        });
        self.welcome(id)
    }

    /// Resend a welcome on a handshake retry without creating an extra player.
    pub fn welcome(&self, owner: u32) -> Result<Welcome> {
        self.player(owner).ok_or(Error::UnknownId)?;
        Ok(Welcome {
            owner,
            world: self.snapshot(),
        })
    }

    /// Drop all queued commands for this owner. IDs are never recycled.
    pub fn disconnect(&mut self, owner: u32) -> Result<()> {
        let index = self
            .peers
            .iter()
            .position(|p| p.player.id == owner)
            .ok_or(Error::UnknownId)?;
        self.peers.remove(index);
        Ok(())
    }

    /// Accept at most one command for each future tick. Pass the owner already
    /// bound to the sender by the host. Never derive it from the supplied batch.
    /// Conflicts and out-of-window batches cause no partial writes.
    pub fn receive(&mut self, bound_owner: u32, batch: &InputBatch) -> Result<Receipt> {
        if batch.owner() != bound_owner {
            return Err(Error::WrongOwner);
        }
        let now = self.tick;
        let peer = self.peer_mut(bound_owner)?;
        if batch.last_tick().saturating_sub(now) > MAX_LEAD as u64 {
            return Err(Error::TooEarly);
        }
        let mut receipt = Receipt::default();
        for (i, &command) in batch.inputs().iter().enumerate() {
            let tick = batch.first_tick() + i as u64;
            if tick <= now {
                receipt.late += 1;
                continue;
            }
            match peer.queue[slot(tick)] {
                Some(existing) if existing != command => return Err(Error::Conflict),
                Some(_) => receipt.duplicates += 1,
                None => receipt.accepted += 1,
            }
        }
        if receipt.accepted > 0 {
            for (i, &command) in batch.inputs().iter().enumerate() {
                let tick = batch.first_tick() + i as u64;
                if tick > now {
                    peer.queue[slot(tick)] = Some(command);
                }
            }
            peer.last_fresh = now;
        }
        Ok(receipt)
    }

    /// Advance exactly one tick. Remove expired endpoint bindings for every
    /// returned ID before accepting more host messages.
    pub fn step(&mut self) -> Result<Vec<u32>> {
        let tick = self.tick.checked_add(1).ok_or(Error::InvalidTick)?;
        self.tick = tick;
        let mut expired = Vec::new();
        self.peers.retain_mut(|peer| {
            if tick - peer.last_fresh >= TIMEOUT_TICKS {
                expired.push(peer.player.id);
                return false;
            }
            let input = peer.command(tick);
            let player = &mut peer.player;
            player.body = self.movement.step(player.id, tick, player.body, input);
            true
        });
        Ok(expired)
    }

    pub fn snapshot_due(&self) -> bool {
        self.tick != 0 && self.tick.is_multiple_of(SNAPSHOT_INTERVAL)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            tick: self.tick,
            players: self.peers.iter().map(|p| p.player).collect(),
            objects: self.objects.clone(),
        }
    }

    /// Apply a server-side adjustment, e.g. after resolving a contact.
    pub fn correct_player(&mut self, owner: u32, body: Body) -> Result<()> {
        self.peer_mut(owner)?.player.body = body;
        Ok(())
    }

    /// A discontinuous change that must also reset visual smoothing.
    pub fn teleport(&mut self, owner: u32, body: Body) -> Result<()> {
        let peer = self.peer_mut(owner)?;
        peer.player.epoch = peer.player.epoch.checked_add(1).ok_or(Error::Capacity)?;
        peer.player.body = body;
        peer.held = Input::default();
        Ok(())
    }

    pub fn set_score(&mut self, owner: u32, score: i32) -> Result<()> {
        self.peer_mut(owner)?.player.score = score;
        Ok(())
    }

    pub fn spawn_object(&mut self, body: Body, value: i32) -> Result<u32> {
        if self.objects.len() == MAX_OBJECTS {
            return Err(Error::Capacity);
        }
        let id = self.allocate()?;
        self.objects.push(Object {
            id,
            body,
            value,
            epoch: 0,
        });
        Ok(id)
    }

    fn object_mut(&mut self, id: u32) -> Result<&mut Object> {
        self.objects
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or(Error::UnknownId)
    }

    pub fn set_object(&mut self, id: u32, body: Body, value: i32) -> Result<()> {
        let object = self.object_mut(id)?;
        object.body = body;
        object.value = value;
        Ok(())
    }

    pub fn teleport_object(&mut self, id: u32, body: Body) -> Result<()> {
        let object = self.object_mut(id)?;
        object.epoch = object.epoch.checked_add(1).ok_or(Error::Capacity)?;
        object.body = body;
        Ok(())
    }

    pub fn despawn_object(&mut self, id: u32) -> Result<()> {
        let index = self
            .objects
            .iter()
            .position(|o| o.id == id)
            .ok_or(Error::UnknownId)?;
        self.objects.remove(index);
        Ok(())
    }
}
