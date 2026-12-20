use super::*;
#[cfg(feature = "chaos_limits")]
mod limits;
#[cfg(feature = "chaos_limits")]
mod motor;
#[cfg(feature = "chaos_sliders")]
mod slider;

#[cfg(feature = "checkpoint")]
#[path = "../checkpoint/joints.rs"]
mod saved;

/// A hinge axis is in world space at creation. Both local axes are saved
/// so the joint can move freely with either body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    Distance(f32),
    Rope(f32),
    Ball,
    Hinge(V3),
    #[cfg(feature = "chaos_sliders")]
    Slider {
        axis: V3,
        travel: Option<f32>,
    },
    Weld,
}

impl JointKind {
    fn locks_rotation(self) -> bool {
        match self {
            Self::Weld => true,
            #[cfg(feature = "chaos_sliders")]
            Self::Slider { .. } => true,
            _ => false,
        }
    }
}

/// Positive infinity leaves a threshold disabled. Linear and angular limits
/// are independent and apply to the net reaction in one fixed step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointDesc {
    pub a: Anchor,
    pub b: Anchor,
    pub kind: JointKind,
    pub break_impulse: f32,
    pub break_angular_impulse: f32,
}

impl JointDesc {
    pub fn ball(a: Anchor, b: Anchor) -> Self {
        Self {
            a,
            b,
            kind: JointKind::Ball,
            break_impulse: f32::INFINITY,
            break_angular_impulse: f32::INFINITY,
        }
    }

    /// Rod with a fixed positive rest length in metres.
    pub fn distance(a: Anchor, b: Anchor, length: f32) -> Self {
        Self {
            kind: JointKind::Distance(length),
            ..Self::ball(a, b)
        }
    }

    /// A slack rope only transmits tension.
    pub fn rope(a: Anchor, b: Anchor, length: f32) -> Self {
        Self {
            kind: JointKind::Rope(length),
            ..Self::ball(a, b)
        }
    }

    pub fn hinge(a: Anchor, b: Anchor, axis: V3) -> Self {
        Self {
            kind: JointKind::Hinge(axis),
            ..Self::ball(a, b)
        }
    }

    /// Preserve the initial relative orientation while bringing the two
    /// anchors together.
    pub fn weld(a: Anchor, b: Anchor) -> Self {
        Self {
            kind: JointKind::Weld,
            ..Self::ball(a, b)
        }
    }

    pub fn breakable(mut self, newton_seconds: f32) -> Self {
        self.break_impulse = newton_seconds;
        self
    }

    pub fn breakable_torque(mut self, newton_metre_seconds: f32) -> Self {
        self.break_angular_impulse = newton_metre_seconds;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BreakEvent {
    pub joint: u32,
    pub point: V3,
    pub impulse: f32,
    pub angular_impulse: f32,
}

#[derive(Clone, Copy, Default)]
struct Row {
    axis: V3,
    response: V3,
    mass: f32,
}

#[derive(Default)]
struct Rows {
    rows: [Row; 3],
    count: usize,
    target: V3,
    impulse: V3,
}

impl Rows {
    /// Factor the effective mass block once. Orthogonalize in the inverse
    /// mass metric so all constrained directions can be solved together.
    /// The fracture limit then acts on a vector even in the first iteration.
    fn push(&mut self, mut axis: V3, mut response: V3) {
        for row in &self.rows[..self.count] {
            let k = row.axis.dot(response) * row.mass;
            axis -= row.axis * k;
            response -= row.response * k;
        }
        let inverse = axis.dot(response);
        if inverse > 0. && inverse.recip().is_finite() {
            self.rows[self.count] = Row {
                axis,
                response,
                mass: inverse.recip(),
            };
            self.count += 1;
        }
    }

    fn set_bias(&mut self, error: V3, speed_limit: f32) {
        self.target = error * (-0.25 / STEP);
        if self.target.len2() > speed_limit * speed_limit {
            self.target = self.target.norm() * speed_limit;
        }
    }

    fn reaction(&mut self, velocity: V3, limit: f32, tension_only: bool) -> (V3, bool) {
        let residual = self.target - velocity;
        let mut next = self.impulse;
        for row in &self.rows[..self.count] {
            next += row.axis * (residual.dot(row.axis) * row.mass);
        }
        if tension_only && self.rows[0].axis.dot(next) > 0. {
            next = ZERO;
        }
        self.finish(next, limit)
    }

    fn finish(&mut self, mut next: V3, limit: f32) -> (V3, bool) {
        let broken = next.len2() > limit * limit;
        if broken {
            // Transfer only the sustainable impulse, leaving excess
            // momentum on the separated parts.
            next = next.norm() * limit;
        }
        let increment = next - self.impulse;
        self.impulse = next;
        (increment, broken)
    }
}

/// Joint runtime state. Read the actual impulse on each step. After
/// fracture the final reaction stays available until repair or removal.
pub struct Joint {
    desc: JointDesc,
    broken: bool,
    relative: Quat,
    axis_a: V3,
    axis_b: V3,
    last_axis: V3,
    #[cfg(feature = "chaos_sliders")]
    slide: f32,
    ra: V3,
    rb: V3,
    point: V3,
    linear: Rows,
    angular: Rows,
    #[cfg(feature = "chaos_limits")]
    limits: Option<limits::Limits>,
    #[cfg(feature = "chaos_limits")]
    motor: Option<motor::Motor>,
}

fn threshold_ok(limit: f32) -> bool {
    limit > 0.
}

impl Physics {
    pub fn add_joint(&mut self, desc: JointDesc) -> Result<u32, String> {
        desc.a.validate(self)?;
        desc.b.validate(self)?;
        let a = &self.bodies[desc.a.body];
        let b = &self.bodies[desc.b.body];
        if desc.a.body == desc.b.body || !(a.dynamic() || b.dynamic()) {
            return Err("select two different bodies including at least one dynamic body".into());
        }
        if !threshold_ok(desc.break_impulse) || !threshold_ok(desc.break_angular_impulse) {
            return Err("joint limits must be positive or infinity".into());
        }
        let axis = match desc.kind {
            JointKind::Distance(length) | JointKind::Rope(length)
                if !(0.0001..=1.0e6).contains(&length) =>
            {
                return Err("use a positive distance or a ball joint for coincident anchors".into())
            }
            JointKind::Hinge(axis) => {
                if !valid_vec(axis) || axis.len2() < 1e-12 {
                    return Err("hinge axis must be finite and nonzero".into());
                }
                axis.norm()
            }
            #[cfg(feature = "chaos_sliders")]
            JointKind::Slider { axis, travel } => {
                if !valid_vec(axis)
                    || axis.len2() < 1e-12
                    || travel.is_some_and(|t| !(1e-6..=1e6).contains(&t))
                {
                    return Err("invalid slider axis or travel".into());
                }
                axis.norm()
            }
            _ => X,
        };
        let joint = Joint {
            desc,
            broken: false,
            relative: b.q.conjugate() * a.q,
            axis_a: a.q.conjugate().rotate(axis),
            axis_b: b.q.conjugate().rotate(axis),
            last_axis: X,
            #[cfg(feature = "chaos_sliders")]
            slide: 0.,
            ra: ZERO,
            rb: ZERO,
            point: ZERO,
            linear: Rows::default(),
            angular: Rows::default(),
            #[cfg(feature = "chaos_limits")]
            limits: None,
            #[cfg(feature = "chaos_limits")]
            motor: None,
        };
        self.constraints.joints.insert(joint)
    }
}

impl Joint {
    pub fn desc(&self) -> JointDesc {
        self.desc
    }
    pub fn broken(&self) -> bool {
        self.broken
    }
    pub fn impulse(&self) -> f32 {
        self.linear.impulse.len()
    }
    pub fn angular_impulse(&self) -> f32 {
        self.angular.impulse.len()
    }

    /// Change both thresholds atomically. This does not reattach a broken joint.
    pub fn set_limits(&mut self, linear: f32, angular: f32) -> Result<(), String> {
        if !threshold_ok(linear) || !threshold_ok(angular) {
            return Err("joint limits must be positive or infinity".into());
        }
        self.desc.break_impulse = linear;
        self.desc.break_angular_impulse = angular;
        Ok(())
    }

    /// Restore the original anchors and reference orientation.
    pub fn repair(&mut self) {
        self.broken = false;
        self.linear = Rows::default();
        self.angular = Rows::default();
    }

    fn active(&self, bodies: &[Body]) -> bool {
        !self.broken
            && [self.desc.a.body, self.desc.b.body]
                .iter()
                .all(|&id| bodies.get(id).is_some_and(|b| b.enabled))
    }

    pub(super) fn wake(&self, bodies: &mut [Body]) {
        if self.active(bodies) {
            for id in [self.desc.a.body, self.desc.b.body] {
                if bodies[id].dynamic() {
                    bodies[id].sleep = 0;
                }
            }
        }
    }

    pub(super) fn prepare(&mut self, bodies: &[Body]) {
        if self.broken {
            return;
        }
        self.linear = Rows::default();
        self.angular = Rows::default();
        if !self.active(bodies) {
            return;
        }

        let a = &bodies[self.desc.a.body];
        let b = &bodies[self.desc.b.body];
        #[cfg(feature = "chaos_limits")]
        if let Some(limits) = &mut self.limits {
            limits.prepare(a, b, self.relative);
        }
        #[cfg(feature = "chaos_limits")]
        if let Some(motor) = &mut self.motor {
            motor.impulse = 0.;
        }
        self.ra = a.q.rotate(self.desc.a.local);
        self.rb = b.q.rotate(self.desc.b.local);
        let pa = a.p + self.ra;
        let pb = b.p + self.rb;
        let offset = pa - pb;
        self.point = (pa + pb) * 0.5;
        #[cfg(feature = "chaos_sliders")]
        if matches!(self.desc.kind, JointKind::Slider { .. }) {
            self.prepare_guide(a, b, offset);
        }
        let response = |axis: V3| {
            axis * (a.inv_mass + b.inv_mass)
                + a.inertia(self.ra.cross(axis)).cross(self.ra)
                + b.inertia(self.rb.cross(axis)).cross(self.rb)
        };
        match self.desc.kind {
            #[cfg(feature = "chaos_sliders")]
            JointKind::Slider { travel, .. } => {
                let rail = self.last_axis;
                let t = rail.cross(if rail.x.abs() < 0.8 { X } else { Y }).norm();
                self.linear.set_bias(offset - rail * self.slide, 5.);
                for axis in [t, rail.cross(t)] {
                    self.linear.push(axis, response(axis));
                }
                if travel.is_some() {
                    self.linear.push(rail, response(rail));
                }
            }
            JointKind::Distance(length) | JointKind::Rope(length) => {
                let distance = offset.len();
                if matches!(self.desc.kind, JointKind::Rope(_)) && distance < length {
                    return;
                }
                if distance > 1e-6 {
                    self.last_axis = offset / distance;
                }
                self.linear
                    .set_bias(self.last_axis * (distance - length), 5.);
                self.linear.push(self.last_axis, response(self.last_axis));
            }
            _ => {
                self.linear.set_bias(offset, 5.);
                for axis in [X, Y, Z] {
                    self.linear.push(axis, response(axis));
                }
            }
        }
        let response = |axis: V3| a.inertia(axis) + b.inertia(axis);
        match self.desc.kind {
            JointKind::Hinge(_) => {
                let u = a.q.rotate(self.axis_a).norm();
                let n = b.q.rotate(self.axis_b).norm();
                let t = n.cross(if n.x.abs() < 0.8 { X } else { Y }).norm();
                let cross = n.cross(u);
                let sine = cross.len();
                let cos = n.dot(u);
                let error = if sine > 1e-6 {
                    cross * (sine.atan2(cos) / sine)
                } else if cos < 0. {
                    t * PI
                } else {
                    cross
                };
                self.angular.set_bias(error, 8.);
                for axis in [t, n.cross(t)] {
                    self.angular.push(axis, response(axis));
                }
            }
            kind if kind.locks_rotation() => {
                let diff = a.q * (b.q * self.relative).conjugate();
                let axis = diff.xyz * diff.w.signum();
                let s = axis.len();
                let error = if s > 1e-6 {
                    axis * (2. * s.atan2(diff.w.abs()) / s)
                } else {
                    axis * 2.
                };
                self.angular.set_bias(error, 8.);
                for axis in [X, Y, Z] {
                    self.angular.push(axis, response(axis));
                }
            }
            _ => {}
        }
    }

    pub(super) fn solve(&mut self, id: u32, bodies: &mut [Body]) -> Option<BreakEvent> {
        if self.broken {
            return None;
        }
        let ia = self.desc.a.body;
        let ib = self.desc.b.body;
        let rope = matches!(self.desc.kind, JointKind::Rope(_));
        if self.linear.count != 0 {
            let rel = bodies[ia].point_speed(self.ra) - bodies[ib].point_speed(self.rb);
            let (j, broken) = match self.desc.kind {
                #[cfg(feature = "chaos_sliders")]
                JointKind::Slider {
                    travel: Some(limit),
                    ..
                } if self.linear.count == 3 => self.slide_reaction(rel, limit),
                _ => self.linear.reaction(rel, self.desc.break_impulse, rope),
            };
            bodies[ia].impulse(j, self.ra);
            bodies[ib].impulse(-j, self.rb);
            if broken {
                return Some(self.fracture(id));
            }
        }
        #[cfg(feature = "chaos_limits")]
        if let Some(motor) = &mut self.motor {
            let axis = self
                .limits
                .as_ref()
                .map_or(self.axis_b, |frame| frame.basis[0]);
            if self.linear.count != 0
                && motor.solve(
                    bodies,
                    ia,
                    ib,
                    axis,
                    &mut self.angular.impulse,
                    self.desc.break_angular_impulse,
                )
            {
                return Some(self.fracture(id));
            }
        }
        #[cfg(feature = "chaos_limits")]
        if let Some(limits) = &mut self.limits {
            if self.linear.count != 0
                && limits.solve(
                    bodies,
                    ia,
                    ib,
                    &mut self.angular.impulse,
                    self.desc.break_angular_impulse,
                )
            {
                return Some(self.fracture(id));
            }
        }
        if self.angular.count != 0 {
            let rel = bodies[ia].spin - bodies[ib].spin;
            let (j, broken) = self
                .angular
                .reaction(rel, self.desc.break_angular_impulse, false);
            bodies[ia].spin += bodies[ia].inertia(j);
            bodies[ib].spin -= bodies[ib].inertia(j);
            if broken {
                return Some(self.fracture(id));
            }
        }
        None
    }

    fn fracture(&mut self, id: u32) -> BreakEvent {
        self.broken = true;
        BreakEvent {
            joint: id,
            point: self.point,
            impulse: self.impulse(),
            angular_impulse: self.angular_impulse(),
        }
    }
}
