use super::*;

#[cfg(feature = "checkpoint")]
#[path = "../checkpoint/wheels.rs"]
mod saved;

/// Four equal tyres. Mounts are at (+/-track/2, mount_y, +/-wheelbase/2)
/// in chassis space. Local -Z points forwards. Positive steering turns right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleConfig {
    pub track: f32,
    pub wheelbase: f32,
    pub mount_y: f32,
    pub radius: f32,
    pub rest_length: f32,
    /// Spring constant of each strut in N/m.
    pub stiffness: f32,
    /// Viscous damping of each strut in N s/m.
    pub damping: f32,
    /// Combined longitudinal and lateral friction coefficient at nominal grip.
    pub grip: f32,
    /// Total driving and braking force in N, shared by all four wheels.
    pub drive_force: f32,
    pub brake_force: f32,
    /// Drive torque fades over the final quarter of this speed range in m/s.
    pub max_speed: f32,
    /// Steering angle of the centre of the front axle in radians.
    pub max_steer: f32,
}

impl Default for VehicleConfig {
    fn default() -> Self {
        Self {
            track: 1.55,
            wheelbase: 2.68,
            mount_y: 0.,
            radius: 0.33,
            rest_length: 0.35,
            stiffness: 36000.,
            damping: 3700.,
            grip: 1.15,
            drive_force: 9500.,
            brake_force: 16500.,
            max_speed: 34.,
            max_steer: 0.48,
        }
    }
}

impl VehicleConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.05..=100.0).contains(&self.track)
            || !(0.05..=100.0).contains(&self.wheelbase)
            || !(-25.0..=25.0).contains(&self.mount_y)
            || !(0.01..=10.0).contains(&self.radius)
            || !(0.01..=10.0).contains(&self.rest_length)
            || !(1.0..=1.0e8).contains(&self.stiffness)
            || !(0.0..=1.0e7).contains(&self.damping)
            || !(0.0..=8.0).contains(&self.grip)
            || !(0.0..=1.0e8).contains(&self.drive_force)
            || !(0.0..=1.0e8).contains(&self.brake_force)
            || !(0.1..=1000.0).contains(&self.max_speed)
            || !(0.0..=1.4).contains(&self.max_steer)
            || self.max_steer.tan() * self.track * 0.5 >= self.wheelbase
        {
            return Err("invalid suspension, steering or drive parameters".into());
        }
        Ok(())
    }

    fn mount(self, index: usize) -> V3 {
        v(
            self.track * side(index),
            self.mount_y,
            self.wheelbase * if index < 2 { -0.5 } else { 0.5 },
        )
    }
}

/// Signed throttle and steering in `[-1,1]`. Brake in `[0,1]` takes priority.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
}

/// Current wheel pose including steering and rolling. Compression is in
/// metres, load in N, spin in rad/s and both angles in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    pub center: V3,
    pub rotation: Quat,
    pub contact: Option<RayHit>,
    pub compression: f32,
    pub load: f32,
    pub steer: f32,
    pub spin: f32,
    pub angle: f32,
}

#[derive(Clone, Copy, Default)]
struct Patch {
    support: usize,
    arm: V3,
    other: V3,
    n: V3,
    forward: V3,
    right: V3,
    gamma: f32,
    bias: f32,
    normal_mass: f32,
    side_mass: f32,
    forward_mass: f32,
    grip: f32,
    drive: f32,
    brake: f32,
    normal_j: f32,
    side_j: f32,
    forward_j: f32,
}

fn side(i: usize) -> f32 {
    if i & 1 == 0 {
        -0.5
    } else {
        0.5
    }
}

fn steering(config: VehicleConfig, steer: f32, i: usize) -> f32 {
    if i >= 2 || steer == 0. || config.max_steer == 0. {
        return 0.;
    }
    // Ackermann geometry. Both front tyre axes meet at the same turn centre.
    let radius = config.wheelbase / (steer.abs() * config.max_steer).tan();
    config
        .wheelbase
        .atan2(radius - steer.signum() * config.track * side(i))
        .copysign(steer)
}

/// A massless ray suspension attached to one existing dynamic chassis.
pub struct Vehicle {
    body: usize,
    config: VehicleConfig,
    input: Drive,
    speed: f32,
    wheels: [Wheel; 4],
    patches: [Patch; 4],
}

impl Physics {
    pub fn add_vehicle(&mut self, body: usize, config: VehicleConfig) -> Result<u32, String> {
        check_body(self, body)?;
        config.validate()?;
        let b = &self.bodies[body];
        if !b.dynamic()
            || self
                .constraints
                .vehicles
                .iter()
                .any(|(_, car)| car.body == body)
        {
            return Err("use a dynamic chassis without another suspension".into());
        }
        self.constraints
            .vehicles
            .insert(Vehicle::initial(body, config, b))
    }
}

impl Vehicle {
    fn initial(body: usize, config: VehicleConfig, b: &Body) -> Self {
        Self {
            body,
            config,
            input: Drive::default(),
            speed: -b.velocity.dot(b.axes[2]),
            wheels: std::array::from_fn(|i| Wheel {
                center: b.p + b.q.rotate(config.mount(i) - Y * config.rest_length),
                rotation: b.q,
                ..Wheel::default()
            }),
            patches: [Patch::default(); 4],
        }
    }

    #[cfg(feature = "chaos_vehicles")]
    pub(crate) fn reset(&mut self, b: &Body) {
        *self = Self::initial(self.body, self.config, b);
    }

    pub fn body(&self) -> usize {
        self.body
    }
    pub fn config(&self) -> VehicleConfig {
        self.config
    }
    pub fn input(&self) -> Drive {
        self.input
    }
    pub fn speed(&self) -> f32 {
        self.speed
    }
    /// Front left, front right, rear left, rear right.
    pub fn wheels(&self) -> &[Wheel; 4] {
        &self.wheels
    }

    pub fn set_input(&mut self, input: Drive) -> Result<(), String> {
        if !(-1.0..=1.0).contains(&input.steer)
            || !(-1.0..=1.0).contains(&input.throttle)
            || !(0.0..=1.0).contains(&input.brake)
        {
            return Err("steering/throttle must be in [-1,1] and brake in [0,1]".into());
        }
        self.input = input;
        Ok(())
    }

    pub(super) fn wake(&self, bodies: &mut [Body]) {
        if let Some(b) = bodies.get_mut(self.body) {
            if b.enabled && b.dynamic() {
                b.sleep = 0;
            }
        }
    }

    pub(super) fn prepare(&mut self, world: &mut Physics, ground: &Ground, gravity: f32) {
        for wheel in &mut self.wheels {
            wheel.contact = None;
            wheel.compression = 0.;
            wheel.load = 0.;
        }
        self.speed = 0.;
        let Some(&b) = world
            .bodies
            .get(self.body)
            .filter(|b| b.enabled && b.dynamic())
        else {
            return;
        };
        let config = self.config;
        let up = b.axes[1];
        for (i, wheel) in self.wheels.iter_mut().enumerate() {
            wheel.steer = steering(config, self.input.steer, i);
            let origin = b.p + b.q.rotate(config.mount(i));
            let max_dist = config.rest_length + config.radius / 0.4;
            let Some(hit) = world.cast_ray(ground, origin, -up, max_dist, Some(self.body)) else {
                continue;
            };
            let alignment = hit.normal.dot(up);
            if alignment < 0.4 {
                continue;
            }
            let length = hit.distance - config.radius / alignment;
            if length > config.rest_length {
                continue;
            }
            wheel.compression = (config.rest_length - length).clamp(0., config.rest_length);
            wheel.contact = Some(hit);

            let other = &mut world.bodies[hit.body];
            if other.dynamic() {
                other.sleep = 0;
            }
            let arm = hit.point - b.p;
            let rb = hit.point - other.p;
            let axis_mass = |dir| b.radius_mass(arm, dir) + other.radius_mass(rb, dir);
            let axle = b.q.rotate(Quat::axis(Y, -wheel.steer).rotate(X));
            let forward = hit.normal.cross(axle).norm();
            let right = forward.cross(hit.normal);
            let speed = (b.point_speed(arm) - other.point_speed(rb)).dot(forward);
            let input = self.input;
            let drive = input.throttle
                * (1. - input.brake)
                * config.drive_force
                * (1. - smooth(0.75, 1., speed * input.throttle.signum() / config.max_speed));

            // Backward Euler spring in the strut axis. Project velocities and
            // forces via the contact normal. The base engine integrates positions
            // before impulses, so predict next tick's relative gravity kick.
            let viscous = config.damping + STEP * config.stiffness;
            let gamma = alignment * alignment / (STEP * viscous);
            let next_gravity = if other.dynamic() {
                0.
            } else {
                gravity * STEP * hit.normal.y
            };
            self.patches[i] = Patch {
                support: hit.body,
                arm,
                other: rb,
                n: hit.normal,
                forward,
                right,
                gamma,
                bias: wheel.compression * config.stiffness * alignment / viscous + next_gravity,
                normal_mass: (axis_mass(hit.normal) + gamma).recip(),
                side_mass: axis_mass(right).recip(),
                forward_mass: axis_mass(forward).recip(),
                grip: config.grip * (other.friction / 0.83).clamp(0., 2.),
                drive: drive * STEP * 0.25,
                brake: input.brake * config.brake_force * STEP * 0.25,
                ..Patch::default()
            };
        }
    }

    pub(super) fn solve(&mut self, bodies: &mut [Body]) {
        for (i, p) in self.patches.iter_mut().enumerate() {
            if self.wheels[i].contact.is_none() {
                continue;
            }
            let a = &bodies[self.body];
            let b = &bodies[p.support];
            let relative = a.point_speed(p.arm) - b.point_speed(p.other);
            let j = (p.bias - relative.dot(p.n) - p.gamma * p.normal_j) * p.normal_mass;
            let normal_j = (p.normal_j + j).max(0.);

            // One tyre friction circle. Braking targets zero relative speed,
            // so full braking never continually powers the vehicle in reverse.
            let mut side_j = p.side_j - relative.dot(p.right) * p.side_mass;
            let mut forward_j = (p.forward_j - relative.dot(p.forward) * p.forward_mass)
                .clamp(p.drive - p.brake, p.drive + p.brake);
            let limit = normal_j * p.grip;
            let amount = side_j * side_j + forward_j * forward_j;
            if amount > limit * limit {
                let fraction = limit / amount.sqrt();
                side_j *= fraction;
                forward_j *= fraction;
            }
            let delta = p.n * (normal_j - p.normal_j)
                + p.forward * (forward_j - p.forward_j)
                + p.right * (side_j - p.side_j);
            p.normal_j = normal_j;
            p.forward_j = forward_j;
            p.side_j = side_j;
            bodies[self.body].impulse(delta, p.arm);
            bodies[p.support].impulse(-delta, p.other);
        }
    }

    pub(super) fn finish(&mut self, bodies: &[Body]) {
        let Some(b) = bodies.get(self.body).filter(|b| b.enabled && b.dynamic()) else {
            return;
        };
        self.speed = -b.velocity.dot(b.axes[2]);
        for (i, wheel) in self.wheels.iter_mut().enumerate() {
            let mount = self.config.mount(i);
            let p = &self.patches[i];
            wheel.center = b.p
                + b.q
                    .rotate(mount - Y * (self.config.rest_length - wheel.compression));
            if wheel.contact.is_some() {
                wheel.load = p.normal_j / STEP;
                let rel = b.point_speed(p.arm) - bodies[p.support].point_speed(p.other);
                wheel.spin = rel.dot(p.forward) / self.config.radius;
            } else {
                wheel.spin *= 1. - STEP * (1. + self.input.brake * 35.);
            }
            wheel.angle = (wheel.angle + wheel.spin * STEP).rem_euclid(TAU);
            wheel.rotation = b.q * Quat::axis(Y, -wheel.steer) * Quat::axis(X, -wheel.angle);
        }
    }
}
