use super::*;

/// A contiguous shoulder/elbow/wrist or hip/knee/ankle chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoBone {
    pub base: usize,
    pub middle: usize,
    pub tip: usize,
}

/// Actual end position after weighting and any reach clamping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub end: V3,
    pub limited: bool,
}

fn normal_rotation(q: Quat) -> Quat {
    let inv = (q.xyz.len2() + q.w * q.w).sqrt().recip();
    Quat {
        xyz: q.xyz * inv,
        w: q.w * inv,
    }
}

/// Shortest rotation between directions. Stable even for a 180° change.
fn between(from: V3, to: V3) -> Quat {
    let a = from.norm();
    let b = to.norm();
    let d = a.dot(b);
    if d < -0.999999 {
        let n = a.cross(if a.x.abs() < 0.8 { X } else { Y }).norm();
        Quat { xyz: n, w: 0. }
    } else {
        normal_rotation(Quat {
            xyz: a.cross(b),
            w: 1. + d,
        })
    }
}

pub(super) fn uniform(scale: V3) -> bool {
    scale.max_component() - scale.min_component() <= 1e-5 * scale.max_component()
}

impl Pose {
    /// Evaluate a single joint without rebuilding the complete skin palette.
    pub fn joint_position(&self, joint: usize) -> Result<V3, String> {
        if joint >= self.local.len() {
            return Err("unknown joint".into());
        }
        let mut p = ZERO;
        let mut current = Some(joint);
        while let Some(i) = current {
            let tr = self.local[i];
            p = tr.translation + tr.rotation.rotate(tr.scale * p);
            current = self.rig.0[i].parent;
        }
        if !p.finite() {
            return Err("joint position overflow".into());
        }
        Ok(p)
    }

    /// Model-space orientation. The chain must have uniform local scales.
    pub fn joint_rotation(&self, joint: usize) -> Result<Quat, String> {
        if joint >= self.local.len() {
            return Err("unknown joint".into());
        }
        let mut q = Quat::IDENTITY;
        let mut current = Some(joint);
        while let Some(i) = current {
            let tr = self.local[i];
            if !uniform(tr.scale) {
                return Err("joint rotation requires uniform scales".into());
            }
            q = tr.rotation * q;
            current = self.rig.0[i].parent;
        }
        Ok(normal_rotation(q))
    }

    /// Rotate a joint in model space without altering its parent or offset.
    pub fn orient_joint(
        &mut self,
        joint: usize,
        rotation: Quat,
        weight: f32,
    ) -> Result<(), String> {
        if !(0.0..=1.0).contains(&weight) {
            return Err("orientation weight must be in [0,1]".into());
        }
        let original = *self.local.get(joint).ok_or("unknown joint")?;
        let parent = match self.rig.0[joint].parent {
            Some(i) => self.joint_rotation(i)?,
            None => Quat::IDENTITY,
        };
        let target = Transform {
            rotation: parent.conjugate() * rotation,
            ..original
        }
        .checked()?;
        self.set_local(joint, original.blend(target, weight))
    }
}

impl TwoBone {
    pub const fn new(base: usize, middle: usize, tip: usize) -> Self {
        Self { base, middle, tip }
    }

    /// Aim the tip at a model-space point, bending the middle joint towards
    /// the pole point. Changes only the base and middle local rotations.
    pub fn solve(
        self,
        pose: &mut Pose,
        target: V3,
        pole: V3,
        weight: f32,
    ) -> Result<Reach, String> {
        if !(0.0..=1.0).contains(&weight) || !target.finite() || !pole.finite() {
            return Err("invalid IK weight, target or pole".into());
        }
        let Self { base, middle, tip } = self;
        let joints = &pose.rig.0;
        if joints.get(tip).and_then(|j| j.parent) != Some(middle)
            || joints.get(middle).and_then(|j| j.parent) != Some(base)
        {
            return Err("two-bone IK needs three adjacent joints".into());
        }
        let a = pose.joint_position(base)?;
        let b = pose.joint_position(middle)?;
        let c = pose.joint_position(tip)?;
        let l1 = (b - a).len();
        let l2 = (c - b).len();
        let distance = (target - a).len();
        let extension = l1 + l2;
        if l1 < 1e-6 || l2 < 1e-6 || !extension.is_finite() || !distance.is_finite() {
            return Err("unusable bone length or IK target".into());
        }
        let axis = if distance > 1e-6 {
            (target - a) / distance
        } else {
            (b - a) / l1
        };
        let perpendicular = |v: V3| v - axis * v.dot(axis);
        let mut bend = perpendicular(pole - a);
        if bend.len2() < 1e-10 {
            bend = perpendicular(b - a);
        }
        if bend.len2() < 1e-10 {
            bend = axis.cross(if axis.x.abs() < 0.8 { X } else { Y });
        }
        let reach = distance.clamp((l1 - l2).abs().max(1e-5 * extension), extension);
        let along = 0.5 * (reach + (l1 - l2) * (l1 + l2) / reach);
        let height = ((l1 - along) * (l1 + along)).max(0.).sqrt();
        let upper = axis * along + bend.norm() * height;
        let lower = axis * reach - upper;
        let arm = pose.joint_rotation(base)?;
        let elbow = pose.joint_rotation(middle)?;
        let parent = arm * pose.local[base].rotation.conjugate();
        let delta = between(b - a, upper);
        let next_arm = delta * arm;
        let next_elbow = between(delta.rotate(c - b), lower) * delta * elbow;
        let update = |index: usize, q: Quat| {
            let prev = pose.local[index];
            let solved = Transform {
                rotation: q,
                ..prev
            }
            .checked()?;
            prev.blend(solved, weight).checked()
        };
        let root = update(base, parent.conjugate() * next_arm)?;
        let mid = update(middle, next_arm.conjugate() * next_elbow)?;
        pose.local[base] = root;
        pose.local[middle] = mid;
        pose.dirty = true;
        Ok(Reach {
            end: pose.joint_position(tip)?,
            limited: reach != distance,
        })
    }
}

#[cfg(feature = "constraints")]
mod ground {
    use super::*;
    use crate::{
        constraints::{Anchor, RayHit},
        physics::Physics,
        terrain::Ground,
    };

    /// A stance lock with a short support ray. Use one instance per foot.
    #[derive(Clone, Copy, Debug)]
    pub struct FootPlant {
        pub leg: TwoBone,
        /// Model-space distance from ankle to sole.
        pub sole_height: f32,
        /// Probe range above and below the animated ankle, in world metres.
        pub rise: f32,
        pub drop: f32,
        pub ignore: Option<usize>,
        lock: Option<Anchor>,
    }

    #[derive(Clone, Copy, Debug)]
    pub struct FootContact {
        pub hit: RayHit,
        pub reach: Reach,
    }

    impl FootPlant {
        pub fn new(leg: TwoBone, sole_height: f32) -> Self {
            Self {
                leg,
                sole_height,
                rise: 0.35,
                drop: 0.55,
                ignore: None,
                lock: None,
            }
        }

        pub fn reset(&mut self) {
            self.lock = None;
        }

        /// Plant the ankle onto the support for the current animation frame.
        /// Supply the actor's model-to-world transform and a model-space knee
        /// pole. Blend weight down during swing to unlock the foot.
        pub fn plant(
            &mut self,
            pose: &mut Pose,
            world: &Physics,
            ground: &Ground,
            model: Transform,
            pole: V3,
            weight: f32,
        ) -> Result<Option<FootContact>, String> {
            let model = model.checked()?;
            if !uniform(model.scale)
                || !(0.0..=1.0).contains(&weight)
                || !(0.0..=10.0).contains(&self.sole_height)
                || !(0.001..=100.0).contains(&self.rise)
                || !(0.001..=100.0).contains(&self.drop)
                || !pole.finite()
            {
                return Err("invalid actor scale, foot probe or weight".into());
            }
            if weight == 0. {
                self.reset();
                return Ok(None);
            }
            let tip = self.leg.tip;
            let position = model.matrix().transform(pose.joint_position(tip)?);
            let orient = pose.joint_rotation(tip)?;
            let scan = |p: V3| {
                world
                    .cast_ray(
                        ground,
                        p + Y * self.rise,
                        -Y,
                        self.rise + self.drop,
                        self.ignore,
                    )
                    .filter(|hit| hit.normal.y > 0.35)
            };
            let locked = self
                .lock
                .filter(|_| weight >= 0.5)
                .and_then(|anchor| anchor.position(world))
                .filter(|p| (*p - position).len() < self.rise + self.drop)
                .and_then(scan);
            let Some(hit) = locked.or_else(|| scan(position)) else {
                self.reset();
                return Ok(None);
            };
            let ankle = hit.point + hit.normal * (self.sole_height * model.scale.x);
            let target =
                model.rotation.conjugate().rotate(ankle - model.translation) / model.scale.x;
            let normal = model.rotation.conjugate().rotate(hit.normal);
            let aligned = between(orient.rotate(Y), normal) * orient;
            let reach = self.leg.solve(pose, target, pole, weight)?;
            // Preserve animated yaw even as the knee bends. Blend in sole tilt.
            let rotation = Transform {
                rotation: orient,
                ..Transform::default()
            }
            .blend(
                Transform {
                    rotation: aligned,
                    ..Transform::default()
                },
                weight,
            )
            .rotation;
            pose.orient_joint(tip, rotation, 1.)?;
            self.lock = if weight >= 0.85 || (locked.is_some() && weight >= 0.5) {
                let b = &world.bodies[hit.body];
                #[cfg(feature = "partition")]
                let ephemeral = world.partition_bodies().contains(&hit.body);
                #[cfg(not(feature = "partition"))]
                let ephemeral = false;
                Some(if ephemeral {
                    Anchor::world(hit.point)
                } else {
                    Anchor::new(hit.body, b.q.conjugate().rotate(hit.point - b.p))
                })
            } else {
                None
            };
            Ok(Some(FootContact { hit, reach }))
        }
    }
}
#[cfg(feature = "constraints")]
pub use ground::{FootContact, FootPlant};

#[cfg(test)]
mod tests {
    use super::*;
    fn leg() -> Pose {
        Skeleton::new([
            (
                None,
                Transform {
                    rotation: Quat::axis(Y, 1.2),
                    ..Transform::at(Y * 1.1)
                },
            ),
            (Some(0), Transform::at(ZERO)),
            (Some(1), Transform::at(-Y * 0.52)),
            (Some(2), Transform::at(-Y * 0.52)),
        ])
        .unwrap()
        .pose()
    }

    #[test]
    fn solves_with_rotated_parent_and_preserves_bone_lengths() {
        let mut pose = leg();
        let k = TwoBone::new(1, 2, 3);
        let target = v(0.1, 0.27, 0.07);
        let hit = k.solve(&mut pose, target, -Z, 1.).unwrap();
        assert!(!hit.limited && (hit.end - target).len() < 1e-5);
        let knee = pose.joint_position(2).unwrap();
        assert!(knee.z < -0.15);
        assert!(((knee - hit.end).len() - 0.52).abs() < 1e-5);
        assert!(((knee - Y * 1.1).len() - 0.52).abs() < 1e-5);
        let extended = k.solve(&mut pose, Y * 9., Y, 1.).unwrap();
        assert!(extended.limited && (extended.end - Y * 2.14).len() < 1e-5);
        let folded = k.solve(&mut pose, Y * 1.1, Y, 1.).unwrap();
        assert!((folded.end - Y * 1.1).len() < 0.0001);
        assert!(pose.matrices().is_ok());
    }

    #[test]
    fn invalid_or_zero_weight_ik_preserves_the_pose() {
        let mut pose = leg();
        let saved = pose.locals().to_vec();
        let k = TwoBone::new(1, 2, 3);
        k.solve(&mut pose, ZERO, X, 0.).unwrap();
        assert_eq!(pose.locals(), saved);
        for bad in [
            TwoBone::new(0, 2, 3),
            TwoBone::new(1, 4, 3),
            TwoBone::new(1, 2, 4),
        ] {
            assert!(bad.solve(&mut pose, ZERO, X, 1.).is_err());
        }
        assert!(k.solve(&mut pose, ZERO, X * f32::NAN, 1.).is_err());
        assert_eq!(pose.locals(), saved);
    }

    #[cfg(feature = "constraints")]
    #[test]
    fn stance_tracks_platform_and_releases_during_swing() {
        use crate::{
            physics::{Body, Physics, Shape},
            terrain::{Ground, VOID},
        };
        let mut world = Physics::new();
        let floor = Ground::new(VOID, 0);
        let q = Quat::axis(Z, 0.05);
        let support = world.add(Body::new(1, Y * 0.05, q, Shape::Box(v(1., 0.15, 1.)), 0.));
        let mut pose = leg();
        let mut foot = FootPlant::new(TwoBone::new(1, 2, 3), 0.08);
        let origin = Transform::default();
        let a = foot
            .plant(&mut pose, &world, &floor, origin, -Z, 1.)
            .unwrap()
            .unwrap();
        assert!(!a.reach.limited && a.hit.body == support);
        assert!(pose.joint_rotation(3).unwrap().rotate(Y).dot(q.rotate(Y)) > 0.99999);
        world.bodies[support].p.x += 0.12;
        pose.reset();
        let moving = Transform::at(Z * 0.18);
        let b = foot
            .plant(&mut pose, &world, &floor, moving, -Z, 1.)
            .unwrap()
            .unwrap();
        assert!((b.hit.point - a.hit.point - X * 0.12).len() < 1e-5);
        assert!(
            (moving.translation + b.reach.end - b.hit.point - b.hit.normal * 0.08).len() < 1e-5
        );
        pose.reset();
        assert!(foot
            .plant(&mut pose, &world, &floor, moving, -Z, 0.)
            .unwrap()
            .is_none());
        let next = foot
            .plant(&mut pose, &world, &floor, moving, -Z, 1.)
            .unwrap()
            .unwrap();
        assert!((next.hit.point.z - 0.18).abs() < 1e-5);
    }
}
