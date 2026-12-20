//! Optional, static-pattern near-field visibility. All lengths are metres.
use crate::{engine::Engine, gpu};

pub(super) const PASS: u32 = 24;
pub(super) const IMAGE: u32 = 62;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HorizonAO {
    /// World-space support of a local occluder.
    pub radius: f32,
    /// Multiplier on the scene's AO control.
    pub strength: f32,
    /// Depth support expected from an isolated silhouette.
    pub thickness: f32,
    /// Trace every internal pixel rather than a 2 by 2 grid.
    pub full: bool,
}
impl Default for HorizonAO {
    fn default() -> Self {
        Self {
            radius: 1.6,
            strength: 1.,
            thickness: 0.15,
            full: false,
        }
    }
}

impl HorizonAO {
    fn valid(self) -> bool {
        (0.05..=8.).contains(&self.radius)
            && (0.0..=2.).contains(&self.strength)
            && (0.005..=2.).contains(&self.thickness)
    }
}

impl Engine {
    /// Select horizon occlusion for ambient light. None restores the
    /// standard screen-space AO. The next frame releases unused storage.
    pub fn set_horizon_ao(&mut self, value: Option<HorizonAO>) -> Result<(), &'static str> {
        if value.is_some_and(|v| !v.valid()) {
            return Err("Invalid horizon AO settings");
        }
        if self.renderer.horizon != value {
            self.renderer.horizon = value;
            self.renderer.reset = true;
        }
        Ok(())
    }
}

pub(super) fn prepare(config: Option<HorizonAO>, frame: &mut gpu::Frame) {
    if config.is_some_and(|c| c.strength == 0.) {
        frame.effects[0] = 0.;
    }
    if let Some(c) =
        config.filter(|c| frame.options[0] > 0. && frame.effects[0] > 0. && c.strength > 0.)
    {
        let scale = if c.full { 1 } else { 2 };
        frame.horizon = [
            c.radius,
            c.strength * frame.effects[0],
            c.thickness,
            scale as f32,
        ];
        // The indirect shader still gathers returned light. Disable only
        // the older AO multiplier so it cannot dim lamps and direct light.
        frame.effects[0] = 0.;
        gpu::target(
            IMAGE,
            frame.size[0] as u32 / scale,
            frame.size[1] as u32 / scale,
            gpu::COLOR8,
        );
    } else {
        // Both WebGPU and WebGL validate the inactive sampler.
        gpu::target(IMAGE, 1, 1, gpu::COLOR8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finite_settings() {
        let mut c = HorizonAO::default();
        assert!(c.valid());
        c.radius = f32::NAN;
        assert!(!c.valid());
        c.radius = 8.;
        c.strength = 2.;
        c.thickness = 0.005;
        assert!(c.valid());
        c.thickness = f32::INFINITY;
        assert!(!c.valid());
    }
}
