//! Physics-driven poses. Each ragdoll owns a small independent world so
//! its bone IDs stay separate from the gameplay actor and projectile arrays.
use super::{ik::uniform, *};
use crate::{
    constraints::{Anchor, JointDesc},
    physics::{Body, Physics, Shape, STEP},
    terrain::Ground,
};

/// All limits use radians relative to the pose at handoff. A hinge axis
/// is expressed in the child's local joint frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Articulation {
    Ball { limit: f32 },
    Hinge { axis: V3, min: f32, max: f32 },
    Fixed,
}

/// Collider and mass for one joint. Offsets and half extents are local
/// distances before applying the model and joint scales.
#[derive(Clone, Copy, Debug)]
pub struct RagdollPart {
    pub joint: usize,
    pub center: V3,
    pub rotation: Quat,
    pub shape: Shape,
    pub mass: f32,
    pub articulation: Articulation,
}

impl RagdollPart {
    pub fn new(joint: usize, center: V3, shape: Shape, mass: f32) -> Self {
        Self {
            joint,
            center,
            rotation: Quat::IDENTITY,
            shape,
            mass,
            articulation: Articulation::Ball { limit: PI },
        }
    }

    pub fn hinge(mut self, axis: V3, min: f32, max: f32) -> Self {
        self.articulation = Articulation::Hinge { axis, min, max };
        self
    }

    pub fn ball(mut self, limit: f32) -> Self {
        self.articulation = Articulation::Ball { limit };
        self
    }

    pub fn fixed(mut self) -> Self {
        self.articulation = Articulation::Fixed;
        self
    }
}

struct Link {
    joint: usize,
    body: usize,
    pivot: V3,
    rotation: Quat,
    connection: Option<Connection>,
}

struct Connection {
    parent: usize,
    id: u32,
    relative: Quat,
    limit: Articulation,
}

/// A reusable physics world for one articulated actor. Insert surrounding
/// static shapes through [Self::physics_mut]. Only selected joints receive
/// colliders. Intermediate animation nodes retain their local pose.
pub struct Ragdoll {
    world: Physics,
    model: Transform,
    links: Vec<Link>,
    solved: Pose,
}

fn positive_scale(pose: &Pose, joint: usize) -> Result<f32, String> {
    let mut scale = 1.;
    let mut at = Some(joint);
    while let Some(i) = at {
        let local = pose.locals()[i].scale;
        if !uniform(local) {
            return Err("ragdoll requires uniform joint scales".into());
        }
        scale *= local.x;
        at = pose.rig.parent(i);
    }
    if !(1e-6..=1e6).contains(&scale) {
        return Err("invalid joint scale".into());
    }
    Ok(scale)
}

fn scaled_shape(shape: Shape, scale: f32) -> Result<Shape, String> {
    let valid = |f: f32| (0.002..=1000.).contains(&f);
    match shape {
        Shape::Box(h) if (h * scale).array().into_iter().all(valid) => Ok(Shape::Box(h * scale)),
        #[cfg(feature = "chaos_capsules")]
        Shape::Capsule(r, h) if valid(r * scale) && valid(h * scale) => {
            Ok(Shape::Capsule(r * scale, h * scale))
        }
        Shape::Sphere(r) if valid(r * scale) => Ok(Shape::Sphere(r * scale)),
        _ => Err("invalid ragdoll collider size".into()),
    }
}

fn bounds(articulation: Articulation) -> Result<(), String> {
    let ok = match articulation {
        Articulation::Fixed => true,
        Articulation::Ball { limit } => (0.0..=PI).contains(&limit),
        Articulation::Hinge { axis, min, max } => {
            (1e-10..=1e12).contains(&axis.len2())
                && (-PI..=0.).contains(&min)
                && (0.0..=PI).contains(&max)
        }
    };
    if ok {
        Ok(())
    } else {
        Err("invalid articulation axis or limits".into())
    }
}

impl Ragdoll {
    /// Start in the current pose. The first selected ancestor supplies the
    /// parent anchor. All selected joints must descend from one selected root.
    pub fn new(pose: &Pose, model: Transform, parts: &[RagdollPart]) -> Result<Self, String> {
        let model = model.checked()?;
        if !uniform(model.scale) || parts.is_empty() || parts.len() > 128 {
            return Err("select 1..128 parts and a uniformly scaled model".into());
        }
        let mut order = parts.to_vec();
        order.sort_by_key(|part| part.joint);
        let mut world = Physics::new();
        let mut links = Vec::with_capacity(order.len());
        let mut binding = vec![None; pose.locals().len()];
        for part in order {
            let joint = part.joint;
            if joint >= binding.len() || binding[joint].is_some() {
                return Err("unknown or duplicate ragdoll joint".into());
            }
            if !(0.001..=1e6).contains(&part.mass) || !part.center.finite() {
                return Err("invalid ragdoll part mass or center".into());
            }
            bounds(part.articulation)?;
            let scale = positive_scale(pose, joint)? * model.scale.x;
            let position = model.matrix().transform(pose.joint_position(joint)?);
            let orient = model.rotation * pose.joint_rotation(joint)?;
            let center = position + orient.rotate(part.center * scale);
            let rotation = Transform {
                rotation: part.rotation,
                ..Transform::default()
            }
            .checked()?
            .rotation;
            if !center.finite() || center.abs().max_component() > 1e6 || !position.finite() {
                return Err("ragdoll body outside supported world coordinates".into());
            }
            let mut collider = Body::new(
                joint,
                center,
                orient * rotation,
                scaled_shape(part.shape, scale)?,
                part.mass,
            );
            collider.restitution = 0.035;
            collider.friction = 0.76;
            let pivot = collider.q.conjugate().rotate(position - center);
            let body = world.add(collider);
            let mut ancestor = pose.rig.parent(joint);
            while let Some(index) = ancestor {
                if binding[index].is_some() {
                    break;
                }
                ancestor = pose.rig.parent(index);
            }
            let connection = if let Some(parent) = ancestor.and_then(|i| binding[i]) {
                let base: &Body = &world.bodies[parent];
                let relative = base.q.conjugate() * collider.q;
                let a = Anchor::new(body, pivot);
                let b = Anchor::new(parent, base.q.conjugate().rotate(position - base.p));
                let (desc, limit) = match part.articulation {
                    Articulation::Hinge { axis, min, max } => {
                        let axis = orient.rotate(axis.norm());
                        let local = base.q.conjugate().rotate(axis);
                        (
                            JointDesc::hinge(a, b, axis),
                            Articulation::Hinge {
                                axis: local,
                                min,
                                max,
                            },
                        )
                    }
                    Articulation::Ball { limit } => {
                        (JointDesc::ball(a, b), Articulation::Ball { limit })
                    }
                    Articulation::Fixed => (JointDesc::weld(a, b), Articulation::Fixed),
                };
                Some(Connection {
                    parent,
                    id: world.add_joint(desc)?,
                    relative,
                    limit,
                })
            } else if links.is_empty() {
                None
            } else {
                return Err("ragdoll parts must share one selected root".into());
            };
            binding[joint] = Some(body);
            links.push(Link {
                joint,
                body,
                pivot,
                rotation,
                connection,
            });
        }
        Ok(Self {
            world,
            model,
            links,
            solved: pose.rig.pose(),
        })
    }

    pub fn physics(&self) -> &Physics {
        &self.world
    }
    pub fn physics_mut(&mut self) -> &mut Physics {
        &mut self.world
    }
    pub fn model(&self) -> Transform {
        self.model
    }

    fn link(&self, joint: usize) -> Option<&Link> {
        let index = self.links.binary_search_by_key(&joint, |l| l.joint).ok()?;
        self.links.get(index)
    }

    /// The persistent physics body for this skeleton joint.
    pub fn body(&self, joint: usize) -> Option<usize> {
        Some(self.link(joint)?.body)
    }

    /// The constraint handle for the joint's connection to its parent.
    pub fn connection(&self, joint: usize) -> Option<u32> {
        Some(self.link(joint)?.connection.as_ref()?.id)
    }

    /// Preserve translational motion when handing an actor off from animation.
    pub fn set_velocity(&mut self, velocity: V3) -> Result<(), String> {
        if !velocity.finite() || velocity.len() > 1000. {
            return Err("invalid ragdoll velocity".into());
        }
        for link in &self.links {
            let b = &mut self.world.bodies[link.body];
            b.velocity = velocity;
            b.sleep = 0;
        }
        Ok(())
    }

    /// Advance one 90 Hz tick. Stop outward motion at the joint limits
    /// before integration, then let contacts and anchor impulses interact.
    pub fn step(&mut self, ground: &Ground, gravity: f32) {
        for _ in 0..2 {
            for link in &self.links {
                if let Some(c) = &link.connection {
                    if self.world.constraints.joints.get(c.id).is_some_and(|j| {
                        // Let the weld solver measure the entire reaction when
                        // its impulse can break the attachment.
                        !j.broken()
                            && !(c.limit == Articulation::Fixed
                                && (j.desc().break_impulse.is_finite()
                                    || j.desc().break_angular_impulse.is_finite()))
                    }) {
                        c.limit_spin(link.body, &mut self.world.bodies);
                    }
                }
            }
        }
        self.world.step(ground, gravity);
    }

    /// Blend physics into a freshly sampled pose. Connected bones retain
    /// their joint offsets. A detached part receives the physical position.
    pub fn write_pose(&mut self, pose: &mut Pose, weight: f32) -> Result<(), String> {
        self.solved.rig.check(&pose.rig)?;
        if !(0.0..=1.0).contains(&weight) {
            return Err("ragdoll weight must be in [0,1]".into());
        }
        if weight == 0. {
            return Ok(());
        }
        self.solved.local.copy_from_slice(&pose.local);
        self.solved.dirty = true;
        let model_inv = self.model.rotation.conjugate();
        for link in &self.links {
            let b = &self.world.bodies[link.body];
            let j = link.joint;
            let parent = self.solved.rig.parent(j);
            let parent_inv = match parent {
                Some(up) => self.solved.joint_rotation(up)?.conjugate(),
                None => Quat::IDENTITY,
            };
            let mut tr = pose.local[j];
            tr.rotation = parent_inv * model_inv * b.q * link.rotation.conjugate();
            let attached = link.connection.as_ref().is_some_and(|c| {
                self.world
                    .constraints
                    .joints
                    .get(c.id)
                    .is_some_and(|joint| !joint.broken())
            });
            if !attached {
                let world = b.p + b.q.rotate(link.pivot);
                let p = model_inv.rotate(world - self.model.translation) / self.model.scale.x;
                tr.translation = match parent {
                    Some(up) => {
                        parent_inv.rotate(p - self.solved.joint_position(up)?)
                            / positive_scale(&self.solved, up)?
                    }
                    None => p,
                };
            }
            self.solved.set_local(j, tr)?;
        }
        for link in &self.links {
            let j = link.joint;
            pose.local[j] = pose.local[j].blend(self.solved.local[j], weight);
        }
        pose.dirty = true;
        Ok(())
    }
}

impl Connection {
    fn limit_spin(&self, child: usize, bodies: &mut [Body]) {
        let parent = self.parent;
        let (a, b) = (&bodies[child], &bodies[parent]);
        if !a.enabled || !b.enabled {
            return;
        }
        let delta = a.q * (b.q * self.relative).conjugate();
        let v = delta.xyz * delta.w.signum();
        let speed = a.spin - b.spin;
        let (axis, angle, min, max) = match self.limit {
            Articulation::Hinge { axis, min, max } => {
                let n = b.q.rotate(axis);
                (n, 2. * v.dot(n).atan2(delta.w.abs()), min, max)
            }
            Articulation::Ball { limit: PI } => return,
            limit => {
                let limit = if let Articulation::Ball { limit } = limit {
                    limit
                } else {
                    0.
                };
                let n = if v.len2() > 1e-12 {
                    v.norm()
                } else {
                    speed.norm()
                };
                (n, 2. * v.len().atan2(delta.w.abs()), -limit, limit)
            }
        };
        let angular = speed.dot(axis);
        let bound = |gap: f32| {
            if gap > 0. {
                gap / STEP
            } else {
                (gap * 0.35 / STEP).max(-9.)
            }
        };
        let target = angular.clamp(-bound(angle - min), bound(max - angle));
        if target == angular {
            return;
        }
        let k = axis.dot(a.inertia(axis) + b.inertia(axis));
        if k <= 0. {
            return;
        }
        let torque = axis * ((target - angular) / k);
        bodies[child].spin += bodies[child].inertia(torque);
        bodies[parent].spin -= bodies[parent].inertia(torque);
    }
}

#[cfg(test)]
mod tests;
