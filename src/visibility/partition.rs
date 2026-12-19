//! Separate static indices keep persistent actor IDs, pickups and projectile
//! pools independent of the order in which the streamed cells arrive.
use super::*;
use crate::partition::{Catalog, Stream};
use std::collections::BTreeMap;

pub const OWNER_CELL: u32 = 60005;
pub const OWNER_PROXY: u32 = 60006;

#[derive(Default)]
pub(super) struct Group {
    pub items: Vec<Item>,
    pub index: Index,
}
#[derive(Default)]
pub(super) struct Batches {
    pub near: Group,
    pub far: Group,
    pub tags: BTreeMap<u32, u32>,
}
impl Visibility {
    /// Validate dependencies before releasing the previous stream.
    pub(crate) fn supports_partition(&self, catalog: &Catalog) -> Result<(), String> {
        for id in 0..=BARREL {
            if catalog.primitive_mask() & (1 << id) != 0 && !self.supports(id) {
                return Err(format!("Missing primitive module for world kind {id}"));
            }
        }
        for &s in catalog.custom_slots() {
            if !self.supports(CUSTOM + s) || self.world.tags.get(&s).copied() != catalog.mesh_tag(s)
            {
                return Err(format!("Missing or mismatched mesh in partition slot {s}"));
            }
        }
        Ok(())
    }
    fn set_group(&mut self, actors: &[Actor], proxy: bool) {
        let group = if proxy {
            &mut self.world.far
        } else {
            &mut self.world.near
        };
        let mut items = std::mem::take(&mut group.items);
        items.clear();
        items.reserve(actors.len());
        let owner = if proxy { OWNER_PROXY } else { OWNER_CELL };
        for a in actors {
            self.ensure(a.kind);
            let matrix = M4::trs(a.pos, Quat::euler(a.rot), a.size);
            items.push(self.item(
                a.kind,
                matrix,
                a.size,
                a.mat,
                owner,
                proxy || a.flags & NO_SHADOW != 0,
            ));
        }
        // The stream already publishes actors in coherent signed cell order.
        // Leave this order intact for deterministic draw ordering across hosts.
        let group = if proxy {
            &mut self.world.far
        } else {
            &mut self.world.near
        };
        group.index.rebuild(&items, |i| Bounds {
            center: i.center,
            radius: i.radius,
        });
        group.items = items;
    }
    pub(crate) fn sync_partition(&mut self, stream: &Stream, detail: bool) {
        if detail {
            self.set_group(stream.actors(), false);
            #[cfg(feature = "shadows")]
            {
                self.custom_changed = true;
            }
        }
        self.set_group(stream.proxies(), true);
    }
    pub(crate) fn clear_partition(&mut self) {
        self.world.near = Group::default();
        self.world.far = Group::default();
        #[cfg(feature = "shadows")]
        {
            self.custom_changed = true;
        }
    }
    pub fn partition_counts(&self) -> (usize, usize) {
        (self.world.near.items.len(), self.world.far.items.len())
    }
}
