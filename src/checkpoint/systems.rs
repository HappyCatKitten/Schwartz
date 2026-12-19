//! Optional constraint section. Pool IDs survive removals and holes. The
//! creation APIs validate body handles and construct clean solver scratch.
use super::{Anchor, BreakEvent, Physics, Pool};
use crate::checkpoint::codec::*;
use std::collections::BTreeSet;

const JOINTS: usize = 4096;
const VEHICLES: usize = 512;
const CLOTHS: usize = 64;
pub(super) const MAX_IMPULSE: f32 = 1.0e15;

pub(super) struct ClothBudget {
    particles: usize,
    work: usize,
}
impl Default for ClothBudget {
    fn default() -> Self {
        Self {
            particles: 32_768,
            work: 524_288,
        }
    }
}
impl ClothBudget {
    pub(super) fn charge(&mut self, n: usize, substeps: u32, iterations: u32) -> Result<()> {
        self.particles = self
            .particles
            .checked_sub(n)
            .ok_or("too many cloth particles")?;
        // Grid dimensions and config are checked before charging the budget.
        self.work = self
            .work
            .checked_sub(n * substeps as usize * iterations as usize)
            .ok_or("cloth solver workload exceeds checkpoint limit")?;
        Ok(())
    }
}

impl Anchor {
    pub(super) fn write_anchor(self, out: &mut Writer) {
        out.word(self.body as u32);
        out.vec(self.local);
    }
    pub(super) fn read_anchor(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self::new(r.word()? as usize, r.vec()?))
    }
}

fn save_pool<T>(
    out: &mut Writer,
    pool: &Pool<T>,
    max: usize,
    mut encode: impl FnMut(&mut Writer, &T) -> Result<()>,
) -> Result<()> {
    require(pool.len() <= max, "too many constraints for one checkpoint")?;
    out.word(pool.next);
    out.word(pool.len() as u32);
    for (id, item) in pool.iter() {
        out.word(id);
        encode(out, item)?;
    }
    Ok(())
}

fn load_pool<T>(
    r: &mut Reader<'_>,
    world: &mut Physics,
    select: fn(&mut Physics) -> &mut Pool<T>,
    max: usize,
    mut create: impl FnMut(&mut Reader<'_>, &mut Physics) -> Result<u32>,
) -> Result<()> {
    let high = r.word()?;
    let count = r.count(max)?;
    let mut previous = 0;
    for _ in 0..count {
        let id = r.word()?;
        require(
            previous < id && id <= high,
            "invalid constraint handle order",
        )?;
        select(world).next = id - 1;
        require(
            create(r, world)? == id,
            "could not recreate constraint handle",
        )?;
        previous = id;
    }
    select(world).next = high;
    Ok(())
}

fn check_event(e: &BreakEvent, max: u32) -> Result<()> {
    require(
        (1..=max).contains(&e.joint)
            && within(e.point, MAX_POSITION * 2.)
            && (0.0..=MAX_IMPULSE).contains(&e.impulse)
            && (0.0..=MAX_IMPULSE).contains(&e.angular_impulse),
        "invalid fracture event",
    )
}

impl Physics {
    /// Returns whether an extension was written. Preserve the high-water
    /// marks even when every member of a pool has already been removed.
    pub(crate) fn write_systems(&self, out: &mut Writer) -> Result<bool> {
        let c = &self.constraints;
        if c.joints.next == 0 && c.vehicles.next == 0 && c.cloths.next == 0 {
            return Ok(false);
        }
        save_pool(out, &c.joints, JOINTS, |out, j| j.write_joint(out, self))?;
        save_pool(out, &c.vehicles, VEHICLES, |out, v| {
            v.write_vehicle(out, self)
        })?;
        let mut budget = ClothBudget::default();
        save_pool(out, &c.cloths, CLOTHS, |out, f| {
            f.write_cloth(out, self, &mut budget)
        })?;
        require(c.breaks.len() <= JOINTS, "too many fracture events")?;
        out.word(c.breaks.len() as u32);
        for event in &c.breaks {
            check_event(event, c.joints.next)?;
            out.word(event.joint);
            out.vec(event.point);
            out.scalar(event.impulse);
            out.scalar(event.angular_impulse);
        }
        Ok(true)
    }

    pub(crate) fn read_systems(
        &mut self,
        r: &mut Reader<'_>,
        mounted: bool,
    ) -> Result<Vec<(u32, usize, u64)>> {
        let mut supports = vec![];
        let mut budget = ClothBudget::default();
        load_pool(
            r,
            self,
            |w| &mut w.constraints.joints,
            JOINTS,
            |r, w| w.read_joint(r),
        )?;
        load_pool(
            r,
            self,
            |w| &mut w.constraints.vehicles,
            VEHICLES,
            |r, w| w.read_vehicle(r, &mut supports),
        )?;
        require(
            mounted || supports.is_empty(),
            "wheel requires a mounted region",
        )?;
        load_pool(
            r,
            self,
            |w| &mut w.constraints.cloths,
            CLOTHS,
            |r, w| w.read_cloth(r, &mut budget),
        )?;
        let c = &mut self.constraints;
        require(
            c.joints.next != 0 || c.vehicles.next != 0 || c.cloths.next != 0,
            "empty constraint extension",
        )?;
        let count = r.count(JOINTS)?;
        let mut seen = BTreeSet::new();
        for _ in 0..count {
            let event = BreakEvent {
                joint: r.word()?,
                point: r.vec()?,
                impulse: r.scalar()?,
                angular_impulse: r.scalar()?,
            };
            check_event(&event, c.joints.next)?;
            require(seen.insert(event.joint), "duplicate fracture event")?;
            c.breaks.push(event);
        }
        Ok(supports)
    }
}
