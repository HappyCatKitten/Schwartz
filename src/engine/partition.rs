//! Mount a world without replacing its persistent scene or game actors.
use super::Engine;
use crate::partition::{Asset, Budget, Stream};

impl Engine {
    /// The catalog is resident. Individual cells remain in the backing store
    /// until requested. A failed mount leaves the previous world intact.
    pub fn mount_partition(&mut self, asset: Asset) -> Result<u32, String> {
        self.mount_partition_with_budget(asset, Budget::default())
    }
    pub fn mount_partition_with_budget(
        &mut self,
        asset: Asset,
        budget: Budget,
    ) -> Result<u32, String> {
        self.renderer
            .visibility
            .supports_partition(asset.catalog())?;
        let stream = Stream::with_budget(asset, budget)?;
        #[cfg(feature = "stream_budget")]
        self.check_partition_mount(&stream)?;
        let generation = stream.generation();
        self.unmount_partition();
        #[cfg(feature = "gameplay")]
        if let Some(game) = &mut self.game {
            game.sync_partition(&stream);
        }
        self.world = Some(stream);
        #[cfg(feature = "stream_budget")]
        self.resize_streams();
        self.renderer.invalidate();
        Ok(generation)
    }
    pub fn unmount_partition(&mut self) {
        if self.world.take().is_none() {
            return;
        }
        self.world_detail = 0;
        self.world_advanced = false;
        self.renderer.visibility.clear_partition();
        #[cfg(feature = "gameplay")]
        if let Some(game) = &mut self.game {
            game.set_partition(&[]);
        }
        #[cfg(feature = "radiance")]
        self.renderer.radiance.set_partition(&[]);
        self.renderer.invalidate();
    }
    pub fn partition(&self) -> Option<&Stream> {
        self.world.as_ref()
    }
    pub fn partition_mut(&mut self) -> Option<&mut Stream> {
        self.world.as_mut()
    }
    /// Synchronize once per tick+draw pair. Rendering a paused scene still
    /// accepts completed requests. The ordinary actor arrays never move.
    pub fn update_partition(&mut self) {
        if self.world.is_none() {
            return;
        }
        let eye = self.camera().pos;
        let world = self.world.as_mut().unwrap();
        self.world_advanced = true;
        if !world.update(eye) {
            return;
        }
        let detail = self.world_detail != world.detail_revision();
        self.world_detail = world.detail_revision();
        self.renderer.visibility.sync_partition(world, detail);
        #[cfg(feature = "gameplay")]
        if detail {
            if let Some(game) = &mut self.game {
                game.sync_partition(world);
            }
        }
        #[cfg(feature = "radiance")]
        if detail {
            self.renderer.radiance.set_partition(world.actors());
        }
        // New nearby occluders change the cached shadows, while proxy churn
        // alone can keep the current depth atlas and temporal history.
        if detail {
            self.renderer.invalidate();
        }
    }
    pub fn partition_uses_mesh(&self, slot: u32) -> bool {
        self.world
            .as_ref()
            .is_some_and(|s| s.catalog().custom_slots().binary_search(&slot).is_ok())
    }
}
