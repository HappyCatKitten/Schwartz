//! First-person motor. A vertical stack of contact spheres handles ledges,
//! moving supports and slopes. Motion is resolved on the physics clock.
use crate::math::*;
use crate::physics::{sphere_test, Physics, Shape, STEP};
use crate::scene::{field::*, Camera, Settings};
use crate::terrain::Ground;

#[cfg(feature = "checkpoint")]
#[path = "checkpoint/player.rs"]
mod saved;

const RADIUS: f32 = 318.0 / 1000.0;
const EYE: f32 = 1.61;
const STEP_UP: f32 = 0.295;
const GROUND_Y: f32 = 0.608;

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub strafe: f32,
    pub forward: f32,
    pub rise: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub sprint: bool,
    pub jump: bool,
    pub throw_ball: bool,
    pub interact: bool,
    pub fly_toggle: bool,
    pub respawn: bool,
}
impl Input {
    pub fn from(values: &[f32]) -> Self {
        Self {
            strafe: values[0].clamp(-1., 1.),
            forward: values[1].clamp(-1., 1.),
            rise: values[2].clamp(-1., 1.),
            yaw: values[3],
            pitch: values[4].clamp(-1.555, 1.555),
            sprint: values[5] > 0.,
            jump: values[6] > 0.,
            throw_ball: values[7] > 0.,
            interact: values[8] > 0.,
            fly_toggle: values[9] > 0.,
            respawn: values[10] > 0.,
        }
    }
}
pub struct Player {
    pub camera: Camera,
    pub feet: V3,
    pub velocity: V3,
    pub grounded: bool,
    pub flying: bool,
    pub swimming: bool,
    pub spawn: Camera,
    pub(crate) jumped: bool,
    pub(crate) support: Option<usize>,
    jump_buffer: f32,
    grace: f32,
    bob: f32,
    pub(crate) visual_y: f32,
}
impl Player {
    pub fn new(spawn: Camera, flying: bool) -> Self {
        Self {
            spawn,
            camera: spawn,
            feet: spawn.pos - Y * EYE,
            grounded: false,
            flying,
            swimming: false,
            velocity: ZERO,
            jumped: false,
            support: None,
            jump_buffer: 0.,
            grace: 0.,
            bob: 0.,
            visual_y: spawn.pos.y,
        }
    }
    pub fn respawn(&mut self) {
        *self = Self::new(self.spawn, self.flying);
    }
    pub fn commands(&mut self, input: Input) {
        self.camera.yaw = input.yaw;
        self.camera.pitch = input.pitch;
        if input.fly_toggle {
            self.flying = !self.flying;
            self.velocity = ZERO;
            self.support = None;
            self.grounded = false;
            self.swimming = false;
            self.jump_buffer = 0.;
            self.grace = 0.;
        }
        if input.respawn {
            self.respawn();
        }
        if input.jump && !self.flying {
            self.jump_buffer = 0.13;
        }
    }
    #[cfg(feature = "partition")]
    fn outside_partition(&self) -> bool {
        !self.feet.finite()
            || self.feet.abs().max_component() > crate::scene::PARTITION_LIMIT
            || !self.velocity.len2().is_finite()
            || !self.camera.yaw.is_finite()
            || !self.camera.pitch.is_finite()
    }
    pub fn step(&mut self, world: &mut Physics, ground: &Ground, s: &Settings, input: Input) {
        self.jumped = false;
        #[cfg(feature = "partition")]
        let partitioned = world.partition_active();
        #[cfg(feature = "partition")]
        if partitioned && (self.outside_partition() || (!self.flying && self.feet.y < -130.)) {
            self.respawn();
            return;
        }
        let [right, _, back] = self.camera.axes();
        let ahead = if self.flying {
            -back
        } else {
            -back.horiz().norm()
        };
        let mut dir = right * input.strafe + ahead * input.forward;
        if self.flying {
            dir.y += input.rise;
        }
        let speed = s[WALK] * if input.sprint { 1.86 } else { 1. };
        let desired = dir / dir.len().max(1.) * speed;
        self.swimming = !self.flying && s[WATER_ON] > 0.5 && self.feet.y < s[WATER] - 0.64;
        if self.flying {
            self.velocity = self.velocity.lerp(desired * 2.35, 0.19);
            self.feet += self.velocity * STEP;
            self.camera.pos = self.feet + Y * EYE;
            self.visual_y = self.camera.pos.y;
            #[cfg(feature = "partition")]
            if partitioned && self.outside_partition() {
                self.respawn();
            }
            return;
        }
        let (bodies, candidates) = world.for_player(self.feet);
        if let Some(i) = self.support {
            if let Some(body) = bodies.get(i) {
                if body.enabled && !body.dynamic() {
                    self.feet += body.velocity * STEP;
                }
            }
        }
        let control = if self.grounded { 0.269 } else { 0.074 };
        let walk = desired * if self.swimming { 0.55 } else { 1. };
        self.velocity.x = mix(self.velocity.x, walk.x, control);
        self.velocity.z = mix(self.velocity.z, walk.z, control);
        if self.grounded || self.swimming {
            self.grace = 0.096;
        }
        self.grace -= STEP;
        if self.jump_buffer > 0. && self.grace > 0. {
            self.velocity.y = s[JUMP];
            self.jumped = true;
            self.jump_buffer = 0.;
            self.grace = 0.;
            self.grounded = false;
        }
        self.jump_buffer -= STEP;
        let was_grounded = self.grounded;
        let last_support = self.support;
        self.velocity.y = (self.velocity.y - s[GRAVITY] * STEP).max(-23.);
        self.feet += self.velocity * STEP;
        #[cfg(feature = "partition")]
        if partitioned && self.outside_partition() {
            self.respawn();
            return;
        }
        self.grounded = false;
        self.support = None;
        let floor = ground.height(self.feet.x, self.feet.z);
        let snap = if was_grounded && self.velocity.y <= 0. {
            0.14
        } else {
            0.
        };
        if self.feet.y <= floor + snap {
            let n = ground.normal(self.feet.x, self.feet.z, RADIUS * 0.85);
            if n.y < GROUND_Y {
                let pressure = (floor - self.feet.y).max(0.);
                self.feet += n.horiz() * (pressure * 1.35);
                self.velocity += n.horiz() * (s[GRAVITY] * STEP * 1.65);
                self.velocity.y = self.velocity.y.max(-2.);
                self.feet.y = self.feet.y.max(ground.height(self.feet.x, self.feet.z));
            } else {
                self.feet.y = floor;
                self.velocity.y = self.velocity.y.max(0.);
                self.grounded = true;
            }
        }
        if s[WATER_ON] > 0.5 && self.feet.y < s[WATER] - 1.12 {
            self.feet.y = s[WATER] - 1.12;
            self.velocity.y = self.velocity.y.max(0.);
            self.grounded = true;
        }
        // Resolve penetrations in two sweeps to handle adjoining platforms.
        for _ in 0..2 {
            for &idx in candidates {
                let b = &mut bodies[idx];
                if !b.enabled {
                    continue;
                }
                let dist = (self.feet + Y * 0.91 - b.p).abs() - b.extent;
                if dist.x > RADIUS || dist.z > RADIUS || dist.y > 1.16 {
                    continue;
                }
                if let Shape::Box(h) = b.shape {
                    if b.axes[1].y > 0.99 && !b.dynamic() && self.velocity.y <= 0. {
                        let local = b.q.conjugate().rotate(self.feet - b.p);
                        let dy = (h.y - local.y) / b.axes[1].y;
                        // Raise the foot before its rounded toe reaches a low
                        // riser. Sliding along the contact normal here would
                        // lose forward speed and launch the player on stairs.
                        let walking = was_grounded || self.grounded;
                        let reach = if walking
                            && (dy > 0.004
                                || last_support == Some(idx)
                                || self.support == Some(idx))
                        {
                            RADIUS
                        } else {
                            0.115
                        };
                        let dx = (local.x.abs() - h.x).max(0.);
                        let dz = (local.z.abs() - h.z).max(0.);
                        if dy >= -snap - 0.003 && dy <= STEP_UP && dx * dx + dz * dz < reach * reach
                        {
                            self.feet.y += dy;
                            self.velocity.y = 0.;
                            self.grounded = true;
                            self.support = Some(idx);
                            continue;
                        }
                    }
                }
                for height in [RADIUS, 0.68, 1.08, 1.46] {
                    let center = self.feet + Y * height;
                    let Some(hit) = sphere_test(center, RADIUS, b) else {
                        continue;
                    };
                    if hit.depth <= 0. {
                        continue;
                    }
                    let n = hit.normal;
                    let rel = (self.velocity - b.velocity).dot(n);
                    if b.dynamic() && rel < 0. {
                        b.sleep = 0;
                        b.impulse(n * (rel * 0.42 / b.inv_mass.max(0.06)), hit.point - b.p);
                    }
                    if n.y > GROUND_Y && height < 0.7 && self.velocity.y <= 0. {
                        self.grounded = true;
                        self.support = Some(idx);
                        self.velocity.y = self.velocity.y.max(0.);
                    }
                    self.feet += n * (hit.depth + 0.00005);
                    let vn = self.velocity.dot(n);
                    if vn < 0. {
                        self.velocity -= n * vn;
                    }
                }
            }
        }
        let escaped = self.feet.horiz().len() > 2750.;
        #[cfg(feature = "partition")]
        let escaped = if partitioned {
            self.outside_partition()
        } else {
            escaped
        };
        if self.feet.y < -130. || escaped {
            self.respawn();
            return;
        }
        let walk_speed = self.velocity.horiz().len();
        if self.grounded {
            self.bob += walk_speed * STEP * 2.2;
        }
        let dy = self.feet.y + EYE;
        self.visual_y = if self.grounded {
            mix(self.visual_y, dy, 0.225).clamp(dy - 0.37, dy + 0.28)
        } else {
            dy
        };
        self.camera.pos = self.feet;
        self.camera.pos.y = self.visual_y
            + if self.grounded {
                0.019 * self.bob.sin() * saturate(walk_speed / 4.)
            } else {
                0.
            };
    }
}
