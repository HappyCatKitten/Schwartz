//! Point-supported rigid hull dynamics. SI units, local +X toward the bow,
//! +Y up, +Z starboard. The default fishing boat uses the measured body,
//! point transforms and controls exported from OceanResearch. It can be
//! stepped without an Engine, collision world, scene, or graphics device.
use crate::math::{v, Quat, V3, X, Y, Z, ZERO};
use crate::swell::{Field, Swell};

const HZ: f32 = 120.;
const DT: f32 = 1. / HZ;
const POINTS: [V3; 6] = [
    v(1.7, -0.1, -1.8),
    v(1.7, -0.1, 1.8),
    v(-1.8, -0.1, -1.8),
    v(-1.8, -0.1, 1.8),
    v(-6.5, 0.4, 1.8),
    v(-6.5, 0.4, -1.8),
];

/// Body-local attachment points, principal inertia (kg m²), propulsion
/// force (N), speed gates (m/s) and total wet spring/damping coefficients.
#[derive(Clone, Copy, Debug)]
pub struct Hull<'a> {
    pub mass: f32,
    pub center_of_mass: V3,
    pub inertia: V3,
    pub points: &'a [V3],
    pub propeller: V3,
    pub engine_force: f32,
    pub max_forward_speed: f32,
    pub max_reverse_speed: f32,
    pub steering_torque: f32,
    pub min_steering_speed: f32,
    pub full_steering_speed: f32,
    pub yaw_drag_strength: f32,
    pub buoyancy_strength: f32,
    pub buoyancy_damping: f32,
    pub upright_strength: f32,
    pub upright_damping: f32,
    pub water_drag: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub float_height_offset: f32,
}

impl Default for Hull<'_> {
    fn default() -> Self {
        Self {
            mass: 29_707.238,
            // Measured in the assembled actor. The source mesh has forward
            // along local Y, so its XYZ tensor becomes YZX in hull axes.
            center_of_mass: v(-0.588_209_4, 2.797_956, 0.000_019_63),
            inertia: v(428_554.16, 467_493.7, 678_288.6),
            propeller: v(-5.5, 0., 0.),
            points: &POINTS,
            engine_force: 200_000.,
            max_forward_speed: 12.,
            max_reverse_speed: 4.,
            steering_torque: 6.,
            min_steering_speed: 0.5,
            full_steering_speed: 6.,
            yaw_drag_strength: 2.,
            buoyancy_strength: 500_000.,
            buoyancy_damping: 250_000.,
            upright_strength: 5.,
            upright_damping: 2.,
            water_drag: 3.,
            linear_damping: 0.1,
            angular_damping: 4.,
            float_height_offset: 0.,
        }
    }
}

impl Hull<'_> {
    /// Reject configurations too stiff for the fixed integrator. Each point
    /// couples linear and angular damping through its lever about the COM.
    pub fn valid(&self) -> bool {
        let local = |p: V3| p.finite() && p.abs().max_component() <= 100.;
        let inertia = self.inertia.min_component();
        if self.points.is_empty()
            || !local(self.propeller)
            || !local(self.center_of_mass)
            || !(0.1..=1e9).contains(&self.mass)
            || !self.inertia.finite()
            || inertia <= 0.
            || self.inertia.max_component() > 1e12
            || !(0.0..=500.).contains(&self.max_forward_speed)
            || !(0.0..=500.).contains(&self.max_reverse_speed)
            || !(0.0..=500.).contains(&self.min_steering_speed)
            || !(self.min_steering_speed < self.full_steering_speed
                && self.full_steering_speed <= 500.)
            || !(-100.0..=100.).contains(&self.float_height_offset)
            || !(0.0..=500.).contains(&(self.engine_force / self.mass))
            || self.engine_force * (self.propeller - self.center_of_mass).cross(X).len() / inertia
                > 500.
            || !(0.0..=1e12).contains(&self.buoyancy_strength)
            || !(0.0..=1e12).contains(&self.buoyancy_damping)
            || ![
                self.steering_torque,
                self.yaw_drag_strength,
                self.upright_strength,
                self.upright_damping,
                self.water_drag,
                self.linear_damping,
                self.angular_damping,
            ]
            .iter()
            .all(|v| (0.0..=100.).contains(v))
        {
            return false;
        }
        let mut r2 = 0.;
        for &p in self.points {
            if !local(p) {
                return false;
            }
            r2 += (p - self.center_of_mass).len2();
        }
        let inverse = self.mass.recip() + r2 / self.points.len() as f32 / inertia;
        DT * (self.buoyancy_damping + DT * self.buoyancy_strength) * inverse < 1.5
    }
}

/// The position refers to the mesh pivot. Velocity is that of the centre of
/// mass. Positive heading turns +X toward +Z, pitch lifts the bow and roll
/// lowers starboard. Body angular rates use the same signs, in radians/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boat {
    pub position: V3,
    pub velocity: V3,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub yaw_rate: f32,
    pub pitch_rate: f32,
    pub roll_rate: f32,
    /// Fraction of a 120 Hz tick carried between calls.
    pub phase: f32,
}

impl Default for Boat {
    fn default() -> Self {
        Self {
            position: v(-16.2, 4., 23.8),
            velocity: ZERO,
            heading: 0.,
            pitch: 0.,
            roll: 0.,
            yaw_rate: 0.,
            pitch_rate: 0.,
            roll_rate: 0.,
            phase: 0.,
        }
    }
}

/// Sample the surface against the same end-of-frame wave clock used for
/// rendering. Throttle and steering are signed analog inputs in [-1, 1].
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    pub seconds: f32,
    pub sea_level: f32,
    pub throttle: f32,
    pub steer: f32,
}

impl Boat {
    pub fn orientation(&self) -> Quat {
        Quat::axis(Y, -self.heading) * Quat::axis(Z, self.pitch) * Quat::axis(X, self.roll)
    }

    /// Actor angles in degrees for a +Z nose model with a Y=90° bind pose.
    pub fn mesh_rotation(&self) -> V3 {
        v(
            -self.pitch.to_degrees(),
            90. - self.heading.to_degrees(),
            self.roll.to_degrees(),
        )
    }

    pub fn world_point(&self, local: V3) -> V3 {
        self.position + self.orientation().rotate(local)
    }

    fn valid(&self) -> bool {
        self.position.finite()
            && self.position.abs().max_component() <= 1e6
            && self.velocity.finite()
            && self.velocity.abs().max_component() <= 1e4
            && [self.heading, self.pitch, self.roll]
                .iter()
                .all(|v| (-1e4..=1e4).contains(v))
            && [self.yaw_rate, self.pitch_rate, self.roll_rate]
                .iter()
                .all(|v| (-200.0..=200.).contains(v))
            && (0.0..1.).contains(&self.phase)
    }

    /// Advances at most one second per call. None means a still sea.
    /// On invalid input or a divergent pose the old state is left intact.
    pub fn step(
        &mut self,
        hull: &Hull<'_>,
        swell: Option<&Swell>,
        dt: f32,
        drive: Drive,
    ) -> Result<(), &'static str> {
        if !(0.0..=1.).contains(&dt)
            || !(0.0..=1e6).contains(&drive.seconds)
            || !(-1e5..=1e5).contains(&drive.sea_level)
            || !(-1.0..=1.).contains(&drive.throttle)
            || !(-1.0..=1.).contains(&drive.steer)
            || !hull.valid()
            || !self.valid()
            || swell.is_some_and(|s| !s.valid())
        {
            return Err("Invalid boat, hull, waves or drive inputs");
        }
        let mut next = *self;
        let ticks = self.phase + dt * HZ;
        // A 144 Hz clock can sum six frames to just below five ticks.
        // Snap within 83 ns of a boundary instead of losing a whole tick.
        let count = if dt > 0. { (ticks + 1e-5).floor() } else { 0. };
        next.phase = (ticks - count).max(0.);
        for i in (0..count as usize).rev() {
            let time = drive.seconds - (i as f32 + next.phase) * DT;
            let surface = swell.map(|s| s.at(time));
            next.advance(hull, surface.as_ref(), drive);
            if !next.valid() {
                return Err("Unstable boat state");
            }
        }
        *self = next;
        Ok(())
    }

    fn advance(&mut self, h: &Hull<'_>, surface: Option<&Field>, drive: Drive) {
        let mut q = self.orientation();
        let vertical = q.conjugate().rotate(Y);
        let forward = q.rotate(X);
        let center = q.rotate(h.center_of_mass);
        let mut omega = v(self.roll_rate, -self.yaw_rate, self.pitch_rate);
        let speed = forward.dot(self.velocity);
        let mut thrust = 0.;
        if drive.throttle > 0.01 && speed < h.max_forward_speed
            || drive.throttle < -0.01 && speed > -h.max_reverse_speed
        {
            thrust = h.engine_force * drive.throttle;
        }

        // World forces act through a COM-relative lever in body coordinates.
        // Match the source wet-only spring law, including its world-space
        // point velocity and last-probe horizontal water drift.
        let mut torque = (h.propeller - h.center_of_mass).cross(X) * thrust;
        let mut lift = 0.;
        let mut flow = ZERO;
        for &point in h.points {
            let arm = point - h.center_of_mass;
            let world = self.position + q.rotate(point);
            let mut depth = drive.sea_level + h.float_height_offset - world.y;
            if let Some(field) = surface {
                let sample = field.sample(world.x, world.z);
                depth += sample.height;
                flow = sample.velocity;
            }
            if depth > 0. {
                let axis = arm.cross(vertical);
                let vy = self.velocity.y + omega.dot(axis);
                let force =
                    (depth * h.buoyancy_strength - vy * h.buoyancy_damping) / h.points.len() as f32;
                lift += force;
                torque += axis * force;
            }
        }

        let acceleration = forward * (thrust / h.mass)
            + Y * (lift / h.mass - 9.8)
            + (flow - self.velocity).horiz() * h.water_drag;
        self.velocity = (self.velocity + acceleration * DT) / (1. + DT * h.linear_damping);
        let mut spin = torque * h.inertia.recip() + Y.cross(vertical) * h.upright_strength;
        if drive.steer.abs() > 0.01 {
            let response = ((speed.abs() - h.min_steering_speed)
                / (h.full_steering_speed - h.min_steering_speed))
                .clamp(0., 1.);
            spin.y -= drive.steer * response * speed.signum() * h.steering_torque;
        }
        let damping = 1. + DT * (h.angular_damping + h.upright_damping);
        omega = (omega + spin * DT)
            * v(
                1. / damping,
                1. / (damping + DT * h.yaw_drag_strength),
                1. / damping,
            );
        self.roll_rate = omega.x;
        self.yaw_rate = -omega.y;
        self.pitch_rate = omega.z;
        q.integrate(q.rotate(omega), DT);
        let [f, u, s] = q.axes();
        // Integrate the shortest heading change, preserving full turns for
        // chase cameras interpolating across the -π / π boundary.
        let turn = (f.z * forward.x - f.x * forward.z).atan2(f.x * forward.x + f.z * forward.z);
        self.heading += turn;
        self.pitch = f.y.atan2(f.horiz().len());
        self.roll = (-s.y).atan2(u.y);
        self.position += self.velocity * DT + (center - q.rotate(h.center_of_mass));
    }
}

/// World position and heading keep f32 precision. The four older samples
/// are relative to the current stern in steps of 1/128 m (±256 m).
#[cfg(feature = "renderer")]
pub(crate) fn pack_wake(p: [f32; 13]) -> Result<[[u32; 4]; 2], &'static str> {
    if p.iter().any(|v| !v.is_finite() || v.abs() > 1e6)
        || !(0.0..=64.).contains(&p[3])
        || !(0.05..=32.).contains(&p[4])
    {
        return Err("Invalid wake origin, heading, speed or half-beam");
    }
    let encode = |x: f32| ((x * 128.).round() as i32 as u32) & 65535;
    let mut trail = [0; 4];
    for (out, xz) in trail.iter_mut().zip(p[5..].chunks_exact(2)) {
        let dx = xz[0] - p[0];
        let dz = xz[1] - p[1];
        if dx.abs().max(dz.abs()) >= 255.99 {
            return Err("Wake exceeds the 256 m history window");
        }
        *out = encode(dx) | (encode(dz) << 16);
    }
    let props = (p[3] * 512.).round() as u32 | (((p[4] * 1024.).round() as u32) << 16);
    Ok([
        [p[0].to_bits(), p[1].to_bits(), p[2].to_bits(), props],
        trail,
    ])
}

#[cfg(test)]
mod tests;
