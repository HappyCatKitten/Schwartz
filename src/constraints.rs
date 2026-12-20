//! Optional constraints integrated into each 90 Hz [Physics::step].
//!
//! Body IDs are the persistent indices returned by [Physics::add]. An
//! [Anchor::world] uses the fixed origin body. Positions use metres, forces
//! use newtons and angles use radians. See docs/constraints.md for examples.

use crate::{
    math::*,
    physics::{Body, Physics, Shape, STEP},
    terrain::{Ground, VOID},
};

mod cloth;
mod joint;
mod query;
#[cfg(feature = "checkpoint")]
#[path = "checkpoint/systems.rs"]
mod saved;
mod vehicle;

pub use cloth::{Cloth, ClothConfig};
pub use joint::{BreakEvent, Joint, JointDesc, JointKind};
pub use query::RayHit;
pub use vehicle::{Drive, Vehicle, VehicleConfig, Wheel};

/// Local offset on a rigid body, or an absolute point if body is zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub body: usize,
    pub local: V3,
}

impl Anchor {
    pub const fn new(body: usize, local: V3) -> Self {
        Self { body, local }
    }

    pub const fn world(point: V3) -> Self {
        Self::new(0, point)
    }

    /// The absolute position of this anchor. Disabled bodies return None.
    pub fn position(self, world: &Physics) -> Option<V3> {
        let b = world.bodies.get(self.body)?;
        b.enabled.then(|| b.p + b.q.rotate(self.local))
    }

    fn validate(self, world: &Physics) -> Result<(), String> {
        if !valid_vec(self.local) {
            return Err("anchor must be finite and within 1,000,000 m".into());
        }
        check_body(world, self.body)
    }
}

fn valid_vec(p: V3) -> bool {
    p.finite() && p.abs().max_component() <= 1.0e6
}

fn check_body(world: &Physics, i: usize) -> Result<(), String> {
    #[cfg(feature = "partition")]
    if world.partition_bodies().contains(&i) {
        return Err("use a persistent body or a world anchor for constraints".into());
    }
    let b = world.bodies.get(i).ok_or("missing physics body")?;
    if !valid_vec(b.p)
        || !valid_vec(b.velocity)
        || !valid_vec(b.spin)
        || !(0.999..=1.001).contains(&(b.q.xyz.len2() + b.q.w * b.q.w))
        || !(0.0..=1.0e4).contains(&b.inv_mass)
        || !b.inertia(ONE).finite()
    {
        return Err("invalid mass, inertia or transform on constraint body".into());
    }
    Ok(())
}

/// Dense storage with stable nonzero handles. Removing an entry never
/// changes or recycles another handle. Each pool has its own ID space.
pub struct Pool<T> {
    next: u32,
    entries: Vec<(u32, T)>,
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self {
            next: 0,
            entries: Vec::new(),
        }
    }
}

impl<T> Pool<T> {
    fn insert(&mut self, value: T) -> Result<u32, String> {
        self.next = self.next.checked_add(1).ok_or("constraint IDs exhausted")?;
        self.entries.push((self.next, value));
        Ok(self.next)
    }

    fn find(&self, id: u32) -> Option<usize> {
        self.entries.binary_search_by_key(&id, |(key, _)| *key).ok()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&T> {
        Some(&self.entries[self.find(id)?].1)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut T> {
        let index = self.find(id)?;
        Some(&mut self.entries[index].1)
    }

    pub fn remove(&mut self, id: u32) -> Option<T> {
        Some(self.entries.remove(self.find(id)?).1)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (u32, &T)> {
        self.entries.iter().map(|(id, item)| (*id, item))
    }
}

/// A physics world creates these pools empty, with no heap allocation.
#[derive(Default)]
pub struct System {
    pub joints: Pool<Joint>,
    pub vehicles: Pool<Vehicle>,
    pub cloths: Pool<Cloth>,
    /// Events for the latest fixed step, in solver order. Inspect after each step.
    pub breaks: Vec<BreakEvent>,
}

impl System {
    pub(crate) fn wake(&self, bodies: &mut [Body]) {
        for (_, j) in &self.joints.entries {
            j.wake(bodies);
        }
        for (_, car) in &self.vehicles.entries {
            car.wake(bodies);
        }
    }

    pub(crate) fn solve(&mut self, bodies: &mut [Body]) {
        for (id, j) in &mut self.joints.entries {
            if let Some(event) = j.solve(*id, bodies) {
                self.breaks.push(event);
            }
        }
        for (_, car) in &mut self.vehicles.entries {
            car.solve(bodies);
        }
    }
}

pub(crate) fn prepare(world: &mut Physics, ground: &Ground, gravity: f32) {
    world.constraints.breaks.clear();
    for (_, joint) in &mut world.constraints.joints.entries {
        joint.prepare(&world.bodies);
    }
    // Move only the pool's Vec header so suspension queries can borrow the
    // physics broad phase without cloning bodies or allocating scratch lists.
    if !world.constraints.vehicles.is_empty() {
        let mut vehicles = std::mem::take(&mut world.constraints.vehicles.entries);
        for (_, car) in &mut vehicles {
            car.prepare(world, ground, gravity);
        }
        world.constraints.vehicles.entries = vehicles;
    }
}

pub(crate) fn finish(world: &mut Physics, ground: &Ground, gravity: f32) {
    // A drive or competing joint can still fracture a slider on the last
    // solver iteration. Only project stops once all reactions are final.
    #[cfg(feature = "chaos_sliders")]
    for (_, joint) in &world.constraints.joints.entries {
        joint.project_stop(&mut world.bodies);
    }
    for (_, car) in &mut world.constraints.vehicles.entries {
        car.finish(&world.bodies);
    }
    if !world.constraints.cloths.is_empty() {
        let mut cloths = std::mem::take(&mut world.constraints.cloths.entries);
        for (_, cloth) in &mut cloths {
            cloth.step(world, ground, gravity);
        }
        world.constraints.cloths.entries = cloths;
    }
}

#[cfg(test)]
mod tests;
