//! Keep transforms and culling packets for unchanged city blocks. An array
//! of optional handles costs one pointer per directory entry. Only the live
//! cells own a field. The visibility order comes from the stream's BVH.
use super::{instancing::Field, *};
use crate::partition::city::Stream;

struct Cell {
    revision: u32,
    epoch: u64,
    field: Field,
}

#[derive(Default)]
pub(super) struct City {
    cells: Vec<Option<Box<Cell>>>,
    live: Vec<usize>,
    spare: Vec<usize>,
    epoch: u64,
    pub count: usize,
    pub movers: Field,
}

impl City {
    pub(super) fn collect(
        &self,
        f: &Frustum,
        eye: V3,
        view: View,
        quality: u32,
        geometry: &[Geometry],
        batches: &mut [Vec<Instance>],
    ) {
        if !matches!(view, View::SunNear | View::SunFar) && self.movers.len() != 0 {
            self.movers.collect(
                f,
                eye,
                view,
                quality,
                geometry,
                batches,
                #[cfg(feature = "virtual_geometry")]
                |_, _, _, _| false,
            );
        }
        if view == View::MovingShadow {
            return;
        }
        for &id in &self.live {
            let cell = self.cells[id].as_ref().unwrap();
            cell.field.collect(
                f,
                eye,
                view,
                quality,
                geometry,
                batches,
                #[cfg(feature = "virtual_geometry")]
                |_, _, _, _| false,
            );
        }
    }
}

impl Visibility {
    /// Call after committing uploads and releasing unused slots. A city owns
    /// its geometry slots until clear_custom() installs a different world.
    pub fn sync_city(&mut self, stream: &mut Stream) -> Result<bool, &'static str> {
        let c = &mut self.city;
        stream.update_moving(|data| {
            c.movers = Field::build(&self.geometry, data, false)?;
            Ok(())
        })?;
        c.epoch = c.epoch.wrapping_add(1);
        c.spare.clear();
        let mut scratch = vec![];
        // Construct changed cells separately so a rejected record cannot
        // invalidate the fields still used by the current frame.
        let mut replacements = vec![];
        let mut changed_detail = false;
        let changed = stream.publish(|id, batch| {
            let revision = batch.revision();
            if c.cells.len() <= id {
                c.cells.resize_with((id + 1).next_power_of_two(), || None);
            }
            let slot = &mut c.cells[id];
            if let Some(old) = slot.as_mut().filter(|v| v.revision == revision) {
                old.epoch = c.epoch;
            } else {
                scratch.clear();
                batch.append(&mut scratch);
                let field = Field::build(&self.geometry, &scratch, true)?;
                changed_detail |= revision != 0 || slot.is_some();
                replacements.push((
                    id,
                    Box::new(Cell {
                        revision,
                        epoch: c.epoch,
                        field,
                    }),
                ));
            }
            c.spare.push(id);
            Ok(())
        })?;
        if !changed {
            return Ok(false);
        }
        let rebuilt = !replacements.is_empty();
        for (id, cell) in replacements {
            c.cells[id] = Some(cell);
        }
        let removed = c.live.len() != c.spare.len();
        for &id in &c.live {
            let slot = &mut c.cells[id];
            if slot.as_ref().is_some_and(|v| v.epoch != c.epoch) {
                changed_detail |= slot.take().unwrap().revision != 0;
            }
        }
        std::mem::swap(&mut c.live, &mut c.spare);
        c.count = stream.stats().instances;
        #[cfg(feature = "shadows")]
        if changed_detail {
            self.custom_changed = true;
        }
        Ok(rebuilt || removed || changed_detail)
    }
}
