//! Gameplay objectives run on the fixed physics clock. Decorative parts are
//! posed from their owners and never push the player or the projectiles.
use super::*;
use crate::physics::sphere_test;
use crate::scene::{FIXED, GHOST, NO_SHADOW, TARGET};

#[cfg(feature = "checkpoint")]
#[path = "../checkpoint/objectives.rs"]
mod saved;

struct Plate {
    actor: usize,
    body: usize,
    trim: Vec<usize>,
    struck: Option<f32>,
}

#[derive(Default)]
pub(super) struct Gallery {
    plates: Vec<Plate>,
    standalone: bool,
}

impl Gallery {
    pub(super) fn new(scene: &Scene, physics: &Physics, state: &mut GameState) -> Self {
        let mut plates = Vec::new();
        for (actor, a) in scene.actors.iter().enumerate() {
            if !a.is_visible() || a.action != TARGET || a.body != FIXED || a.kind != BOX {
                continue;
            }
            let Some(body) = physics.bodies.iter().position(|b| b.actor == actor) else {
                continue;
            };
            let trim = scene
                .actors
                .iter()
                .enumerate()
                .filter_map(|(i, part)| (part.link == a.id && part.body == GHOST).then_some(i))
                .collect();
            plates.push(Plate {
                actor,
                body,
                trim,
                struck: None,
            });
        }
        let standalone = !plates.is_empty() && !state.has_goal && state.total == 0;
        state.total += plates.len() as u32;
        state.has_goal |= standalone;
        Self { plates, standalone }
    }

    pub(super) fn pose(
        &self,
        scene: &Scene,
        actors: &mut [Actor],
        poses: &mut [(V3, Quat)],
        now: f32,
    ) {
        for plate in &self.plates {
            let i = plate.actor;
            let a = scene.actors[i];
            let t = plate.struck.unwrap_or(now);
            let mut p = a.pos + a.axis * (a.amplitude * (t * a.speed + a.phase).sin());
            let q = Quat::euler(a.rot);
            let mut flash = 0.;
            if let Some(hit) = plate.struck {
                let elapsed = now - hit;
                flash = 1. - smooth(0., 0.32, elapsed);
                // Stop travelling, kick back, then lower to the foot of the rail.
                p -= q.rotate(Z) * (0.13 * (PI * saturate(elapsed / 0.24)).sin());
                p.y = mix(p.y, 1.36, smooth(0.08, 0.68, elapsed));
                actors[i].mat.color = a.mat.color.lerp(v(0.32, 0.39, 0.44), 1. - flash);
            }
            poses[i] = (p, q);
            for &j in &plate.trim {
                let part = &scene.actors[j];
                poses[j].0 = part.pos + (p - a.pos);
                if plate.struck.is_some() && part.mat.glow > 0. {
                    actors[j].mat.color = v(0.28, 0.36, 0.41).lerp(v(1., 0.68, 0.2), flash);
                    actors[j].mat.glow = 8. * flash;
                }
            }
        }
    }

    pub(super) fn score(
        &mut self,
        physics: &Physics,
        projectiles: &[usize],
        state: &mut GameState,
    ) {
        if projectiles.is_empty() || state.completed {
            return;
        }
        for plate in &mut self.plates {
            let target = &physics.bodies[plate.body];
            if plate.struck.is_some() || !target.enabled {
                continue;
            }
            // Test exactly the collision shapes the solver just resolved.
            // Neither the player nor loose props can award a hit.
            let struck = projectiles.iter().any(|&i| {
                let ball = &physics.bodies[i];
                let Shape::Sphere(radius) = ball.shape else {
                    return false;
                };
                ball.enabled && sphere_test(ball.p, radius, target).is_some()
            });
            if struck {
                plate.struck = Some(state.time);
                state.collected += 1;
                state.events |= EVENT_PICKUP;
                if self.standalone && state.collected == state.total {
                    state.completed = true;
                    state.events |= EVENT_WIN;
                }
            }
        }
    }
}

impl Game {
    pub(super) fn reset_range(&mut self, scene: &Scene) {
        if !self.gallery.standalone || !self.state.completed {
            return;
        }
        // Keep the pool so replaying a round never grows the world.
        for &idx in &self.projectiles {
            let b = &mut self.physics.bodies[idx];
            b.enabled = false;
            self.hidden[b.actor] = true;
        }
        for plate in &mut self.gallery.plates {
            plate.struck = None;
            let a = scene.actors[plate.actor];
            let b = &mut self.physics.bodies[plate.body];
            b.p = a.pos;
            b.velocity = ZERO;
            for i in std::iter::once(plate.actor).chain(plate.trim.iter().copied()) {
                self.actors[i] = scene.actors[i];
                self.poses[i].0 = self.actors[i].pos;
                self.previous[i] = self.poses[i];
            }
        }
        self.state = GameState {
            total: self.state.total,
            has_goal: true,
            events: EVENT_SWITCH,
            ..GameState::default()
        };
        self.throw_timer = 0.;
        self.clear_splashes();
    }
}

/// Fifteen illuminated segments divide evenly among three or five cells.
/// They are separate from the fixed metal arch and its walkable supports.
const SEGMENTS: usize = 15;

pub(super) struct GateLights {
    gate: usize,
    first: usize,
    ready: Option<f32>,
    opened: Option<f32>,
}

impl GateLights {
    pub(super) fn new(
        actors: &mut Vec<Actor>,
        poses: &mut Vec<(V3, Quat)>,
        hidden: &mut Vec<bool>,
    ) -> Option<Self> {
        let gate = actors
            .iter()
            .position(|a| a.kind == GATE && a.action == GOAL && a.is_visible())?;
        let first = actors.len();
        let arch = actors[gate];
        for i in 0..SEGMENTS {
            let mut light = Actor::new(BOX, arch.pos);
            light.id = 61000 + i as u32;
            light.body = GHOST;
            light.flags = NO_SHADOW;
            light.mat.color = v(0.08, 0.79, 1.);
            light.range = arch.size.x * 0.18;
            actors.push(light);
            poses.push((arch.pos, Quat::IDENTITY));
            hidden.push(true);
        }
        Some(Self {
            gate,
            first,
            ready: None,
            opened: None,
        })
    }

    pub(super) fn animate(
        &mut self,
        state: GameState,
        actors: &mut [Actor],
        poses: &mut [(V3, Quat)],
        previous: &mut [(V3, Quat)],
        hidden: &mut [bool],
    ) {
        if state.collected == 0 || hidden[self.gate] {
            hidden[self.first..self.first + SEGMENTS].fill(true);
            return;
        }
        let lit = (SEGMENTS * state.collected as usize / state.total.max(1) as usize).min(SEGMENTS);
        let now = state.time;
        if state.collected == state.total {
            self.ready.get_or_insert(now);
        }
        if state.completed {
            self.opened.get_or_insert(now);
        }
        let up = self.ready.map_or(0., |t| smooth(0., 0.65, now - t));
        let spin = self.ready.map_or(0., |t| (now - t) * 0.82 * up);
        let burst = self
            .opened
            .map_or(0., |t| (PI * smooth(0., 1.48, now - t)).sin());
        let (p, q) = poses[self.gate];
        let size = actors[self.gate].size.x;
        for i in 0..lit {
            let j = self.first + i;
            // Pairs grow from the bottom rim before the full wheel turns.
            let slot = if i % 2 == 0 {
                (i / 2) as f32
            } else {
                -((i + 1) as f32) * 0.5
            };
            let angle = -0.5 * PI + TAU * slot / SEGMENTS as f32 + spin;
            let orbital = q * Quat::axis(Z, angle);
            let wave = (now * 3. + angle * 3.).sin();
            let radius = 0.328 - up * (0.012 + 0.006 * wave) - 0.037 * burst;
            let offset = v(radius, 0., 0.025 + 0.048 * burst) * size;
            let next = (p + orbital.rotate(offset), orbital);
            if hidden[j] {
                hidden[j] = false;
                previous[j] = next;
            }
            poses[j] = next;
            let light = &mut actors[j];
            light.size = v(0.0045 + 0.006 * burst, 0.069 + 0.035 * up, 0.009) * size;
            light.mat.glow = 3.2 + wave + 1.7 * up + 9. * burst;
        }
    }
}
