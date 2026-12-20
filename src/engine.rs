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
#[cfg(feature = "stream_budget")]
mod streaming;
pub struct Engine {
    #[cfg(feature = "stream_budget")]
    streaming: crate::stream_budget::Pool,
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
            #[cfg(feature = "stream_budget")]
            streaming: Default::default(),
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
        #[cfg(feature = "stream_budget")]
        self.check_geometry_mount(slot, &asset)?;
        let (generation, _root) = self.renderer.visibility.mount(slot, asset)?;
        #[cfg(feature = "stream_budget")]
        self.resize_streams();
        #[cfg(feature = "radiance")]
        self.renderer
            .radiance
            .custom(crate::scene::kind::CUSTOM + slot, &_root);
        self.renderer.invalidate();
        Ok(generation)
    }
    /// Install a virtual near tier for a painted mesh without replacing
    /// the conventional base, medium detail or actor geometry.
    #[cfg(all(feature = "virtual_geometry", feature = "instancing"))]
    pub fn mount_detail_geometry(
        &mut self,
        slot: u32,
        asset: crate::virtual_geometry::Asset,
    ) -> Result<u32, String> {
        #[cfg(feature = "stream_budget")]
        self.check_geometry_mount(slot, &asset)?;
        let generation = self
            .renderer
            .visibility
            .mount_detail_geometry(slot, asset)?;
        #[cfg(feature = "stream_budget")]
        self.resize_streams();
        self.renderer.invalidate();
        Ok(generation)
    }
    pub fn load(&mut self, scene: Scene) {
        self.stop();
        #[cfg(feature = "contact_shadows")]
        {
            self.renderer.contact.patches.clear();
            self.renderer.contact.stats = Default::default();
        }
        #[cfg(feature = "partition")]
        self.unmount_partition();
        #[cfg(feature = "texture_stream")]
        self.unmount_texture();
        #[cfg(feature = "reflection_maps")]
        self.clear_reflection_maps();
        #[cfg(feature = "surface_cache")]
        self.clear_surface_cache();
        #[cfg(feature = "weather")]
        {
            self.renderer.weather = crate::weather::Weather::from_settings(&scene.settings);
        }
        #[cfg(feature = "tiled_lights")]
        self.renderer.grid.clear_profiles();
        self.scene = scene;
        self.renderer.visibility.clear_custom();
        #[cfg(feature = "radiance")]
        self.renderer.radiance.clear_custom();
        self.renderer.update_scene(&mut self.scene, true);
        self.time = 0.;
    }
    #[cfg(feature = "gameplay")]
    pub fn start(&mut self, fly: bool) {
        #[cfg(feature = "chaos_cloth")]
        if let Some(game) = &mut self.game {
            game.draw_panels(&mut self.renderer.visibility, true);
        }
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
        #[cfg(feature = "chaos_cloth")]
        if let Some(game) = &mut self.game {
            game.draw_panels(&mut self.renderer.visibility, true);
        }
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
        #[cfg(feature = "stream_budget")]
        self.begin_streams();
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
    /// Leaf transmission, motion, gust speed and alpha edge strength, each
    /// in 0..=3. `None` restores the original vegetation rendering.
    #[cfg(feature = "canopy")]
    pub fn set_canopy(&mut self, settings: Option<[f32; 4]>) -> Result<(), &'static str> {
        let mut next = settings.unwrap_or_default();
        if !next.iter().all(|v| (0.0..=3.).contains(v)) {
            return Err("Invalid canopy settings");
        }
        if next[0] == 0. && next[1] == 0. && next[3] == 0. {
            next = [0.; 4];
        }
        if self.renderer.canopy != next {
            self.renderer.canopy = next;
            // Leaf position and coverage also affect cached shadows.
            self.renderer.invalidate();
        }
        Ok(())
    }

    /// Amplitude gain, heading rotation, speed gain, optional time (-1 for
    /// the engine clock), then direction XZ and A, lambda, omega, steepness
    /// for each wave train, followed by foam gain, roughness and clarity.
    /// None restores the original ocean.
    #[cfg(feature = "swell")]
    pub fn set_swell(&mut self, settings: Option<[f32; 19]>) -> Result<(), &'static str> {
        use crate::swell::{Swell, Wave};
        let next = if let Some(p) = settings {
            let wave = |i: usize| Wave {
                direction: [p[i], p[i + 1]],
                amplitude: p[i + 2],
                wavelength: p[i + 3],
                speed: p[i + 4],
                steepness: p[i + 5],
            };
            let preset = Swell {
                amplitude: p[0],
                direction: p[1],
                speed: p[2],
                waves: [wave(4), wave(10)],
            };
            if !preset.valid()
                || !(0.0..=2.54).contains(&p[16])
                || !(0.0..=1.).contains(&p[17])
                || !(0.0..=1.).contains(&p[18])
                || !(p[3] == -1. || (0.0..=1e6).contains(&p[3]))
            {
                return Err("Invalid swell settings");
            }
            Some((preset, p[3], [p[16], p[17], p[18]]))
        } else {
            None
        };
        let old = self.renderer.swell;
        if old != next {
            self.renderer.reset |=
                match (old, next) {
                    (Some((a, t, _)), Some((b, s, _))) => {
                        a.waves.iter().zip(b.waves).any(|(x, y)| {
                            x.direction != y.direction || x.wavelength != y.wavelength
                        }) || (a.amplitude - b.amplitude).abs() > 0.25
                            || (a.direction - b.direction).abs() > 0.25
                            || (t - s).abs() > 0.25
                            || (t < 0.) != (s < 0.)
                    }
                    _ => true,
                };
            self.renderer.swell = next;
        }
        Ok(())
    }

    /// Origin XZ, heading, speed, half-beam and four older stern positions
    /// sampled at regular intervals. Null clears the wake without resetting waves.
    #[cfg(feature = "buoyancy")]
    pub fn set_wake(&mut self, settings: Option<[f32; 13]>) -> Result<(), &'static str> {
        self.renderer.wake = match settings {
            Some(p) => crate::buoyancy::pack_wake(p)?,
            None => [[0; 4]; 2],
        };
        Ok(())
    }

    /// Relative elevation and water motion at a horizontal world point.
    /// A time of -1 uses the same snapshot as the renderer.
    #[cfg(feature = "swell")]
    pub fn sample_swell(&self, x: f32, z: f32, seconds: f32) -> Option<crate::swell::Sample> {
        if !(-1e6..=1e6).contains(&x)
            || !(-1e6..=1e6).contains(&z)
            || !(seconds == -1. || (0.0..=1e6).contains(&seconds))
        {
            return None;
        }
        let (preset, time, _) = self.renderer.swell?;
        let clock = if seconds >= 0. {
            seconds
        } else if time >= 0. {
            time
        } else {
            self.time
        };
        Some(preset.sample(x, z, clock))
    }

    /// Set the centre and radius of a world-space satellite. The stellar
    /// lighting pass draws it when a star is active. None removes it.
    #[cfg(feature = "satellite")]
    pub fn set_satellite(&mut self, settings: Option<[f32; 4]>) -> Result<(), &'static str> {
        if let Some([x, y, z, radius]) = settings {
            if ![x, y, z].iter().all(|v| (-1e6..=1e6).contains(v))
                || !(0.01..=1e5).contains(&radius)
            {
                return Err("Invalid satellite");
            }
        }
        let next = settings.unwrap_or_default();
        self.renderer.reset |= self.renderer.satellite != next;
        self.renderer.satellite = next;
        Ok(())
    }

    /// Origin and radius, brightness, corona, starlight, magnetic activity,
    /// seconds (-1 for engine time), collector output, rotation in radians
    /// and dust density. None restores the terrestrial sky.
    #[cfg(feature = "stellar")]
    pub fn set_stellar(&mut self, settings: Option<[f32; 12]>) -> Result<(), &'static str> {
        let next = if let Some(
            [x, y, z, r, power, corona, stars, activity, time, output, rotation, dust],
        ) = settings
        {
            if ![x, y, z].iter().all(|v| (-1e6..=1e6).contains(v))
                || !(0.01..=1e5).contains(&r)
                || !(time == -1. || (0.0..=1e6).contains(&time))
                || !(-1e5..=1e5).contains(&rotation)
                || ![power, corona, stars, activity, output, dust]
                    .iter()
                    .all(|v| (0.0..=8.).contains(v))
            {
                return Err("Invalid stellar settings");
            }
            [
                [x, y, z, r],
                [power, corona, stars, activity],
                [time, output, rotation, dust],
            ]
        } else {
            [[0.; 4]; 3]
        };
        if self.renderer.stellar != next {
            self.renderer.reset |= self.renderer.stellar[0] != next[0];
            self.renderer.stellar = next;
        }
        Ok(())
    }

    /// Scattering strength, aerosol, anisotropy, layer height in metres,
    /// XZ wind in m/s, turbulence and shadow density. Zero strength or
    /// `None` leaves the original shafts and mist unchanged.
    #[cfg(feature = "aerial")]
    pub fn set_aerial(&mut self, settings: Option<[f32; 8]>) -> Result<(), &'static str> {
        let mut next = [[0.; 4]; 2];
        if let Some([strength, aerosol, g, height, x, z, turbulence, shadows]) = settings {
            if ![strength, aerosol, turbulence, shadows]
                .iter()
                .all(|v| (0.0..=3.).contains(v))
                || !(0.0..=0.95).contains(&g)
                || !(1.0..=5000.).contains(&height)
                || !(-20.0..=20.).contains(&x)
                || !(-20.0..=20.).contains(&z)
            {
                return Err("Invalid aerial settings");
            }
            if strength > 0. {
                next = [[strength, aerosol, g, height], [x, z, turbulence, shadows]];
            }
        }
        if self.renderer.aerial != next {
            self.renderer.aerial = next;
            self.renderer.reset = true;
        }
        Ok(())
    }

    /// Settings are key, minimum EV, maximum EV, metering strength, brighten
    /// and darken rates, grade, warmth, tint and toe. `None` restores the
    /// classic output. Changes cut temporal history and persist across levels.
    #[cfg(feature = "exposure")]
    pub fn set_exposure(&mut self, settings: Option<[f32; 10]>) -> Result<(), &'static str> {
        self.set_graded_exposure(settings, [[0.; 3]; 3])
    }
    /// RGB offsets in stops, in order of shadows, midtones and highlights.
    #[cfg(feature = "exposure")]
    pub fn set_graded_exposure(
        &mut self,
        settings: Option<[f32; 10]>,
        balance: [[f32; 3]; 3],
    ) -> Result<(), &'static str> {
        use crate::render::exposure::Config;
        let next = match settings {
            Some(values) => Config::new(values)
                .and_then(|v| v.with_balance(balance))
                .ok_or("Invalid exposure settings")?,
            None => Config::default(),
        };
        if self.renderer.exposure != next {
            self.renderer.exposure = next;
            self.renderer.reset = true;
        }
        Ok(())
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
        #[cfg(feature = "stream_budget")]
        if !self.streaming.advanced {
            self.begin_streams();
        }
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
        #[cfg(feature = "chaos_cloth")]
        if let Some(game) = &mut self.game {
            game.draw_panels(&mut self.renderer.visibility, false);
        }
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
        self.renderer.render_world(
            #[cfg(feature = "partition")]
            self.world.as_ref(),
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
        #[cfg(feature = "stream_budget")]
        self.finish_streams();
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

#[cfg(all(test, feature = "canopy", not(feature = "desktop")))]
#[test]
fn canopy_updates_preserve_valid_state_and_refresh_shadows() {
    let scene = || Scene::blank(crate::terrain::STAGE, 0);
    let mut e = Engine::new(scene());
    assert_eq!(e.renderer.canopy, [0.; 4]);
    e.renderer.reset = false;
    e.renderer.invalidate_sun = false;
    let values = [1., 0.5, 0., 3.];
    e.set_canopy(Some(values)).unwrap();
    assert!(e.renderer.reset && e.renderer.invalidate_sun);
    e.renderer.reset = false;
    e.renderer.invalidate_sun = false;
    e.set_canopy(Some(values)).unwrap();
    for bad in [f32::NAN, f32::INFINITY, -0.1, 3.1] {
        assert!(e.set_canopy(Some([bad; 4])).is_err());
    }
    assert!(!e.renderer.reset && !e.renderer.invalidate_sun);
    e.load(scene());
    assert_eq!(e.renderer.canopy, values);
    e.set_canopy(Some([0., 0., 1., 0.])).unwrap();
    assert_eq!(e.renderer.canopy, [0.; 4]);
    e.set_canopy(Some(values)).unwrap();
    e.set_canopy(None).unwrap();
    assert_eq!(e.renderer.canopy, [0.; 4]);
}

#[cfg(all(test, feature = "satellite", not(feature = "desktop")))]
#[test]
fn satellite_changes_invalidate_history_only_after_validation() {
    let mut e = Engine::new(Scene::blank(crate::terrain::VOID, 0));
    let orbit = [-48.8, 92.67, 160.91, 13.];
    e.renderer.reset = false;
    e.set_satellite(Some(orbit)).unwrap();
    assert!(e.renderer.reset);
    e.renderer.reset = false;
    e.set_satellite(Some(orbit)).unwrap();
    for invalid in [
        [f32::NAN, 1., 1., 1.],
        [1., 2., 3., 0.],
        [1., 2., 3., f32::INFINITY],
    ] {
        assert!(e.set_satellite(Some(invalid)).is_err());
    }
    assert_eq!(e.renderer.satellite, orbit);
    assert!(!e.renderer.reset);
    e.set_satellite(None).unwrap();
    assert!(e.renderer.reset);
    assert_eq!(e.renderer.satellite, [0.; 4]);
}

#[cfg(all(test, feature = "stellar", not(feature = "desktop")))]
#[test]
fn stellar_updates_validate_and_keep_lens_history_between_frames() {
    let mut e = Engine::new(Scene::blank(crate::terrain::VOID, 0));
    let values = [42., -0.3, 0., 39., 1., 2., 3., 1., -1., 1., 5., 1.];
    e.renderer.reset = false;
    e.set_stellar(Some(values)).unwrap();
    assert!(e.renderer.reset);
    e.renderer.reset = false;
    for (i, bad) in [
        1.01e6, -1.01e6, 1.01e6, 0., 8.001, -1., 10., 20., -0.5, -1., -1.1e5, 9.,
    ]
    .into_iter()
    .enumerate()
    {
        let mut invalid = values;
        invalid[i] = bad;
        assert!(e.set_stellar(Some(invalid)).is_err());
        invalid[i] = f32::NAN;
        assert!(e.set_stellar(Some(invalid)).is_err());
    }
    assert_eq!(e.renderer.stellar.as_flattened(), &values);
    let mut changed = values;
    changed[8] = 0.06;
    e.set_stellar(Some(changed)).unwrap();
    assert!(!e.renderer.reset);
    e.set_stellar(None).unwrap();
    assert!(e.renderer.reset);
    assert_eq!(e.renderer.stellar, [[0.; 4]; 3]);
}

#[cfg(all(test, feature = "aerial", not(feature = "desktop")))]
#[test]
fn aerial_updates_validate_before_cutting_history() {
    let scene = || Scene::blank(crate::terrain::STAGE, 0);
    let mut e = Engine::new(scene());
    assert_eq!(e.renderer.aerial, [[0.; 4]; 2]);
    let mut values = [3., 0., 0.95, 5000., -20., 20., 1., 0.8];
    e.renderer.reset = false;
    e.set_aerial(Some(values)).unwrap();
    assert!(e.renderer.reset);
    e.renderer.reset = false;
    e.set_aerial(Some(values)).unwrap();
    for (i, bad) in [3.1, -0.1, 0.96, 0., -21., 21., 3.1, -1.]
        .into_iter()
        .enumerate()
    {
        let mut invalid = values;
        invalid[i] = bad;
        assert!(e.set_aerial(Some(invalid)).is_err());
        invalid[i] = f32::NAN;
        assert!(e.set_aerial(Some(invalid)).is_err());
    }
    assert!(!e.renderer.reset);
    e.load(scene());
    assert_eq!(e.renderer.aerial.as_flattened(), &values);
    e.set_aerial(None).unwrap();
    assert_eq!(e.renderer.aerial, [[0.; 4]; 2]);
    e.set_aerial(Some(values)).unwrap();
    values[0] = 0.;
    e.set_aerial(Some(values)).unwrap();
    assert_eq!(e.renderer.aerial, [[0.; 4]; 2]);
}

#[cfg(all(test, feature = "exposure", not(feature = "desktop")))]
#[test]
fn exposure_changes_are_transactional_and_persist_across_loads() {
    let scene = || Scene::blank(crate::terrain::STAGE, 0);
    let mut e = Engine::new(scene());
    let classic = e.renderer.exposure;
    assert_eq!((classic.strength, classic.grade), (0., 0.));
    let mut values = [0.2, -3., 1., 0.8, 2., 1., 0.9, 0.2, -0.5, 0.3];
    e.renderer.reset = false;
    e.set_exposure(Some(values)).unwrap();
    assert!(e.renderer.reset);
    let active = e.renderer.exposure;
    assert_eq!((active.key, active.min_ev, active.tint), (0.2, -3., -0.5));
    e.renderer.reset = false;
    e.set_exposure(Some(values)).unwrap();
    values[2] = -4.;
    assert!(e.set_exposure(Some(values)).is_err());
    assert!(!e.renderer.reset);
    assert_eq!(e.renderer.exposure, active);
    e.load(scene());
    assert!(e.renderer.reset);
    assert_eq!(e.renderer.exposure, active);
    e.set_exposure(None).unwrap();
    assert_eq!(e.renderer.exposure, classic);
}
