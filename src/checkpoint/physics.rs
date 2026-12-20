//! The scene owns shapes and inertia. Save mutable body state plus the
//! broad-phase permutation to keep ties between touching bodies stable.
use super::{Body, Physics, Shape, STATIC};
use crate::checkpoint::codec::*;

const MAX_BODIES: usize = 262_144;
const MAX_ORDER: usize = 131_072;

impl Body {
    fn shape_tag(&self, h: &mut Tag) {
        match self.shape {
            Shape::Sphere(r) => {
                h.word(1);
                h.scalar(r);
            }
            #[cfg(feature = "chaos_capsules")]
            Shape::Capsule(r, half) => {
                h.word(3);
                h.scalar(r);
                h.scalar(half);
            }
            Shape::Box(e) => {
                h.word(2);
                h.vec(e);
            }
        }
    }

    pub(crate) fn support_tag(&self) -> u64 {
        let mut h = Tag::default();
        self.shape_tag(&mut h);
        h.vec(self.p);
        h.quat(self.q);
        h.scalar(self.friction);
        h.scalar(self.restitution);
        h.word(u32::from(self.enabled));
        h.0
    }

    fn check_motion(&self) -> Result<()> {
        require(
            within(self.p, MAX_POSITION)
                && valid_q(self.q)
                && within(self.velocity, 1.0e6)
                && within(self.spin, 1.0e6)
                && (0.0..=4.0).contains(&self.friction)
                && (0.0..=1.0).contains(&self.restitution)
                && self.sleep <= 50
                && (self.dynamic() || self.sleep == 0),
            "invalid rigid-body motion, surface or sleep counter",
        )
    }

    fn write_motion(&self, out: &mut Writer) -> Result<()> {
        self.check_motion()?;
        out.vec(self.p);
        out.quat(self.q);
        out.vec(self.velocity);
        out.vec(self.spin);
        out.scalar(self.friction);
        out.scalar(self.restitution);
        out.word(self.sleep.into());
        out.bool(self.enabled);
        Ok(())
    }

    fn read_motion(&mut self, r: &mut Reader<'_>) -> Result<()> {
        self.p = r.vec()?;
        self.q = r.quat()?;
        self.velocity = r.vec()?;
        self.spin = r.vec()?;
        self.friction = r.scalar()?;
        self.restitution = r.scalar()?;
        self.sleep = r.count(50)? as u16;
        self.enabled = r.bool()?;
        self.check_motion()?;
        self.bounds();
        Ok(())
    }
}

impl Physics {
    fn checkpoint_layout(&self) -> Result<u64> {
        let end = self.partition_bodies().start;
        require(
            end > 0
                && end <= MAX_BODIES
                && self.order.len() <= MAX_ORDER
                && self.actor_indices.len() == self.order.len(),
            "unsupported persistent body count",
        )?;
        let mut h = Tag::default();
        h.word(end as u32);
        for b in &self.bodies[..end] {
            h.word(b.actor as u32);
            if b.actor == STATIC {
                // Landscape bodies are indexed in a spatial grid at startup.
                // Verify those inputs rather than changing the grids in place.
                h.tag(b.support_tag());
            } else {
                b.shape_tag(&mut h);
                h.scalar(b.inv_mass);
            }
        }
        h.word(self.moving.len() as u32);
        for &idx in &self.moving {
            h.word(idx as u32);
        }
        Ok(h.0)
    }

    fn check_impact(&self) -> Result<()> {
        require(
            (0.0..=1.0e9).contains(&self.strongest_impact)
                && within(self.impact_position, MAX_POSITION),
            "invalid impact data",
        )
    }

    pub(crate) fn write_physics(&self, out: &mut Writer) -> Result<()> {
        out.tag(self.checkpoint_layout()?);
        self.check_impact()?;
        out.scalar(self.strongest_impact);
        out.vec(self.impact_position);
        out.word(self.order.len() as u32);
        for (&idx, &priority) in self.actor_indices.iter().zip(&self.order) {
            let b = self.bodies.get(idx).ok_or("missing persistent body")?;
            out.word(priority as u32);
            b.write_motion(out)?;
        }
        Ok(())
    }

    pub(crate) fn read_physics(&mut self, r: &mut Reader<'_>) -> Result<()> {
        require(
            r.tag()? == self.checkpoint_layout()?,
            "checkpoint collider layout or landscape differs",
        )?;
        self.strongest_impact = r.scalar()?;
        self.impact_position = r.vec()?;
        self.check_impact()?;
        let count = r.count(MAX_ORDER)?;
        require(count == self.actor_indices.len(), "wrong rigid-body count")?;
        let mut remaining = vec![false; self.partition_bodies().start];
        for &index in &self.actor_indices {
            remaining[index] = true;
        }
        for (&idx, priority) in self.actor_indices.iter().zip(&mut self.order) {
            let id = r.word()? as usize;
            let available = remaining.get_mut(id).ok_or("unknown body in broad phase")?;
            require(*available, "invalid or duplicate body in broad phase")?;
            *available = false;
            *priority = id;
            self.bodies[idx].read_motion(r)?;
        }
        Ok(())
    }
}
