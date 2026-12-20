//! Optional continuity policy over the existing range directory. No payload
//! is pinned when a moving actor leaves its original cell.
use super::{state, Candidate, Catalog, Stream, View};
use crate::{
    math::{v, V3},
    scene::{Actor, FIXED, NO_SHADOW},
};
use std::collections::{BTreeMap, BTreeSet};

/// Maximum independent placement records per stream, in addition to the
/// resident payload and proxy budgets. A record retains one decoded actor.
pub const MAX_MOVERS: usize = 256;

/// The representation published by the most recent update.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellLevel {
    Culled,
    Horizon,
    Proxy,
    Fallback,
    Detail,
}

type Key = (u32, u32);
struct Mover {
    actor: Actor,
    world: [f64; 3],
}

#[derive(Clone, Copy)]
struct Rule {
    structural: u32,
    support: u32,
    horizon: f32,
}

#[derive(Default)]
struct Layers {
    // All lists sorted by stable source cell (then local ID for movers).
    bands: Vec<(u32, u32, CellLevel)>,
    support: Vec<(u32, u32, u32)>,
    movers: Vec<Key>,
}
impl Layers {
    fn band(&self, id: u32) -> Option<(u32, CellLevel)> {
        let i = self.bands.binary_search_by_key(&id, |b| b.0).ok()?;
        let (_, count, level) = self.bands[i];
        Some((count, level))
    }
    fn supports(&self, id: u32) -> u32 {
        self.support
            .binary_search_by_key(&id, |s| s.0)
            .map_or(0, |i| self.support[i].2)
    }
}

#[derive(Default)]
pub(super) struct Environment {
    origin: [f64; 3],
    rules: BTreeMap<u32, Rule>,
    moving: BTreeMap<Key, Mover>,
    shown: Layers,
    next: Layers,
}

fn valid(point: [f64; 3]) -> bool {
    point.iter().all(|n| n.abs() <= 1_000_000.)
}
impl Stream {
    /// Partition actor IDs are cell-local. Scope zero belongs to the main scene.
    #[cfg(feature = "tiled_lights")]
    pub(crate) fn scoped_emitters(&self) -> impl Iterator<Item = (u32, &Actor)> {
        [&self.near, &self.far].into_iter().flat_map(|view| {
            view.emitters.iter().map(|&i| {
                let i = i as usize;
                (view.owners[i] + 1, &view.actors[i])
            })
        })
    }

    /// Linked emitters compete with persistent lights in a single bounded
    /// light list. This iterator sees the same post-edit poses as visibility.
    #[cfg(all(feature = "renderer", any(test, not(feature = "tiled_lights"))))]
    pub(crate) fn emitters(&self) -> impl Iterator<Item = &Actor> {
        [&self.near, &self.far]
            .into_iter()
            .flat_map(|view| view.emitters.iter().map(|&i| &view.actors[i as usize]))
    }

    /// Author a hierarchy without duplicating payloads. The first
    /// 'structural' directory proxies form the distant silhouette and must
    /// be suitable for nearby shadows and radiance during reads. The first
    /// 'support' of those must be unique, individually linked surrogates
    /// authored for fixed collision. Remaining structural proxies are ghosts.
    /// Additional proxies supply medium-distance detail. Zero structural
    /// records removes the rule and restores ordinary proxy behaviour.
    pub fn link_cell(
        &mut self,
        cell: u32,
        structural: u32,
        support: u32,
        horizon: f32,
    ) -> Result<(), String> {
        let catalog = self.catalog();
        let info = catalog.cell(cell).ok_or("Unknown partition cell")?;
        if structural > info.proxies
            || support > structural
            || !(0.0..=2_000_000.).contains(&horizon)
        {
            return Err("Invalid partition hierarchy".into());
        }
        let mut linked = BTreeSet::new();
        for proxy in catalog.proxies(cell).take(support as usize) {
            if proxy.id == 0 || !linked.insert(proxy.id) {
                return Err("Expected individually linked support proxies".into());
            }
        }
        if structural == 0 {
            self.environment.rules.remove(&cell);
        } else {
            self.environment.rules.insert(
                cell,
                Rule {
                    structural,
                    support,
                    horizon,
                },
            );
        }
        self.changed(None);
        Ok(())
    }

    pub fn cell_level(&self, cell: u32) -> CellLevel {
        if self.near.cells.binary_search(&cell).is_ok() {
            CellLevel::Detail
        } else if let Some((_, level)) = self.environment.shown.band(cell) {
            level
        } else if self.far.cells.binary_search(&cell).is_ok() {
            CellLevel::Proxy
        } else {
            CellLevel::Culled
        }
    }

    /// Set the world point represented by the local engine origin. Supply
    /// the camera, persistent scene, and gameplay poses in that same frame.
    /// Rebase those poses before the next tick when changing the origin.
    pub fn set_origin(&mut self, world: [f64; 3]) -> Result<(), String> {
        if !valid(world) {
            return Err("Invalid partition origin".into());
        }
        if self.environment.origin != world {
            self.environment.origin = world;
            self.eye = None;
            self.changed(None);
        }
        Ok(())
    }
    pub fn origin(&self) -> [f64; 3] {
        self.environment.origin
    }
    pub fn local_position(&self, world: [f64; 3]) -> V3 {
        self.environment.local(world)
    }

    /// Move a fixed or decorative placement by its original stable key.
    /// First acquisition requires its decoded source. Subsequent placements
    /// remain independent of payload eviction and asynchronous range order.
    /// Save these transient game-owned positions separately from SCSTAT.
    pub fn handoff(&mut self, cell: u32, local: u32, world: [f64; 3]) -> Result<(), String> {
        if !valid(world) || local == 0 {
            return Err("Invalid partition placement".into());
        }
        if let Some(mover) = self.environment.moving.get_mut(&(cell, local)) {
            if mover.world != world {
                mover.world = world;
                self.near.dirty |= self
                    .environment
                    .shown
                    .movers
                    .binary_search(&(cell, local))
                    .is_ok();
                self.dirty = true;
            }
        } else {
            if self.environment.moving.len() >= MAX_MOVERS {
                return Err("Too many moving partition actors".into());
            }
            let actor = *self
                .residents
                .get(&cell)
                .and_then(|records| records.get((local - 1) as usize))
                .ok_or("Expected a resident partition actor")?;
            self.environment
                .moving
                .insert((cell, local), Mover { actor, world });
            self.changed(None);
        }
        Ok(())
    }

    /// Return a placed actor to the authored detail/proxy representation.
    pub fn return_actor(&mut self, cell: u32, local: u32) -> bool {
        if self.environment.moving.remove(&(cell, local)).is_none() {
            return false;
        }
        self.changed(None);
        true
    }

    /// Current signed grid address, including empty cells outside coverage.
    /// Identity is always the original (cell,local), including in actor_cells.
    pub fn actor_grid(&self, cell: u32, local: u32) -> Option<(i32, i32)> {
        let [x, _, z] = self.environment.moving.get(&(cell, local))?.world;
        let size = self.catalog().cell_size as f64;
        Some(((x / size).floor() as i32, (z / size).floor() as i32))
    }
    pub fn actor_position(&self, cell: u32, local: u32) -> Option<[f64; 3]> {
        self.environment.moving.get(&(cell, local)).map(|m| m.world)
    }
}

impl Environment {
    pub(super) fn world_eye(&self, eye: V3) -> V3 {
        v(
            (self.origin[0] + eye.x as f64) as f32,
            0.,
            (self.origin[2] + eye.z as f64) as f32,
        )
    }
    fn local(&self, [x, y, z]: [f64; 3]) -> V3 {
        v(
            (x - self.origin[0]) as f32,
            (y - self.origin[1]) as f32,
            (z - self.origin[2]) as f32,
        )
    }
    #[cfg(feature = "renderer")]
    pub(super) fn linked(&self, cell: u32, local: u32) -> bool {
        self.rules.contains_key(&cell) || self.moving.contains_key(&(cell, local))
    }
    pub(super) fn affects_detail(&self, cell: u32) -> bool {
        self.shown.supports(cell) > 0
            || self
                .moving
                .range((cell, 0)..=(cell, u32::MAX))
                .next()
                .is_some()
    }

    // Reserve whole representations, including promoted support records.
    // If the medium tier does not fit, prefer its complete structural tier.
    pub(super) fn reserve(
        &mut self,
        c: Candidate,
        all: u32,
        left: u32,
        hysteresis: f32,
    ) -> Option<u32> {
        let Some(rule) = self.rules.get(&c.id) else {
            return (all <= left).then_some(all);
        };
        if rule.structural > left {
            return None;
        }
        let retained = self
            .shown
            .band(c.id)
            .is_some_and(|(_, level)| level != CellLevel::Horizon);
        let radius = rule.horizon + if retained { hysteresis } else { 0. };
        let coarse = all > left || !c.near && c.distance2 > radius * radius;
        let count = if coarse { rule.structural } else { all };
        let level = if c.near {
            self.next
                .support
                .push((c.id, rule.support, rule.structural));
            CellLevel::Fallback
        } else if coarse {
            CellLevel::Horizon
        } else {
            CellLevel::Proxy
        };
        self.next.bands.push((c.id, count, level));
        Some(count)
    }

    pub(super) fn finish(&mut self, eye: Option<V3>, far: f32, near: &mut View, proxy: &mut View) {
        if let Some(eye) = eye {
            for (&key, mover) in &self.moving {
                let [x, _, z] = mover.world;
                if (x - eye.x as f64).powi(2) + (z - eye.z as f64).powi(2) <= (far as f64).powi(2) {
                    self.next.movers.push(key);
                }
            }
        }
        self.next.bands.sort_unstable_by_key(|s| s.0);
        self.next.support.sort_unstable();
        let changed = self.next.support != self.shown.support;
        near.dirty |= changed || self.next.movers != self.shown.movers;
        proxy.dirty |= changed || self.next.bands != self.shown.bands;
        std::mem::swap(&mut self.next, &mut self.shown);
        self.next.bands.clear();
        self.next.support.clear();
        self.next.movers.clear();
    }

    pub(super) fn range(&self, cell: u32) -> (usize, usize) {
        (
            self.shown.supports(cell) as usize,
            self.shown
                .band(cell)
                .map_or(usize::MAX, |(count, _)| count as usize),
        )
    }
    pub(super) fn place(&self, cell: u32, actor: &mut Actor) -> bool {
        if self.moving.contains_key(&(cell, actor.id)) {
            return false;
        }
        if self.origin != [0.; 3] {
            actor.pos = self.local([actor.pos.x as f64, actor.pos.y as f64, actor.pos.z as f64]);
        }
        true
    }
    pub(super) fn append(&self, near: &mut View, catalog: &Catalog, edits: &state::Changes) {
        let start = near.actors.len();
        near.supports = 0;
        for &(id, support, structural) in &self.shown.support {
            for (i, mut a) in catalog.proxies(id).take(structural as usize).enumerate() {
                if self.place(id, &mut a) {
                    let fixed = i < support as usize;
                    if fixed {
                        a.body = FIXED;
                    }
                    a.flags &= !NO_SHADOW;
                    if near.add(id, a, edits) && fixed {
                        near.supports += 1;
                    }
                }
            }
        }
        near.promoted = (near.actors.len() - start) as u32;
        let start = near.actors.len();
        for &key in &self.shown.movers {
            let mover = &self.moving[&key];
            let mut a = mover.actor;
            a.pos = self.local(mover.world);
            near.add(key.0, a, edits);
        }
        near.movers = (near.actors.len() - start) as u32;
    }
}

#[cfg(test)]
mod tests;
