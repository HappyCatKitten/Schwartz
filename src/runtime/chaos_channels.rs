//! Authored object channels, one-way query masks and disabled body pairs.
//! Each channel mask crosses the f32 transfer buffer as four exact u16s.
use super::{chaos::index, Game};
use crate::{
    math::{Quat, V3},
    physics::{Body, MotionProfile, Physics, Shape, STATIC},
};
use std::collections::{BTreeSet, VecDeque};

const WORLD_STATIC: u8 = 0;
pub(crate) const WORLD_DYNAMIC: u8 = 1;
pub(crate) const PAWN: u8 = 2;
pub(crate) const VISIBILITY: u8 = 3;
pub(crate) const PHYSICS_BODY: u8 = 5;
const VEHICLE: u8 = 6;
const QUERY: u8 = 1;
const SIMULATION: u8 = 2;
const EVENTS: u8 = 4;
const IGNORE: u8 = 0;
const OVERLAP: u8 = 1;
const BLOCK: u8 = 2;

#[derive(Clone, Copy)]
struct Filter {
    object: u8,
    flags: u8,
    blocks: u64,
    overlaps: u64,
}

impl Filter {
    fn response(self, channel: u8) -> u8 {
        if channel >= 64 {
            return IGNORE;
        }
        let bit = 1u64 << channel;
        if self.blocks & bit != 0 {
            BLOCK
        } else if self.overlaps & bit != 0 {
            OVERLAP
        } else {
            IGNORE
        }
    }
}

#[derive(Default)]
pub(crate) struct Channels {
    filters: Vec<Option<Filter>>,
    disabled: BTreeSet<(usize, usize)>,
    overlaps: Overlaps,
}

fn pair(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn mask(values: &[f32]) -> Result<u64, String> {
    let mut result = 0;
    for (i, &word) in values.iter().enumerate() {
        let word = u16::try_from(index(word)?).map_err(|_| "invalid channel mask")?;
        result |= u64::from(word) << (i * 16);
    }
    Ok(result)
}

impl Channels {
    fn filter(&self, id: usize, body: &Body) -> Filter {
        self.filters.get(id).copied().flatten().unwrap_or(Filter {
            object: if body.dynamic() {
                PHYSICS_BODY
            } else {
                WORLD_STATIC
            },
            flags: QUERY | SIMULATION,
            blocks: u64::MAX,
            overlaps: 0,
        })
    }
    pub(crate) fn allows(&self, id: usize, channel: u8, query: bool) -> bool {
        if channel >= 64 {
            return false;
        }
        self.filters
            .get(id)
            .copied()
            .flatten()
            .is_none_or(|filter| {
                let mode = if query { QUERY } else { SIMULATION };
                filter.flags & mode != 0 && filter.response(channel) == BLOCK
            })
    }
    pub(crate) fn ray_channel(&self, ignore: Option<usize>) -> u8 {
        match ignore.and_then(|id| self.filters.get(id).copied().flatten()) {
            Some(f) if f.object == VEHICLE => WORLD_DYNAMIC,
            _ => VISIBILITY,
        }
    }
    pub(crate) fn blocks(&self, bodies: &[Body], a: usize, b: usize) -> bool {
        if self.disabled.contains(&pair(a, b)) {
            return false;
        }
        let (left, right) = (self.filter(a, &bodies[a]), self.filter(b, &bodies[b]));
        left.flags & right.flags & SIMULATION != 0
            && left.response(right.object) == BLOCK
            && right.response(left.object) == BLOCK
    }
}

impl Physics {
    /// Authored response with intact joint and per-pair exclusions applied.
    /// 0=ignore, 1=overlap, 2=block. Query-only blocking cannot create impulses.
    pub fn channel_response(&self, a: usize, b: usize) -> Option<u8> {
        let left = self.channels.filter(a, self.bodies.get(a)?);
        let right = self.channels.filter(b, self.bodies.get(b)?);
        if a == b
            || self.channels.disabled.contains(&pair(a, b))
            || self.excluded(a, b)
            || (left.flags & right.flags & (SIMULATION | QUERY)) == 0
        {
            return Some(IGNORE);
        }
        Some(left.response(right.object).min(right.response(left.object)))
    }

    /// Synchronous overlap test using the same oriented shapes as the contact solver.
    pub fn channel_overlap(&self, a: usize, b: usize) -> bool {
        if self.channel_response(a, b) != Some(OVERLAP) || a == 0 || b == 0 {
            return false;
        }
        let (one, two) = (&self.bodies[a], &self.bodies[b]);
        let left = self.channels.filter(a, one);
        let right = self.channels.filter(b, two);
        one.enabled
            && two.enabled
            && left.flags & right.flags & (QUERY | EVENTS) == (QUERY | EVENTS)
            && self.overlap_geometry(a, b)
    }
}

/// One channel-qualified change in the current play session. Physics IDs
/// refer to the same persistent slots used by channel_overlap. The player
/// has no rigid body, so its events reserve body zero (never a trigger pair).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlapEvent {
    pub tick: u32,
    pub trigger: usize,
    pub body: usize,
    pub begin: bool,
}

const MAX_EVENTS: usize = 1024;

#[derive(Default)]
struct Overlaps {
    triggers: Vec<usize>,
    targets: Vec<usize>,
    player: Vec<(usize, bool)>,
    // One bit per eligible pair. Only one body’s row needs temporary storage.
    active: Vec<u64>,
    next: Vec<u64>,
    tick: u32,
    pending: VecDeque<OverlapEvent>,
    dropped: u32,
}

fn enqueue(pending: &mut VecDeque<OverlapEvent>, dropped: &mut u32, event: OverlapEvent) {
    if pending.len() == MAX_EVENTS {
        pending.pop_front();
        *dropped = dropped.saturating_add(1);
    }
    pending.push_back(event);
}

impl Overlaps {
    fn new(filters: &[Option<Filter>], bodies: &[Body]) -> Self {
        let mut result = Self::default();
        for (index, setting) in filters.iter().enumerate() {
            if setting.is_some_and(|f| f.flags & (QUERY | EVENTS) == (QUERY | EVENTS)) {
                // Imported mesh proxies carry a render actor ID even when
                // immovable. Only standalone query volumes have STATIC here.
                if bodies[index].actor == STATIC {
                    result.triggers.push(index);
                    if setting.is_some_and(|f| f.response(PAWN) == OVERLAP) {
                        result.player.push((index, false));
                    }
                } else {
                    result.targets.push(index);
                }
            }
        }
        let words = result.triggers.len().div_ceil(64);
        result.active.resize(words * result.targets.len(), 0);
        result.next.resize(words, 0);
        result
    }

    fn step(&mut self, world: &Physics) {
        self.tick = self.tick.wrapping_add(1);
        let width = self.next.len();
        for (row, &body) in self.targets.iter().enumerate() {
            let b = &world.bodies[body];
            self.next.fill(0);
            if b.enabled {
                world.visit_fixed_candidates(b, |trigger| {
                    let Ok(column) = self.triggers.binary_search(&trigger) else {
                        return;
                    };
                    let a = &world.bodies[trigger];
                    let separation = (a.p - b.p).abs() - (a.extent + b.extent);
                    if separation.max_component() <= 0. && world.channel_overlap(trigger, body) {
                        self.next[column / 64] |= 1 << (column % 64);
                    }
                });
            }
            // Enumerating only changed bits in slot order is deterministic
            // even if the spatial index returns candidates in another order.
            for (word, &now) in self.next.iter().enumerate() {
                let previous = &mut self.active[row * width + word];
                let mut changed = *previous ^ now;
                *previous = now;
                while changed != 0 {
                    let bit = changed.trailing_zeros() as usize;
                    changed &= changed - 1;
                    enqueue(
                        &mut self.pending,
                        &mut self.dropped,
                        OverlapEvent {
                            tick: self.tick,
                            trigger: self.triggers[word * 64 + bit],
                            body,
                            begin: now & (1 << bit) != 0,
                        },
                    );
                }
            }
        }
    }
}

impl Physics {
    pub(crate) fn update_overlaps(&mut self) {
        if self.channels.overlaps.triggers.is_empty() {
            return;
        }
        let mut tracker = std::mem::take(&mut self.channels.overlaps);
        tracker.step(self);
        self.channels.overlaps = tracker;
    }

    /// Called after the walking controller resolves contacts on this physics tick.
    pub(crate) fn update_player_overlaps(&mut self, feet: Option<V3>, motor: crate::player::Motor) {
        let tracker = &mut self.channels.overlaps;
        for (trigger, inside) in &mut tracker.player {
            let b = &self.bodies[*trigger];
            let now = b.enabled && feet.is_some_and(|p| motor.touches(p, b));
            if now != *inside {
                *inside = now;
                enqueue(
                    &mut tracker.pending,
                    &mut tracker.dropped,
                    OverlapEvent {
                        tick: tracker.tick,
                        trigger: *trigger,
                        body: 0,
                        begin: now,
                    },
                );
            }
        }
    }

    pub fn player_overlap(&self, trigger: usize) -> bool {
        let rows = &self.channels.overlaps.player;
        rows.binary_search_by_key(&trigger, |row| row.0)
            .is_ok_and(|i| rows[i].1)
    }

    /// Return the count of evicted transitions since the last drain and
    /// consume the remaining events from oldest to newest.
    pub fn drain_overlaps(&mut self) -> (u32, impl ExactSizeIterator<Item = OverlapEvent> + '_) {
        let tracker = &mut self.channels.overlaps;
        (
            std::mem::take(&mut tracker.dropped),
            tracker.pending.drain(..),
        )
    }
}

impl Game {
    /// Install one non-rendered spatial query volume in the fixed scene index.
    pub fn chaos_trigger(&mut self, row: &[f32]) -> Result<usize, String> {
        self.check_profile(row, 10)?;
        let p = V3::from(&row[..3]);
        let q = Quat::euler(V3::from(&row[3..6]));
        let h = V3::from(&row[7..10]);
        if p.abs().max_component() > 1e6
            || h.min_component() < 0.0001
            || h.max_component() > 1e6
            || V3::from(&row[3..6]).abs().max_component() > 360.
        {
            return Err("invalid trigger transform".into());
        }
        let shape = match row[6] {
            1. => Shape::Box(h),
            2. => Shape::Sphere(h.x),
            _ => return Err("invalid trigger shape".into()),
        };
        let mut body = Body::new(STATIC, p, q, shape, 0.);
        body.profile = Some(MotionProfile {
            gravity_scale: 0.,
            linear_retention: 1.,
            angular_retention: 1.,
        });
        Ok(self.physics.add(body))
    }

    /// Validate the complete profile before replacing filters. Pair masks outlive joint changes.
    pub fn chaos_channels(&mut self, row: &[f32]) -> Result<(), String> {
        if row.len() < 2 {
            return Err("truncated channel profile".into());
        }
        let (count, pairs) = (index(row[0])?, index(row[1])?);
        if count > 8192 || pairs > 65536 {
            return Err("channel profile exceeds budget".into());
        }
        self.check_profile(row, 2 + count * 11 + 2 * pairs)?;
        let mut channels = Channels {
            filters: vec![None; self.physics.bodies.len()],
            ..Default::default()
        };
        let body = |value| -> Result<usize, String> {
            let id = index(value)?;
            if self
                .physics
                .bodies
                .get(id)
                .and_then(|b| b.profile)
                .is_none()
            {
                return Err("unresolved filter body".into());
            }
            Ok(id)
        };
        for entry in row[2..2 + count * 11].as_chunks::<11>().0 {
            let id = body(entry[0])?;
            let object = index(entry[1])?;
            let flags = index(entry[2])?;
            let blocks = mask(&entry[3..7])?;
            let overlaps = mask(&entry[7..11])?;
            if object >= 64 || flags > 7 || blocks & overlaps != 0 || channels.filters[id].is_some()
            {
                return Err("invalid or duplicate collision profile".into());
            }
            channels.filters[id] = Some(Filter {
                object: object as u8,
                flags: flags as u8,
                blocks,
                overlaps,
            });
        }
        for entry in row[2 + count * 11..].as_chunks::<2>().0 {
            let (a, b) = (body(entry[0])?, body(entry[1])?);
            if a == b || !channels.disabled.insert(pair(a, b)) {
                return Err("invalid or duplicate disabled pair".into());
            }
        }
        channels.overlaps = Overlaps::new(&channels.filters, &self.physics.bodies);
        self.physics.channels = channels;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::{X, Y, ZERO},
        scene::{kind::BOX, Actor, Scene, GHOST},
        terrain::VOID,
    };

    fn world() -> (Scene, Game, usize, usize) {
        let mut scene = Scene::blank(VOID, 0);
        for p in [ZERO, 0.8 * X] {
            let mut actor = Actor::new(BOX, p);
            actor.body = GHOST;
            scene.spawn(actor).unwrap();
        }
        let mut game = Game::new(&scene, &[], false);
        let mut desc = [0.; 21];
        desc[1..6].copy_from_slice(&[1., 1., 0.5, 0.5, 0.5]);
        let floor = game.chaos_body(&desc).unwrap();
        desc[0] = 1.;
        desc[9] = 1.;
        let block = game.chaos_body(&desc).unwrap();
        (scene, game, floor, block)
    }

    fn filter(id: usize, object: u8, flags: u8, blocks: u64, overlaps: u64) -> [f32; 11] {
        let mut row = [0.; 11];
        row[0..3].copy_from_slice(&[id as f32, object as f32, flags as f32]);
        for i in 0..4 {
            row[3 + i] = ((blocks >> (i * 16)) & 0xffff) as f32;
            row[7 + i] = ((overlaps >> (i * 16)) & 0xffff) as f32;
        }
        row
    }

    fn volumes(game: &mut Game, count: usize) -> Vec<usize> {
        (0..count)
            .map(|i| {
                game.chaos_trigger(&[
                    0.,
                    0.,
                    0.,
                    0.,
                    20.,
                    0.,
                    if i % 2 == 0 { 1. } else { 2. },
                    1.,
                    1.,
                    1.,
                ])
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn walking_controller_enters_and_leaves_only_pawn_triggers() {
        let (scene, mut game, _, _) = world();
        let ids = volumes(&mut game, 3);
        let mut data = vec![3., 0.];
        data.extend(filter(ids[0], 1, QUERY | EVENTS, 0, 1 << PAWN));
        data.extend(filter(ids[1], 1, QUERY | EVENTS, 0, 1 << PHYSICS_BODY));
        data.extend(filter(ids[2], 1, QUERY, 0, 1 << PAWN));
        game.chaos_channels(&data).unwrap();
        let physics = &mut game.physics;
        for feet in [Some(-2. * Y), Some(ZERO), Some(4. * X), Some(ZERO), None] {
            physics.step(&scene.ground, 0.);
            physics.update_player_overlaps(feet, game.player.motor());
            assert_eq!(
                physics.player_overlap(ids[0]),
                matches!(feet, Some(p) if p.x == 0.)
            );
        }
        let (drops, events) = physics.drain_overlaps();
        assert_eq!(drops, 0);
        let edges: Vec<_> = events
            .map(|e| (e.tick, e.trigger, e.body, e.begin))
            .collect();
        assert_eq!(
            edges,
            [
                (1, ids[0], 0, true),
                (3, ids[0], 0, false),
                (4, ids[0], 0, true),
                (5, ids[0], 0, false)
            ]
        );
    }

    #[test]
    fn events_are_edges_even_if_both_occur_before_a_render() {
        let (scene, mut game, one, two) = world();
        let trigger = volumes(&mut game, 1)[0];
        let mut data = vec![3., 1.];
        data.extend(filter(trigger, 1, QUERY | EVENTS, 0, 1 << 5));
        data.extend(filter(one, 5, QUERY | EVENTS, 1 << 1, 0));
        data.extend(filter(two, 5, QUERY | EVENTS, 1 << 1, 0));
        data.extend([one as f32, trigger as f32]); // permanent exclusion
        game.chaos_channels(&data).unwrap();
        let world = &mut game.physics;
        assert_eq!(world.drain_overlaps().1.len(), 0);
        world.step(&scene.ground, 0.);
        world.step(&scene.ground, 0.);
        world.bodies[two].p = X * 4.;
        world.step(&scene.ground, 0.);
        world.bodies[two].p = ZERO;
        world.step(&scene.ground, 0.);
        world.bodies[two].enabled = false;
        world.step(&scene.ground, 0.);
        let (dropped, events) = world.drain_overlaps();
        let event = |tick, begin| OverlapEvent {
            tick,
            trigger,
            body: two,
            begin,
        };
        assert_eq!(dropped, 0);
        assert_eq!(
            events.collect::<Vec<_>>(),
            [
                event(1, true),
                event(3, false),
                event(4, true),
                event(5, false),
            ]
        );
        assert_eq!(world.drain_overlaps().1.len(), 0);
    }

    #[test]
    fn queue_retains_newest_in_slot_order_and_reports_evictions_once() {
        let (scene, mut game, _, body) = world();
        let ids = volumes(&mut game, 65);
        let mut data = vec![66., 0.];
        data.extend(filter(body, 5, QUERY | EVENTS, 1 << 1, 0));
        // Install filters in reverse order to exercise the ordering guarantee.
        for &id in ids.iter().rev() {
            data.extend(filter(id, 1, QUERY | EVENTS, 0, 1 << 5));
        }
        game.chaos_channels(&data).unwrap();
        for tick in 1..=16 {
            game.physics.bodies[body].enabled = tick % 2 == 1;
            game.physics.step(&scene.ground, 0.);
        }
        let (dropped, events) = game.physics.drain_overlaps();
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(dropped as usize, 65 * 16 - MAX_EVENTS);
        for (i, event) in events.enumerate() {
            let index = i + dropped as usize;
            assert_eq!(event.trigger, ids[index % 65]);
            assert_eq!(event.tick, (index / 65 + 1) as u32);
            assert_eq!(event.begin, event.tick % 2 == 1);
        }
        let (dropped, events) = game.physics.drain_overlaps();
        assert_eq!((dropped, events.len()), (0, 0));
    }

    #[test]
    fn disabled_events_and_ignored_or_blocking_profiles_emit_nothing() {
        let (scene, mut game, _, body) = world();
        let trigger = volumes(&mut game, 1)[0];
        for (flags, block, overlap) in [
            (QUERY, 0, 1 << 5),
            (EVENTS, 0, 1 << 5),
            (QUERY | EVENTS, 0, 0),
            (QUERY | EVENTS, 1 << 5, 0),
        ] {
            let mut data = vec![2., 0.];
            data.extend(filter(trigger, 1, flags, block, overlap));
            data.extend(filter(body, 5, QUERY | EVENTS, 1 << 1, 0));
            game.chaos_channels(&data).unwrap();
            game.physics.step(&scene.ground, 0.);
            assert_eq!(game.physics.drain_overlaps().1.len(), 0);
        }
    }

    #[test]
    fn least_permissive_response_controls_impulses_and_event_flags() {
        let (scene, mut game, one, two) = world();
        let mut data = vec![2., 0.];
        data.extend(filter(one, 2, 7, 0, 1 << 63));
        data.extend(filter(two, 63, 7, 1 << 2, 0));
        game.chaos_channels(&data).unwrap();
        let physics = &mut game.physics;
        assert_eq!(physics.channel_response(one, two), Some(OVERLAP));
        assert!(physics.channel_overlap(two, one));
        physics.step(&scene.ground, 0.);
        assert_eq!(physics.contact_count(), 0);
        data[4] = 3.;
        game.chaos_channels(&data).unwrap();
        assert!(!game.physics.channel_overlap(one, two));
        data[2..13].copy_from_slice(&filter(one, 2, 7, 1 << 63, 0));
        game.chaos_channels(&data).unwrap();
        assert_eq!(game.physics.channel_response(one, two), Some(BLOCK));
        game.physics.step(&scene.ground, 0.);
        assert!(game.physics.contact_count() > 0);
        data[13..].copy_from_slice(&filter(two, 63, 7, 0, 0));
        game.chaos_channels(&data).unwrap();
        assert_eq!(game.physics.channel_response(one, two), Some(IGNORE));
    }

    #[test]
    fn pair_exclusion_is_independent_of_joint_lifetime_and_rejects_bad_packets() {
        let (scene, mut game, one, two) = world();
        let id = game
            .chaos_joint(&[
                one as f32, two as f32, 1., 0., 0., 0., 0., 1., 0., 0., 0., 1.,
            ])
            .unwrap();
        let data = [0., 1., two as f32, one as f32];
        game.chaos_channels(&data).unwrap();
        game.physics.constraints.joints.remove(id);
        for bad in [
            vec![0., 1., 0., 1.],
            vec![1., 0.],
            vec![0., 1., 1., 1.],
            vec![f32::NAN, 0.],
        ] {
            assert!(game.chaos_channels(&bad).is_err());
        }
        assert_eq!(game.physics.channel_response(one, two), Some(IGNORE));
        game.physics.step(&scene.ground, 0.);
        assert_eq!(game.physics.contact_count(), 0);
        game.chaos_channels(&[0., 0.]).unwrap();
        game.physics.step(&scene.ground, 0.);
        assert!(game.physics.contact_count() > 0);
    }

    #[test]
    fn query_only_triggers_are_invisible_to_rigid_contacts_and_pawn() {
        let (scene, mut game, one, two) = world();
        let trigger = game
            .chaos_trigger(&[0., 0., 0., 0., 0., 0., 2., 1., 1., 1.])
            .unwrap();
        let mut data = vec![3., 0.];
        data.extend(filter(trigger, 1, QUERY | EVENTS, 1 << 63, 1 << 5));
        data.extend(filter(one, 0, SIMULATION, 1 << 63, 0));
        data.extend(filter(two, 5, 7, u64::MAX, 0));
        game.chaos_channels(&data).unwrap();
        assert!(game.physics.channel_overlap(trigger, two));
        let (_, nearby) = game.physics.for_player(ZERO, 1.5);
        assert!(nearby.contains(&two) && !nearby.contains(&one) && !nearby.contains(&trigger));
        let hit = game
            .physics
            .cast_channel_ray(&scene.ground, Y * 3., -Y, 5., None, 63)
            .unwrap();
        assert_eq!(hit.body, trigger);
        assert_eq!(hit.distance, 2.);
        assert!(game
            .physics
            .cast_channel_ray(&scene.ground, Y * 3., -Y, 5., None, 62)
            .is_none());
        game.physics.step(&scene.ground, 0.);
        assert_eq!(game.physics.contact_count(), 0);
        assert_eq!(game.physics.bodies[two].velocity, ZERO);
    }
}
