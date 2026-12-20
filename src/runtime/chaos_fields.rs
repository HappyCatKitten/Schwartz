//! Radial forces and explicit, single-tick pulses in world metres.
use super::{chaos::index, Game, Physics, STEP, V3};

pub(super) struct Radial {
    origin: V3,
    radius: f32,
    linear: bool,
    force: f32,
    impulse: f32,
    velocity_change: bool,
    masks: Vec<u8>,
}

impl Radial {
    fn apply(&self, physics: &mut Physics, pulse: bool) {
        let strength = if pulse {
            self.impulse
        } else {
            self.force * STEP
        };
        if strength == 0. {
            return;
        }
        let ignored = if pulse { 2 } else { 1 };
        for &id in &physics.moving {
            let b = &mut physics.bodies[id];
            if !b.enabled || !b.dynamic() || self.masks.get(id).copied().unwrap_or(0) & ignored != 0
            {
                continue;
            }
            let delta = b.p - self.origin;
            let r = delta.len();
            if r <= 1e-6 || r > self.radius {
                continue;
            }
            let falloff = if self.linear {
                1. - r / self.radius
            } else {
                1.
            };
            let inverse = if pulse && self.velocity_change {
                1.
            } else {
                b.inv_mass
            };
            let dv = strength * falloff * inverse;
            if dv != 0. {
                b.velocity += delta / r * dv.clamp(-1e5, 1e5);
                b.sleep = 0;
            }
        }
    }
}

impl Game {
    pub fn chaos_field(&mut self, data: &[f32]) -> Result<usize, String> {
        self.check_profile(data, data.len())?;
        if self.fields.len() >= 256
            || data.len() < 8
            || data.len() > 8200
            || !data.len().is_multiple_of(2)
            || data.iter().any(|v| v.abs() > 1e7)
            || !(0.0001..=1e6).contains(&data[3])
            || !matches!(data[4], 0. | 1.)
            || !matches!(data[7], 0. | 1.)
        {
            return Err("invalid radial field".into());
        }
        let mut masks = vec![0; self.physics.bodies.len()];
        for pair in data[8..].chunks_exact(2) {
            let (body, mask) = (index(pair[0])?, index(pair[1])?);
            if body == 0 || body >= masks.len() || mask > 3 {
                return Err("invalid radial exclusion".into());
            }
            masks[body] |= mask as u8;
        }
        self.fields.push(Radial {
            origin: V3 {
                x: data[0],
                y: data[1],
                z: data[2],
            },
            radius: data[3],
            linear: data[4] != 0.,
            force: data[5],
            impulse: data[6],
            velocity_change: data[7] != 0.,
            masks,
        });
        Ok(self.fields.len())
    }
    pub(super) fn apply_chaos_fields(&mut self) {
        for field in &self.fields {
            field.apply(&mut self.physics, false);
        }
    }
    pub fn fire_field(&mut self, id: usize) -> bool {
        let Some(field) = self.fields.get(id.wrapping_sub(1)) else {
            return false;
        };
        field.apply(&mut self.physics, true);
        true
    }
}
