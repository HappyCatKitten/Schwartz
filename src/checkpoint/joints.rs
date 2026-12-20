//! Preserve physical rest frames instead of recapturing them at load time.
use super::{Anchor, Joint, JointDesc, JointKind, Physics};
use crate::{checkpoint::codec::*, constraints::saved::MAX_IMPULSE, math::V3};

fn threshold(n: f32) -> Result<f32> {
    require(
        n > 0. && (n <= MAX_IMPULSE || n == f32::INFINITY),
        "invalid fracture threshold",
    )?;
    Ok(if n == f32::INFINITY { 0. } else { n })
}
fn read_limit(r: &mut Reader<'_>) -> Result<f32> {
    let n = r.scalar()?;
    if n == 0. {
        Ok(f32::INFINITY)
    } else {
        threshold(n)
    }
}

impl Joint {
    fn check_snapshot(&self) -> Result<()> {
        let unit = |n: V3| (0.999..=1.001).contains(&n.len2());
        require(
            valid_q(self.relative)
                && unit(self.axis_a)
                && unit(self.axis_b)
                && unit(self.last_axis)
                && within(self.linear.impulse, MAX_IMPULSE)
                && within(self.angular.impulse, MAX_IMPULSE),
            "invalid joint rest frame or impulse",
        )
    }

    pub(in crate::constraints) fn write_joint(
        &self,
        out: &mut Writer,
        world: &Physics,
    ) -> Result<()> {
        #[cfg(feature = "chaos_limits")]
        require(
            self.limits.is_none() && self.motor.is_none(),
            "checkpoints do not yet support imported joint frames or motors",
        )?;
        self.check_snapshot()?;
        let d = self.desc;
        for anchor in [d.a, d.b] {
            anchor.validate(world)?;
            anchor.write_anchor(out);
        }
        match d.kind {
            JointKind::Ball => out.word(0),
            JointKind::Distance(rest) => {
                out.word(1);
                out.scalar(rest);
            }
            JointKind::Rope(rest) => {
                out.word(2);
                out.scalar(rest);
            }
            JointKind::Hinge(axis) => {
                out.word(3);
                out.vec(axis);
            }
            JointKind::Weld => out.word(4),
            #[cfg(feature = "chaos_sliders")]
            JointKind::Slider { axis, travel } => {
                out.word(5);
                out.vec(axis);
                out.bool(travel.is_some());
                if let Some(distance) = travel {
                    out.scalar(distance);
                }
            }
        }
        out.scalar(threshold(d.break_impulse)?);
        out.scalar(threshold(d.break_angular_impulse)?);
        out.bool(self.broken);
        out.quat(self.relative);
        out.vec(self.axis_a);
        out.vec(self.axis_b);
        out.vec(self.last_axis);
        out.vec(self.linear.impulse);
        out.vec(self.angular.impulse);
        Ok(())
    }
}

impl Physics {
    pub(in crate::constraints) fn read_joint(&mut self, r: &mut Reader<'_>) -> Result<u32> {
        let a = Anchor::read_anchor(r)?;
        let b = Anchor::read_anchor(r)?;
        let kind = match r.word()? {
            0 => JointKind::Ball,
            1 => JointKind::Distance(r.scalar()?),
            2 => JointKind::Rope(r.scalar()?),
            3 => JointKind::Hinge(r.vec()?),
            4 => JointKind::Weld,
            #[cfg(feature = "chaos_sliders")]
            5 => JointKind::Slider {
                axis: r.vec()?,
                travel: if r.bool()? { Some(r.scalar()?) } else { None },
            },
            _ => return Err("unknown saved joint kind".into()),
        };
        let desc = JointDesc {
            a,
            b,
            kind,
            break_impulse: read_limit(r)?,
            break_angular_impulse: read_limit(r)?,
        };
        let id = self.add_joint(desc)?;
        let joint = self.constraints.joints.get_mut(id).unwrap();
        joint.broken = r.bool()?;
        joint.relative = r.quat()?;
        joint.axis_a = r.vec()?;
        joint.axis_b = r.vec()?;
        joint.last_axis = r.vec()?;
        joint.linear.impulse = r.vec()?;
        joint.angular.impulse = r.vec()?;
        joint.check_snapshot()?;
        Ok(id)
    }
}
