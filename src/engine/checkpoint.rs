use super::Engine;
use crate::{checkpoint, player::Input};

impl Engine {
    /// Save a running game. The renderer and its transient GPU caches stay out
    /// of the file. The application controls where the returned bytes live.
    pub fn save_checkpoint(&self, user: &[u8]) -> Result<Vec<u8>, String> {
        let game = self.game.as_ref().ok_or("start a game before saving")?;
        checkpoint::save(&self.scene, game, self.world.as_ref(), user)
    }

    /// Validate first. On success resume immediately with neutral input, the
    /// restored camera and its current set of resident partition cells.
    pub fn load_checkpoint(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        let restored = checkpoint::restore(
            &self.scene,
            &self.renderer.visibility.environment,
            self.world.as_mut(),
            data,
        )?;
        let camera = restored.game.camera();
        self.input = Input {
            yaw: camera.yaw,
            pitch: camera.pitch,
            ..Input::default()
        };
        self.time = restored.game.state.time;
        self.game = Some(restored.game);
        self.paused = false;
        self.world_advanced = false;
        self.world_detail = 0;
        if let Some(world) = &self.world {
            self.world_detail = world.detail_revision();
            self.world_advanced = true;
            self.renderer.visibility.sync_partition(world, true);
            #[cfg(feature = "radiance")]
            self.renderer.radiance.set_partition(world.actors());
        }
        self.renderer.rewind();
        Ok(restored.user)
    }
}
