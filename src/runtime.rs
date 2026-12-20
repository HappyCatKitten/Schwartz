//! Authoritative simulation state lives here. The same game loop is driven
//! by requestAnimationFrame in a browser and by the native event pump.
use crate::colliders;
use crate::math::*;
use crate::physics::{Body, Physics, Shape, STATIC, STEP};
use crate::player::{Input, Player};
use crate::scene::Scatter;
use crate::scene::{
    field, kind::*, Actor, Camera, Scene, Surface, DYNAMIC, GOAL, HOVER, LIFT, PATROL, PICKUP,
    PULSE, SPIN, SWITCH, TARGET,
};
use crate::terrain::VOID;
#[cfg(feature = "chaos")]
mod chaos;
#[cfg(feature = "chaos_channels")]
pub(crate) mod chaos_channels;
#[cfg(feature = "chaos_character")]
mod chaos_character;
#[cfg(feature = "chaos_cloth")]
mod chaos_cloth;
#[cfg(feature = "chaos_fields")]
mod chaos_fields;
#[cfg(feature = "chaos_vehicles")]
mod chaos_vehicle;
mod course;
#[cfg(all(test, feature = "worlds"))]
mod missions;
mod objectives;
#[cfg(feature = "partition")]
mod partition;
#[cfg(feature = "checkpoint")]
#[path = "checkpoint/game.rs"]
mod saved;
use objectives::{Gallery, GateLights};

#[derive(Default, Clone, Copy)]
pub struct GameState {
    pub collected: u32,
    pub total: u32,
    pub completed: bool,
    pub near_switch: u32,
    pub has_goal: bool,
    pub time: f32,
    pub thrown: u32,
    pub events: u32,
}
pub use crate::events::*;
const BALL_POOL: usize = 32;
pub use crate::scene::SPLASH_COUNT;
const EMPTY_SPLASH: [f32; 4] = [0., 0., 0., -1.];

pub struct Game {
    pub player: Player,
    pub state: GameState,
    /// Timed flight course. Free flight over the same landscape is unscored.
    pub course: bool,
    pub last_impact: Option<(V3, f32)>,
    pub finish_time: Option<f32>,
    pub physics: Physics,
    pub actors: Vec<Actor>,
    pub transforms: Vec<(V3, Quat)>,
    #[cfg(feature = "chaos")]
    bindings: Vec<chaos::Binding>,
    #[cfg(feature = "chaos_fields")]
    fields: Vec<chaos_fields::Radial>,
    #[cfg(feature = "chaos_cloth")]
    panels: Vec<chaos_cloth::Panel>,
    #[cfg(feature = "chaos_vehicles")]
    cars: chaos_vehicle::Cars,
    pub hidden: Vec<bool>,
    /// Circular buffer of water entries as [x, z, game time, strength].
    /// Negative strength marks unused slots.
    pub splashes: [[f32; 4]; SPLASH_COUNT],
    next_splash: usize,
    time_remaining: f32,
    throw_timer: f32,
    projectiles: Vec<usize>,
    gallery: Gallery,
    gate: Option<GateLights>,
    behaviors: Vec<usize>,
    kinematic: Vec<usize>,
    poses: Vec<(V3, Quat)>,
    old_feet: V3,
    #[cfg(feature = "partition")]
    streamed_last_step: bool,
    previous: Vec<(V3, Quat)>,
}
impl Game {
    pub fn spawn_camera(scene: &Scene) -> Camera {
        let mut cam = scene.camera;
        if let Some(spawn) = scene
            .actors
            .iter()
            .find(|a| a.kind == SPAWN && a.is_visible())
        {
            cam.pos = spawn.pos + Y * 1.63;
            cam.yaw = -spawn.rot.y.to_radians();
            cam.pitch = spawn.rot.x.to_radians();
            cam.fov = cam.fov.max(68.);
        }
        cam
    }
    pub fn new(scene: &Scene, cover: &[Scatter], at_camera: bool) -> Self {
        let mut physics = Physics::new();
        let mut transforms = Vec::with_capacity(scene.actors.len() + BALL_POOL);
        let mut state = GameState::default();
        let mut behaviors = Vec::new();
        for (i, a) in scene.actors.iter().enumerate() {
            transforms.push((a.pos, Quat::euler(a.rot)));
            if !a.is_visible() {
                continue;
            }
            if a.action != 0 && a.action != TARGET {
                behaviors.push(i);
            }
            if a.action == PICKUP {
                state.total += 1;
            }
            if a.action == GOAL {
                state.has_goal = true;
            }
            colliders::attach(&mut physics, i, a);
        }
        let kinematic = physics
            .bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                if b.actor != STATIC
                    && !b.dynamic()
                    && matches!(
                        scene.actors[b.actor].action,
                        SPIN | HOVER | LIFT | PATROL | TARGET
                    )
                {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();
        let gallery = Gallery::new(scene, &physics, &mut state);
        let mut actors = scene.actors.clone();
        let mut hidden = vec![false; transforms.len()];
        let gate = GateLights::new(&mut actors, &mut transforms, &mut hidden);
        colliders::landscape(&mut physics, cover);
        let cam = if at_camera {
            scene.camera
        } else {
            Self::spawn_camera(scene)
        };
        // A spawn marker alone does not guarantee a walkable surface.
        // The character adapter opts into walking after validating its profile.
        let flying = at_camera || scene.settings[field::FLY] != 0. || scene.ground.kind == VOID;
        let course = !at_camera && scene.preset == Some(4);
        let mut game = Self {
            player: Player::new(cam, flying),
            state,
            physics,
            actors,
            hidden,
            #[cfg(feature = "chaos")]
            bindings: Vec::new(),
            #[cfg(feature = "chaos_fields")]
            fields: Vec::new(),
            #[cfg(feature = "chaos_cloth")]
            panels: Vec::new(),
            #[cfg(feature = "chaos_vehicles")]
            cars: Default::default(),
            gallery,
            gate,
            behaviors,
            course,
            last_impact: None,
            finish_time: None,
            splashes: [EMPTY_SPLASH; SPLASH_COUNT],
            next_splash: 0,
            previous: transforms.clone(),
            poses: transforms.clone(),
            transforms,
            kinematic,
            time_remaining: 0.,
            throw_timer: 0.,
            projectiles: Vec::new(),
            old_feet: cam.pos - Y * 1.61,
            #[cfg(feature = "partition")]
            streamed_last_step: false,
        };
        if course {
            game.light_route(scene);
        }
        game
    }
    fn clear_splashes(&mut self) {
        self.splashes.fill(EMPTY_SPLASH);
        self.next_splash = 0;
    }
    fn splash(&mut self, p: V3, speed: f32) {
        self.splashes[self.next_splash] = [p.x, p.z, self.state.time, (speed * 0.1).clamp(0.4, 2.)];
        self.next_splash = (self.next_splash + 1) % SPLASH_COUNT;
        self.state.events |= EVENT_SPLASH;
    }
    fn throw(&mut self) {
        if self.throw_timer > 0. {
            return;
        }
        let dir = -self.player.camera.axes()[2];
        let p = self.player.camera.pos + dir * 0.68 - Y * 0.074;
        #[cfg(feature = "partition")]
        if self.physics.partition_active() && (!p.finite() || !self.player.velocity.finite()) {
            return;
        }
        let mut a = Actor::new(SPHERE, p);
        a.size = ONE * 0.42;
        a.body = DYNAMIC;
        a.mass = 2.2;
        a.bounce = 0.63;
        a.mat = Surface {
            color: v(0.94, 0.38, 0.056),
            rough: 0.19,
            metal: 0.53,
            glow: 0.23,
            texture: -1,
        };
        let index = self.state.thrown as usize % BALL_POOL;
        let (actor_id, body_id) = if index == self.projectiles.len() {
            let id = self.actors.len();
            a.id = 62000 + index as u32;
            self.actors.push(a);
            self.transforms.push((p, Quat::IDENTITY));
            self.poses.push((p, Quat::IDENTITY));
            self.previous.push((p, Quat::IDENTITY));
            self.hidden.push(false);
            let b = self.physics.add(Body::from_actor(id, &a));
            #[cfg(feature = "partition")]
            if self.player.support == Some(b) {
                // Inserting a projectile moves the first streamed part to the end.
                self.player.support = Some(self.physics.bodies.len() - 1);
            }
            self.projectiles.push(b);
            (id, b)
        } else {
            let b = self.projectiles[index];
            let id = self.physics.bodies[b].actor;
            a.id = self.actors[id].id;
            self.actors[id] = a;
            self.physics.bodies[b] = Body::from_actor(id, &a);
            self.hidden[id] = false;
            (id, b)
        };
        let b = &mut self.physics.bodies[body_id];
        b.velocity = dir * 17.4 + Y * 1.34 + self.player.velocity * 0.55;
        b.spin = v(-1.3, 1.9, 0.68);
        self.transforms[actor_id] = (p, Quat::IDENTITY);
        self.poses[actor_id] = self.transforms[actor_id];
        self.previous[actor_id] = self.transforms[actor_id];
        self.state.thrown += 1;
        self.throw_timer = 0.16;
        self.state.events |= EVENT_THROW;
    }
    fn switch(&mut self) {
        if self.state.near_switch == 0 {
            return;
        }
        let Some(switch) = self.actors.iter().find(|a| a.id == self.state.near_switch) else {
            return;
        };
        let id = switch.link;
        if let Some(idx) = self.actors.iter().position(|a| a.id == id) {
            self.hidden[idx] = !self.hidden[idx];
            for b in &mut self.physics.bodies {
                if b.actor == idx {
                    b.enabled = !self.hidden[idx];
                }
                if b.dynamic() {
                    b.sleep = 0;
                }
            }
            self.state.events |= EVENT_SWITCH;
        }
    }
    fn update_behaviors(&mut self, scene: &Scene) {
        self.state.near_switch = 0;
        let focus = if self.course {
            self.player.camera.pos
        } else {
            self.player.feet + Y * 0.98
        };
        #[cfg(feature = "chaos_vehicles")]
        let focus = self.cars.focus(&self.physics).unwrap_or(focus);
        let progress = self.state.collected;
        for &i in &self.behaviors {
            if self.hidden[i] {
                continue;
            }
            let a = &scene.actors[i];
            let t = self.state.time * a.speed + a.phase;
            let (mut p, mut q) = (a.pos, Quat::euler(a.rot));
            if a.body == DYNAMIC {
                p = self.poses[i].0;
            } else {
                match a.action {
                    SPIN => q = Quat::axis(a.axis, t) * q,
                    HOVER | LIFT => p += a.axis * (a.amplitude * t.sin()),
                    PATROL => p += a.axis * (a.amplitude * (t.sin() * 0.5 + 0.5)),
                    PICKUP => {
                        p.y += t.sin() * a.amplitude;
                        q = q * Quat::axis(Y, t * 1.47);
                    }
                    PULSE => {
                        self.actors[i].mat.glow =
                            a.mat.glow * (1. + a.amplitude.clamp(0., 1.) * t.sin())
                    }
                    _ => {}
                }
                self.poses[i] = (p, q);
            }
            if scene.preset == Some(4) && !self.course && matches!(a.action, PICKUP | GOAL) {
                continue;
            }
            let delta = focus - p;
            let close = if self.course {
                Self::in_ring(delta, q, a.range)
            } else {
                delta.len2() < a.range * a.range
            };
            if a.action == PICKUP && close && (!self.course || a.group == self.state.collected + 1)
            {
                self.hidden[i] = true;
                self.state.collected += 1;
                self.state.events |= EVENT_PICKUP;
                for body in &mut self.physics.bodies {
                    if body.actor == i {
                        body.enabled = false;
                    }
                }
            }
            if a.action == SWITCH && close {
                self.state.near_switch = a.id;
            }
            if a.action == GOAL {
                let ready = self.state.collected == self.state.total;
                if ready {
                    self.actors[i].mat.glow = a.mat.glow * (1.72 + 0.29 * t.sin());
                }
                let reached = if a.kind == GATE && !self.course {
                    delta.horiz().len() < a.range && delta.y.abs() < 0.45 * a.size.y
                } else {
                    close
                };
                if reached && ready && !self.state.completed {
                    self.state.completed = true;
                    self.state.events |= EVENT_WIN;
                }
            }
        }
        if self.course && progress != self.state.collected {
            self.light_route(scene);
            self.set_respawn();
        }
        self.gallery
            .pose(scene, &mut self.actors, &mut self.poses, self.state.time);
        if let Some(gate) = &mut self.gate {
            gate.animate(
                self.state,
                &mut self.actors,
                &mut self.poses,
                &mut self.previous,
                &mut self.hidden,
            );
        }
        for &idx in &self.kinematic {
            let b = &mut self.physics.bodies[idx];
            let (p, q) = self.poses[b.actor];
            let next = p + q.rotate(b.offset);
            b.velocity = (next - b.p) / STEP;
            b.p = next;
            b.q = q * b.local_q;
            b.bounds();
        }
    }
    pub fn tick(&mut self, scene: &Scene, dt: f32, input: Input) {
        self.state.events = 0;
        #[cfg(feature = "chaos_vehicles")]
        let driving = self.cars.follow.is_some();
        #[cfg(not(feature = "chaos_vehicles"))]
        let driving = false;
        let input = if driving { Input::default() } else { input };
        let input = Input {
            fly_toggle: input.fly_toggle && !self.course,
            ..input
        };
        if !driving {
            self.player.commands(input);
        }
        if input.respawn {
            self.old_feet = self.player.feet;
            self.clear_splashes();
        }
        if input.interact && !self.player.flying && self.state.near_switch == 0 {
            self.reset_range(scene);
        }
        if input.throw_ball {
            self.throw();
        }
        if input.interact {
            self.switch();
        }
        self.time_remaining += dt.clamp(0., 0.125);
        let mut previous_feet = self.old_feet;
        #[cfg(feature = "partition")]
        let partitioned = self.physics.partition_active();
        #[cfg(not(feature = "partition"))]
        let partitioned = false;
        #[cfg(feature = "partition")]
        let streamed = partitioned || self.streamed_last_step;
        while self.time_remaining >= STEP {
            #[cfg(feature = "partition")]
            {
                self.streamed_last_step = partitioned;
            }
            self.state.time += STEP;
            self.time_remaining -= STEP;
            self.throw_timer -= STEP;
            self.previous.clone_from(&self.poses);
            previous_feet = self.player.feet;
            self.update_behaviors(scene);
            #[cfg(feature = "chaos_fields")]
            self.apply_chaos_fields();
            self.physics
                .step(&scene.ground, scene.settings[field::GRAVITY]);
            #[cfg(feature = "partition")]
            for &id in self.physics.invalid_partition_actors() {
                if let Some(hidden) = self.hidden.get_mut(id) {
                    *hidden = true;
                }
            }
            self.gallery
                .score(&self.physics, &self.projectiles, &mut self.state);
            if self.state.completed {
                self.finish_time.get_or_insert(self.state.time);
            } else {
                self.finish_time = None;
            }
            let strength = self.physics.strongest_impact;
            if strength > 3.7
                && (self.state.events & EVENT_IMPACT == 0
                    || self.last_impact.is_none_or(|(_, s)| strength > s))
            {
                self.state.events |= EVENT_IMPACT;
                self.last_impact = Some((self.physics.impact_position, strength));
            }
            let swim = self.player.swimming;
            let entry_speed = self.player.velocity.len();
            if !driving {
                self.player
                    .step(&mut self.physics, &scene.ground, &scene.settings, input);
            }
            #[cfg(feature = "chaos_channels")]
            self.physics.update_player_overlaps(
                (!driving && !self.player.flying).then_some(self.player.feet),
                self.player.motor(),
            );
            if self.player.swimming && !swim {
                self.splash(self.player.feet, entry_speed);
            }
            if self.player.jumped {
                self.state.events |= EVENT_JUMP;
            }
            for i in 0..self.physics.moving.len() {
                let idx = self.physics.moving[i];
                let b = &mut self.physics.bodies[idx];
                if !b.enabled {
                    continue;
                }
                let id = b.actor;
                // A projectile thrown at a distant PlayerStart must not
                // disappear immediately because it crossed a stock map limit.
                let escaped = self.player.escaped(b.p, partitioned, 2800.);
                #[cfg(feature = "chaos")]
                let escaped = if b.profile.is_some() {
                    // Imported maps may have deep basements and distant props.
                    !b.p.finite() || b.p.abs().max_component() > 5000. + b.offset.len()
                } else {
                    escaped
                };
                if escaped {
                    b.enabled = false;
                    self.hidden[id] = true;
                    continue;
                }
                let mut splash_speed = None;
                if let Shape::Sphere(r) = b.shape {
                    if scene.settings[field::WATER_ON] > 0.5 {
                        let water = scene.settings[field::WATER];
                        let previous = self.poses[id].0.y;
                        if b.p.y < water + r && previous >= water + r && b.velocity.y < -1.5 {
                            splash_speed = Some(-b.velocity.y);
                        }
                        if b.p.y < water {
                            b.velocity.y += STEP * 32. * saturate((water - b.p.y) / r);
                            b.velocity *= 0.967;
                        }
                    }
                }
                self.poses[id] = (b.p, b.q);
                if let Some(speed) = splash_speed {
                    self.splash(self.poses[id].0, speed);
                }
            }
        }
        #[cfg(feature = "partition")]
        if streamed && (!previous_feet.finite() || (previous_feet - self.player.feet).len2() > 100.)
        {
            // Respawns and teleports must not interpolate across distant cells.
            previous_feet = self.player.feet;
        }
        self.old_feet = previous_feet;
        let alpha = self.time_remaining / STEP;
        for ((out, pose), last) in self
            .transforms
            .iter_mut()
            .zip(&self.poses)
            .zip(&self.previous)
        {
            out.0 = last.0.lerp(pose.0, alpha);
            out.1 = pose.1;
        }
        #[cfg(feature = "chaos")]
        self.sync_chaos();
        #[cfg(feature = "chaos_vehicles")]
        self.sync_vehicles(&scene.ground, dt);
    }
    pub fn camera(&self) -> Camera {
        #[cfg(feature = "chaos_vehicles")]
        if let Some(camera) = self.cars.camera {
            return camera;
        }
        let mut c = self.player.camera;
        let dv = self.old_feet - self.player.feet;
        c.pos += dv.horiz() * (1. - self.time_remaining / STEP);
        c
    }
}
#[cfg(all(test, feature = "worlds"))]
mod tests {
    use super::*;
    use crate::{
        flora,
        terrain::{ALPINE, STAGE},
    };
    #[test]
    fn route_to_relay_is_walkable() {
        let scene = Scene::new(ALPINE);
        let cover = flora::cover(&scene.ground, flora::density(&scene.settings), 0.);
        let mut game = Game::new(&scene, &cover, false);
        for i in 0..800 {
            let p = game.player.feet;
            let target = match game.state.collected {
                0 => v(-1., 0., 6.3),
                1 => v(-2.87, 0., -1.7),
                2 => v(-4.55, 0., -9.6),
                _ => v(-4.75, 0., -14.5),
            };
            let dir = target - p;
            let input = Input {
                forward: 1.,
                yaw: dir.x.atan2(-dir.z),
                ..Input::default()
            };
            game.tick(&scene, 1. / 60., input);
            assert!(game.player.feet.finite());
            assert!(
                !game.player.swimming,
                "Left the bridge after {i} frames at {p:?}"
            );
            if game.state.completed {
                break;
            }
        }
        assert!(
            game.state.completed,
            "Stuck at {:?} with {} pickups",
            game.player.feet, game.state.collected
        );
        assert_eq!(game.state.collected, 3);
    }
    #[test]
    fn frame_rate_independent_motion() {
        let scene = Scene::new(STAGE);
        let drive = |rate: usize| {
            let mut game = Game::new(&scene, &[], false);
            for _ in 0..rate {
                game.tick(
                    &scene,
                    1. / rate as f32,
                    Input {
                        forward: 1.,
                        ..Input::default()
                    },
                );
            }
            game.player.feet
        };
        assert!((drive(30) - drive(144)).len() < 0.061);
    }
    #[test]
    fn recycled_balls_do_not_grow_the_scene() {
        let scene = Scene::new(STAGE);
        let mut game = Game::new(&scene, &[], true);
        for _ in 0..40 {
            game.throw_timer = 0.;
            game.throw();
        }
        assert_eq!(game.actors.len(), scene.actors.len() + BALL_POOL);
        assert_eq!(game.state.thrown, 40);
    }
}
