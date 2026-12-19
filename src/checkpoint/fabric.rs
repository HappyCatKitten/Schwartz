//! Keep authored grid spacing separate from the current deformation.
//! Rebuild deterministic links, indices and normals on load.
use super::{Anchor, Cloth, ClothConfig, Physics};
use crate::{checkpoint::codec::*, constraints::saved::ClothBudget, math::V3};

fn check_point(p: V3, v: V3) -> Result<()> {
    require(
        within(p, MAX_POSITION) && within(v, 1.0e7),
        "invalid fabric point or velocity",
    )
}
impl Cloth {
    pub(in crate::constraints) fn write_cloth(
        &self,
        out: &mut Writer,
        world: &Physics,
        budget: &mut ClothBudget,
    ) -> Result<()> {
        let c = self.config;
        c.validate()?;
        budget.charge(self.positions.len(), c.substeps, c.iterations)?;
        out.word(self.columns as u32);
        out.word(self.rows as u32);
        for p in self.recipe {
            out.vec(p);
        }
        for n in [
            c.point_mass,
            c.radius,
            c.stretch,
            c.shear,
            c.bend,
            c.damping,
            c.friction,
        ] {
            out.scalar(n);
        }
        out.word(c.substeps);
        out.word(c.iterations);
        out.vec(self.wind);
        out.word(self.contacts as u32);
        for ((&p, &v), &pin) in self.positions.iter().zip(&self.velocities).zip(&self.pins) {
            check_point(p, v)?;
            out.vec(p);
            out.vec(v);
            out.bool(pin.is_some());
            if let Some(anchor) = pin {
                anchor.validate(world)?;
                anchor.write_anchor(out);
            }
        }
        Ok(())
    }
}

impl Physics {
    pub(in crate::constraints) fn read_cloth(
        &mut self,
        r: &mut Reader<'_>,
        budget: &mut ClothBudget,
    ) -> Result<u32> {
        let columns = r.count(16384)?;
        let rows = r.count(16384)?;
        let count = columns * rows;
        require(
            columns >= 2 && rows >= 2 && count <= 16384,
            "invalid fabric dimensions",
        )?;
        let (origin, column, row) = (r.vec()?, r.vec()?, r.vec()?);
        let config = ClothConfig {
            point_mass: r.scalar()?,
            radius: r.scalar()?,
            stretch: r.scalar()?,
            shear: r.scalar()?,
            bend: r.scalar()?,
            damping: r.scalar()?,
            friction: r.scalar()?,
            substeps: r.word()?,
            iterations: r.word()?,
        };
        config.validate()?;
        budget.charge(count, config.substeps, config.iterations)?;
        let wind = r.vec()?;
        let contacts = r.count(count)?;
        // 28 bytes per point, plus an optional anchor. Refuse truncation
        // before allocating any per-particle or per-link storage.
        require(r.0.len() >= count * 28, "truncated fabric particles")?;
        let mut cloth = Cloth::grid(origin, column, row, columns, rows, config)?;
        cloth.set_wind(wind)?;
        cloth.contacts = contacts;
        for i in 0..count {
            let p = r.vec()?;
            let v = r.vec()?;
            check_point(p, v)?;
            cloth.positions[i] = p;
            cloth.velocities[i] = v;
            if r.bool()? {
                cloth.pins[i] = Some(Anchor::read_anchor(r)?);
            }
        }
        cloth.previous.copy_from_slice(&cloth.positions);
        cloth.update_surface();
        // add_cloth also checks every anchor against persistent body IDs.
        self.add_cloth(cloth)
    }
}
