//! Portable mixer controls and optional scene snapshots.
use super::Walls;
#[cfg(feature = "scene")]
use super::MAX_WALLS;
#[cfg(feature = "renderer")]
use crate::engine::Engine;
use crate::math::*;
#[cfg(feature = "gameplay")]
use crate::{runtime::Game, terrain::ALPINE};
#[cfg(feature = "scene")]
use crate::{
    scene::{field, kind, Camera, Scene, PICKUP},
    terrain::BADLANDS,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Footing {
    #[default]
    Earth,
    Stone,
    Metal,
}

/// World-space sounds follow the active camera while their tails ring out.
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub position: V3,
    pub right: V3,
    pub forward: V3,
}
impl Default for Listener {
    fn default() -> Self {
        Self {
            position: ZERO,
            right: X,
            forward: -Z,
        }
    }
}
#[cfg(feature = "scene")]
impl From<Camera> for Listener {
    fn from(c: Camera) -> Self {
        let [right, _, back] = c.axes();
        Self {
            position: c.pos,
            right,
            forward: -back,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Emitters {
    pub arch: Option<V3>,
    pub beacon: Option<V3>,
    pub flag: Option<V3>,
    /// Last contact point and normal approach speed in metres per second.
    pub impact: Option<(V3, f32)>,
    /// Last water entry point and relative strength.
    pub splash: Option<(V3, f32)>,
}

/// One block of controls. Send the event bits once, even when one video
/// frame requires several calls to `Mixer::render`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundState {
    /// Combine one-shot triggers from [`crate::events`] with bitwise OR.
    pub events: u32,
    pub cells: u32,
    pub stride: f32,
    pub breeze: f32,
    pub water: f32,
    pub gate: f32,
    pub pan: f32,
    pub wet: bool,
    pub muted: bool,
    pub listener: Listener,
    pub emitters: Emitters,
    /// Visible solid boxes, or a host-supplied snapshot.
    pub walls: Walls,
    pub footing: Footing,
    pub velocity: V3,
    pub grounded: bool,
    pub flying: bool,
    pub course: bool,
    pub ready: bool,
    pub completed: bool,
    pub canyon: bool,
    pub water_pan: f32,
}

#[cfg(feature = "scene")]
impl SoundState {
    /// Follow the active camera. With gameplay enabled this includes player
    /// motion, moving sources and simulation events while a game is running.
    #[cfg(feature = "renderer")]
    pub fn from_engine(engine: &Engine) -> Self {
        #[cfg(feature = "gameplay")]
        {
            Self::from_scene(
                &engine.scene,
                engine.camera(),
                engine.game.as_ref(),
                engine.paused,
            )
        }
        #[cfg(not(feature = "gameplay"))]
        Self::ambient(&engine.scene, engine.camera(), engine.paused)
    }

    /// Wind, shoreline, flags and gates for a camera with no simulation.
    pub fn ambient(scene: &Scene, camera: Camera, muted: bool) -> Self {
        let mut state = Self::environment(scene, camera, muted);
        state.sources(scene, &[], &[], false);
        state
    }

    fn environment(scene: &Scene, camera: Camera, muted: bool) -> Self {
        let s = &scene.settings;
        let mut state = Self {
            listener: camera.into(),
            breeze: s[field::WIND],
            muted,
            canyon: scene.ground.kind == BADLANDS,
            ..Self::default()
        };
        let eye = camera.pos;
        let water = s[field::WATER];
        let lake = s[field::WATER_ON] > 0.5;
        if lake {
            // Two rings of terrain probes find the exposed side of the lake.
            // Weight the near ring more heavily when standing on a bank.
            let mut side = 0.;
            let mut area = 0.;
            for dir in [X, -X, Z, -Z] {
                for (radius, weight) in [(4., 1.), (12., 0.42)] {
                    let p = eye + dir * radius;
                    let wet = weight * smooth(-0.2, 0.65, water - scene.ground.height(p.x, p.z));
                    area += wet;
                    side += dir.dot(state.listener.right) * wet;
                }
            }
            state.water_pan = side / (area + 0.2);
            state.water = saturate(area * 0.42) * (0.48 + 0.52 * saturate(s[field::WAVES]))
                / (1. + 0.16 * (eye.y - water).abs());
        }
        state
    }

    /// Copy the current controls once after each simulation tick.
    #[cfg(feature = "gameplay")]
    pub fn from_scene(scene: &Scene, camera: Camera, game: Option<&Game>, muted: bool) -> Self {
        let Some(game) = game else {
            return Self::ambient(scene, camera, muted);
        };
        let mut state = Self::environment(scene, camera, muted);
        let water = scene.settings[field::WATER];
        let lake = scene.settings[field::WATER_ON] > 0.5;
        let p = &game.player;
        state.events = game.state.events;
        state.cells = game.state.collected;
        state.ready = game.state.has_goal && game.state.total == state.cells;
        state.completed = game.state.completed;
        state.course = game.course;
        state.grounded = p.grounded && !p.flying;
        state.flying = p.flying;
        state.velocity = p.velocity;
        state.wet = p.swimming || (lake && !p.flying && p.feet.y < water);
        if state.grounded {
            state.stride = p.velocity.horiz().len();
            let support = p
                .support
                .and_then(|i| game.physics.bodies.get(i))
                .and_then(|b| game.actors.get(b.actor));
            state.footing = match support {
                Some(a) if matches!(a.kind, kind::STAIR | kind::PLATFORM) || a.mat.metal > 0.45 => {
                    Footing::Metal
                }
                None if scene.ground.kind == ALPINE => Footing::Earth,
                _ => Footing::Stone,
            };
        }
        state.emitters.impact = game.last_impact;
        state.emitters.splash = game
            .splashes
            .iter()
            .filter(|s| s[3] > 0.)
            .max_by(|a, b| a[2].total_cmp(&b[2]))
            .map(|&[x, z, _, strength]| (v(x, water, z), strength));
        state.emitters.beacon = game.flight_target();
        state.sources(
            scene,
            &game.hidden,
            &game.transforms,
            !state.course && !state.flying,
        );
        state
    }

    fn sources(
        &mut self,
        scene: &Scene,
        hidden: &[bool],
        transforms: &[(V3, Quat)],
        pickups: bool,
    ) {
        let eye = self.listener.position;
        let mut nearest = [0.; MAX_WALLS];
        for (i, a) in scene.actors.iter().enumerate() {
            if !a.is_visible() || hidden.get(i) == Some(&true) {
                continue;
            }
            if a.body != crate::scene::GHOST
                && matches!(
                    a.kind,
                    kind::BOX | kind::CRATE | kind::PLATFORM | kind::BEAM
                )
            {
                let (p, q) = transforms
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| (a.pos, Quat::euler(a.rot)));
                let absorption = if a.kind == kind::CRATE { 0.41 } else { 0.88 };
                self.walls
                    .collect(&mut nearest, eye, p, q, a.size, absorption);
            }
            let slot = if a.kind == kind::GATE {
                &mut self.emitters.arch
            } else if a.kind == kind::WIND {
                &mut self.emitters.flag
            } else if pickups && a.action == PICKUP {
                &mut self.emitters.beacon
            } else {
                continue;
            };
            let p = transforms.get(i).map_or(a.pos, |t| t.0);
            if slot.is_none_or(|old| (old - eye).len2() > (p - eye).len2()) {
                *slot = Some(p);
            }
        }
        if let Some(pos) = self.emitters.arch {
            let delta = pos - eye;
            self.gate = 1. / (1. + 0.0025 * delta.len2());
            self.pan = self.listener.right.dot(delta.norm());
        }
    }
}

impl SoundState {
    /// Keep a bad host value out of persistent filters and oscillator state.
    pub(super) fn clean(&mut self) {
        let safe = |x: f32| if x.is_finite() { x } else { 0. };
        self.breeze = safe(self.breeze).clamp(0., 2.);
        self.water = saturate(safe(self.water));
        self.water_pan = safe(self.water_pan).clamp(-1., 1.);
        self.pan = safe(self.pan).clamp(-1., 1.);
        self.gate = saturate(safe(self.gate));
        self.stride = safe(self.stride).clamp(0., 20.);
        if !self.velocity.len2().is_finite() {
            self.velocity = ZERO;
        }
        let l = self.listener;
        if !l.position.finite() || !l.right.len2().is_finite() || !l.forward.len2().is_finite() {
            self.listener = Listener::default();
        }
    }
}
