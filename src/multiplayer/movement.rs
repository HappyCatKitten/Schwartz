use super::{Error, Result, HZ};
use crate::math::{v, V3};

/// Quantized world state shared by prediction, authority and the wire format.
/// Positions are millimetres, velocities are millimetres per simulation tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Body {
    position: [i32; 3],
    velocity: [i16; 3],
}

impl Body {
    pub const LIMIT: i32 = 8_000_000;
    pub const SPEED_LIMIT: i16 = 2_000;

    pub fn new(position: [i32; 3], velocity: [i16; 3]) -> Result<Self> {
        if position
            .iter()
            .any(|&p| !(-Self::LIMIT..=Self::LIMIT).contains(&p))
            || velocity
                .iter()
                .any(|&s| !(-Self::SPEED_LIMIT..=Self::SPEED_LIMIT).contains(&s))
        {
            return Err(Error::InvalidBody);
        }
        Ok(Self { position, velocity })
    }

    /// Convert a spawn point in metres to a stationary body.
    pub fn at(position: V3) -> Result<Self> {
        if !position.finite() {
            return Err(Error::InvalidBody);
        }
        Self::new(position.array().map(|m| (m * 1000.).round() as i32), [0; 3])
    }

    pub fn position_mm(self) -> [i32; 3] {
        self.position
    }
    pub fn velocity_per_tick(self) -> [i16; 3] {
        self.velocity
    }
    /// Render-space position in metres.
    pub fn position(self) -> V3 {
        let [x, y, z] = self.position;
        v(x as f32 / 1000., y as f32 / 1000., z as f32 / 1000.)
    }
    /// Render-space velocity in metres per second.
    pub fn velocity(self) -> V3 {
        let [x, y, z] = self.velocity;
        v(x as f32, y as f32, z as f32) * (HZ as f32 / 1000.)
    }
}

/// Movement request for one tick. `jump` is a request for this tick only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Input {
    x: i8,
    z: i8,
    jump: bool,
}

impl Input {
    pub fn new(x: i8, z: i8, jump: bool) -> Result<Self> {
        if x == i8::MIN || z == i8::MIN {
            return Err(Error::InvalidInput);
        }
        Ok(Self { x, z, jump })
    }
    /// Quantize normalized controls. Finite values outside [-1, 1] saturate.
    pub fn axes(x: f32, z: f32, jump: bool) -> Result<Self> {
        if !x.is_finite() || !z.is_finite() {
            return Err(Error::InvalidInput);
        }
        let axis = |value: f32| (value.clamp(-1., 1.) * 127.).round() as i8;
        Self::new(axis(x), axis(z), jump)
    }
    pub fn x(self) -> i8 {
        self.x
    }
    pub fn z(self) -> i8 {
        self.z
    }
    pub fn jump(self) -> bool {
        self.jump
    }
    pub(super) fn held(self) -> Self {
        Self {
            jump: false,
            ..self
        }
    }
}

/// A deterministic single-body integrator. Replay can invoke the same tick
/// multiple times. Avoid side effects and reads of clocks or mutable world state.
pub trait Movement {
    fn step(&self, id: u32, tick: u64, body: Body, input: Input) -> Body;
}

/// A flat-ground, 6 m/s controller with acceleration, braking and jumping.
/// All simulation operations use integer arithmetic on native and Wasm targets.
#[derive(Debug, Default, Clone, Copy)]
pub struct Ground;

impl Movement for Ground {
    fn step(&self, _id: u32, _tick: u64, mut body: Body, input: Input) -> Body {
        let x = i32::from(input.x);
        let z = i32::from(input.z);
        // Round the denominator upward so diagonal inputs never exceed full speed.
        let magnitude = (x * x + z * z).max(127 * 127);
        let scale = (magnitude - 1).isqrt() + 1;
        for (i, axis) in [(0, x), (2, z)] {
            let target = (axis * 100 / scale) as i16;
            let current = &mut body.velocity[i];
            *current += (target - *current).clamp(-12, 12);
        }
        let grounded = body.position[1] <= 0 && body.velocity[1] <= 0;
        body.velocity[1] = if grounded && input.jump {
            115
        } else {
            (body.velocity[1] - 4).max(-Body::SPEED_LIMIT)
        };
        for i in 0..3 {
            let lo = if i == 1 { 0 } else { -Body::LIMIT };
            let next = body.position[i] + i32::from(body.velocity[i]);
            body.position[i] = next.clamp(lo, Body::LIMIT);
            if next != body.position[i] || (i == 1 && next == 0) {
                body.velocity[i] = 0;
            }
        }
        body
    }
}
