//! Authored object channels, one-way query masks and disabled body pairs.
//! Each channel mask crosses the f32 transfer buffer as four exact u16s.
use super::{chaos::index, Game};
use crate::{
    math::{Quat, V3},
    physics::{Body, MotionProfile, Physics, Shape, STATIC},
};
use std::collections::BTreeSet;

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
        for entry in row[2..2 + count * 11].chunks_exact(11) {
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
        for entry in row[2 + count * 11..].chunks_exact(2) {
            let (a, b) = (body(entry[0])?, body(entry[1])?);
            if a == b || !channels.disabled.insert(pair(a, b)) {
                return Err("invalid or duplicate disabled pair".into());
            }
        }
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
        let (_, nearby) = game.physics.for_player(ZERO);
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
