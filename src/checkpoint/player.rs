//! Player motor state, including inputs waiting for a fixed simulation tick.
use super::{Camera, Physics, Player};
use crate::checkpoint::codec::*;

impl Player {
    fn check_checkpoint(&self) -> Result<()> {
        let camera = |c: Camera| {
            within(c.pos, MAX_POSITION)
                && c.yaw.abs() <= 1.0e8
                && c.pitch.abs() <= std::f32::consts::PI
                && (1.0..=179.).contains(&c.fov)
        };
        require(
            camera(self.camera)
                && camera(self.spawn)
                && within(self.feet, MAX_POSITION)
                && within(self.velocity, 1.0e6)
                && (-MAX_CLOCK..=0.13).contains(&self.jump_buffer)
                && (-MAX_CLOCK..=0.096).contains(&self.grace)
                && (0.0..=1.0e10).contains(&self.bob)
                && self.visual_y.abs() <= MAX_POSITION,
            "invalid player or camera state",
        )
    }

    pub(crate) fn write_player(&self, out: &mut Writer, world: &Physics) -> Result<()> {
        self.check_checkpoint()?;
        out.camera(self.camera);
        out.camera(self.spawn);
        out.vec(self.feet);
        out.vec(self.velocity);
        for value in [self.grounded, self.flying, self.swimming, self.jumped] {
            out.bool(value);
        }
        for value in [self.jump_buffer, self.grace, self.bob, self.visual_y] {
            out.scalar(value);
        }
        // The extra tag precedes the normal support record only for imported
        // characters. Existing saves retain their exact layout.
        #[cfg(feature = "chaos_character")]
        if self.profile.imported {
            let m = self.profile;
            out.word(3);
            for value in [m.radius, m.half_height, m.eye, m.step, m.slope, m.gravity] {
                out.scalar(value);
            }
        }
        match self.support {
            None => out.word(0),
            Some(i) if world.partition_bodies().contains(&i) => {
                // A streamed index can point to an entirely different shape
                // after the next camera move. Save the surface identity.
                out.word(1);
                out.tag(world.bodies[i].support_tag());
            }
            Some(i) => {
                require(
                    i > 0 && i < world.partition_bodies().start,
                    "missing player support",
                )?;
                out.word(2);
                out.word(i as u32);
            }
        }
        Ok(())
    }

    pub(crate) fn read_player(
        &mut self,
        r: &mut Reader<'_>,
        world: &Physics,
    ) -> Result<Option<u64>> {
        self.camera = r.camera()?;
        self.spawn = r.camera()?;
        self.feet = r.vec()?;
        self.velocity = r.vec()?;
        self.grounded = r.bool()?;
        self.flying = r.bool()?;
        self.swimming = r.bool()?;
        self.jumped = r.bool()?;
        self.jump_buffer = r.scalar()?;
        self.grace = r.scalar()?;
        self.bob = r.scalar()?;
        self.visual_y = r.scalar()?;
        self.check_checkpoint()?;
        self.support = None;
        let support = r.word()?;
        #[cfg(feature = "chaos_character")]
        let support = if support == 3 {
            let mut values = [0.; 6];
            for value in &mut values {
                *value = r.scalar()?;
            }
            self.profile = super::Motor::import(values).ok_or("invalid character settings")?;
            r.word()?
        } else {
            self.profile = super::Motor::STOCK;
            support
        };
        match support {
            0 => Ok(None),
            1 => Ok(Some(r.tag()?)),
            2 => {
                let i = r.word()? as usize;
                require(
                    i > 0 && i < world.partition_bodies().start,
                    "missing player support",
                )?;
                self.support = Some(i);
                Ok(None)
            }
            _ => Err("unknown player support type".into()),
        }
    }
}
