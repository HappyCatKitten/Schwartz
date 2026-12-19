//! Identity and links come from the scene. Only timers are play state.
use super::{Gallery, GateLights};
use crate::checkpoint::codec::*;

impl Gallery {
    pub(in crate::runtime) fn write_plates(&self, out: &mut Writer) -> Result<()> {
        out.word(self.plates.len() as u32);
        for plate in &self.plates {
            out.instant(plate.struck)?;
        }
        Ok(())
    }
    pub(in crate::runtime) fn read_plates(&mut self, r: &mut Reader<'_>, now: f32) -> Result<()> {
        require(
            r.word()? as usize == self.plates.len(),
            "wrong target gallery",
        )?;
        for plate in &mut self.plates {
            plate.struck = r.instant()?;
            require(
                plate.struck.is_none_or(|t| t <= now),
                "target hit in the future",
            )?;
        }
        Ok(())
    }
}

impl GateLights {
    pub(in crate::runtime) fn write_gate(&self, out: &mut Writer) -> Result<()> {
        out.instant(self.ready)?;
        out.instant(self.opened)
    }
    pub(in crate::runtime) fn read_gate(&mut self, r: &mut Reader<'_>, now: f32) -> Result<()> {
        self.ready = r.instant()?;
        self.opened = r.instant()?;
        require(
            self.ready.is_none_or(|t| t <= now) && self.opened.is_none_or(|t| t <= now),
            "gate animation in the future",
        )
    }
}
