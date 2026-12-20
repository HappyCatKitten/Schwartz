//! The host-facing runtime. A level can be driven by a user, an automated
//! replay, a photo camera or a game written against the Rust API.
use crate::math::*;
#[cfg(feature = "gameplay")]
use crate::player::Input;
use crate::render::{Options, Renderer};
#[cfg(feature = "gameplay")]
use crate::runtime::Game;
use crate::scene::{Camera, Scene};

#[cfg(feature = "checkpoint")]
mod checkpoint;
#[cfg(feature = "partition")]
mod partition;
pub struct Engine {
    #[cfg(feature = "partition")]
    world: Option<crate::partition::Stream>,
    #[cfg(feature = "partition")]
    world_detail: u64,
    #[cfg(feature = "partition")]
    world_advanced: bool,
    pub scene: Scene,
    pub renderer: Renderer,
    pub options: Options,
    pub time: f32,
    #[cfg(feature = "gameplay")]
    pub game: Option<Game>,
    pub paused: bool,
    #[cfg(feature = "gameplay")]
    pub input: Input,
    /// Suppress cosmetic gait motion without altering simulation or saves.
    #[cfg(feature = "gameplay")]
    pub reduced_motion: bool,
}
impl Engine {
    pub fn new(mut scene: Scene) -> Self {
        let renderer = Renderer::new(&mut scene);
        Self {
            scene,
            renderer,
            #[cfg(feature = "partition")]
            world: None,
            #[cfg(feature = "partition")]
            world_detail: 0,
            #[cfg(feature = "partition")]
            world_advanced: false,
            options: Options::default(),
            time: 0.,
            #[cfg(feature = "gameplay")]
            game: None,
            paused: false,
            #[cfg(feature = "gameplay")]
            input: Input::default(),
            #[cfg(feature = "gameplay")]
            reduced_motion: false,
        }
    }
    /// Associate a streamed mesh with custom actors of kind CUSTOM + slot.
    /// A failed mount leaves the old slot and all other actors intact.
    #[cfg(feature = "virtual_geometry")]
    pub fn mount_geometry(
        &mut self,
        slot: u32,
        asset: crate::virtual_geometry::Asset,
    ) -> Result<u32, String> {
        #[cfg(feature = "partition")]
        if self.partition_uses_mesh(slot) {
            return Err("Mesh slot in use by streamed cells".into());
        }
        let (generation, _root) = self.renderer.visibility.mount(slot, asset)?;
        #[cfg(feature = "radiance")]
        self.renderer
            .radiance
            .custom(crate::scene::kind::CUSTOM + slot, &_root);
        self.renderer.invalidate();
        Ok(generation)
    }
    pub fn load(&mut self, scene: Scene) {
        self.stop();
        #[cfg(feature = "partition")]
        self.unmount_partition();
        #[cfg(feature = "texture_stream")]
        self.unmount_texture();
        #[cfg(feature = "reflection_maps")]
        self.clear_reflection_maps();
        #[cfg(feature = "weather")]
        {
            self.renderer.weather = crate::weather::Weather::from_settings(&scene.settings);
        }
        self.scene = scene;
        self.renderer.visibility.clear_custom();
        #[cfg(feature = "radiance")]
        self.renderer.radiance.clear_custom();
        self.renderer.update_scene(&mut self.scene, true);
        self.time = 0.;
    }
    #[cfg(feature = "gameplay")]
    pub fn start(&mut self, fly: bool) {
        self.game = Some(Game::new(
            &self.scene,
            &self.renderer.visibility.environment,
            fly,
        ));
        #[cfg(feature = "partition")]
        if let (Some(world), Some(game)) = (&self.world, &mut self.game) {
            game.sync_partition(world);
        }
        let c = self.camera();
        self.input = Input {
            yaw: c.yaw,
            pitch: c.pitch,
            ..Input::default()
        };
        self.paused = false;
        self.renderer.invalidate();
    }
    pub fn stop(&mut self) {
        #[cfg(feature = "gameplay")]
        {
            self.game = None;
        }
        self.paused = false;
        self.renderer.invalidate();
    }
    pub fn playing(&self) -> bool {
        #[cfg(feature = "gameplay")]
        {
            self.game.is_some()
        }
        #[cfg(not(feature = "gameplay"))]
        {
            false
        }
    }
    pub fn camera(&self) -> Camera {
        #[cfg(not(feature = "gameplay"))]
        {
            self.scene.camera
        }
        #[cfg(feature = "gameplay")]
        {
            self.game.as_ref().map_or(self.scene.camera, |game| {
                let mut camera = game.camera();
                if self.reduced_motion && game.player.grounded && !game.player.flying {
                    camera.pos.y = game.player.visual_y;
                }
                camera
            })
        }
    }
    pub fn tick(&mut self, dt: f32) {
        if self.paused {
            return;
        }
        #[cfg(feature = "partition")]
        self.update_partition();
        self.time += dt.clamp(0., 0.15);
        #[cfg(feature = "gameplay")]
        {
            if let Some(game) = &mut self.game {
                game.tick(&self.scene, dt, self.input);
            }
            self.input = Input {
                jump: false,
                interact: false,
                throw_ball: false,
                respawn: false,
                fly_toggle: false,
                ..self.input
            };
        }
    }
    /// Restart the visual clock. Call before a deterministic capture, or
    /// start a new game to restart the physics clock as well.
    pub fn rewind_effects(&mut self) {
        self.time = 0.;
        self.renderer.rewind();
    }
    pub fn draw(&mut self) {
        self.draw_with(|_| {});
    }

    /// Append transient instances or skinned characters just before culling.
    /// The callback runs once even if shadows and reflections need more views.
    pub fn draw_with(&mut self, prepare: impl FnOnce(&mut crate::visibility::Visibility)) {
        #[cfg(feature = "partition")]
        {
            if !self.world_advanced {
                self.update_partition();
            }
            self.world_advanced = false;
        }
        let camera = self.camera();
        #[cfg(feature = "radiance")]
        self.renderer
            .radiance
            .ground(&self.scene.ground, camera.pos);
        #[cfg(feature = "gameplay")]
        let (actors, transforms, hidden) = match self.game.as_ref() {
            Some(g) => (
                g.actors.as_slice(),
                g.transforms.as_slice(),
                g.hidden.as_slice(),
            ),
            None => (self.scene.actors.as_slice(), &[][..], &[][..]),
        };
        #[cfg(feature = "gameplay")]
        self.renderer.impacts(self.game.as_ref());
        #[cfg(not(feature = "gameplay"))]
        let (actors, transforms, hidden) = (self.scene.actors.as_slice(), &[][..], &[][..]);
        self.renderer.render(
            crate::render::RenderInput {
                settings: &self.scene.settings,
                actors,
                camera: &camera,
                time: self.time,
                transforms,
                hidden,
                options: self.options,
            },
            prepare,
        );
    }
    pub fn telemetry(&self, b: &mut [f32]) {
        let s = self.renderer.stats;
        b[..8].copy_from_slice(&[
            s.draws as f32,
            s.triangles as f32,
            s.visible as f32,
            s.objects as f32,
            s.main_triangles as f32,
            s.passes as f32,
            s.width as f32,
            s.height as f32,
        ]);
        let c = self.camera();
        b[8..14].copy_from_slice(&c.encode());
        b[14] = self.time;
        b[15] = self.playing() as u32 as f32;
        let (proj, inv) = c.matrices(s.width as f32 / s.height.max(1) as f32, [0., 0.]);
        b[16..32].copy_from_slice(&proj.0);
        b[32..48].copy_from_slice(&inv.0);
        b[48..64].fill(0.);
        #[cfg(feature = "gameplay")]
        if let Some(game) = &self.game {
            let state = game.state;
            let player = &game.player;
            b[48..64].copy_from_slice(&[
                state.collected as f32,
                state.total as f32,
                state.completed as u32 as f32,
                state.near_switch as f32,
                state.events as f32,
                game.elapsed(),
                state.thrown as f32,
                player.flying as u32 as f32,
                player.grounded as u32 as f32,
                player.swimming as u32 as f32,
                player.velocity.len(),
                game.physics.contact_count() as f32,
                game.physics.moving.len() as f32,
                state.has_goal as u32 as f32,
                player.feet.y,
                game.course as u32 as f32,
            ]);
        }
    }
}

/// A reproducible orbit with both near-field parallax and changes in visibility.
pub fn benchmark_pose(start: Camera, phase: f32) -> Camera {
    let a = phase * TAU;
    let [right, _, back] = start.axes();
    let mut cam = start;
    let focus = start.pos - back * 24.;
    cam.pos += right * (5.2 * a.sin()) + Y * ((1. - a.cos()) * 2.7) - back * (3.6 * (1. - a.cos()));
    let mut pose = Camera::new(cam.pos, focus, start.fov);
    pose.yaw += 0.12 * (a * 2.).sin();
    pose
}
