//! Stable world identifiers and terrain stroke records.
#[cfg(feature = "chaos_heightfield")]
#[path = "chaos_heightfield.rs"]
mod chaos_heightfield;
#[cfg(feature = "chaos_heightfield")]
pub(crate) use chaos_heightfield::Heightfield;

impl super::Ground {
    pub(crate) fn has_heightfield(&self) -> bool {
        #[cfg(feature = "chaos_heightfield")]
        {
            self.heightfield.is_some()
        }
        #[cfg(not(feature = "chaos_heightfield"))]
        {
            false
        }
    }

    /// The public height() sentinel for void is never a contact surface.
    #[cfg(feature = "physics")]
    pub(crate) fn collision_height(&self, x: f32, z: f32) -> Option<f32> {
        #[cfg(feature = "chaos_heightfield")]
        if let Some(field) = &self.heightfield {
            return field.sample(x, z).map(|s| s.0);
        }
        (self.kind != VOID).then(|| self.height(x, z))
    }
}

pub const ALPINE: u32 = 0;
pub const BADLANDS: u32 = 1;
pub const STAGE: u32 = 2;
pub const VOID: u32 = 3;
/// The "RG" seed selects the mountain range around a level stage. Keeping
/// this in the terrain recipe lets saved courses rebuild it before edits.
pub const RANGE_SEED: u32 = 0x5247;

#[derive(Clone, Copy, Debug, Default)]
pub struct Stroke {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub amount: f32,
    pub operation: u32,
    pub target: f32,
}
impl Stroke {
    pub fn from(s: &[f32]) -> Self {
        Self {
            x: s[0],
            z: s[1],
            radius: s[2].clamp(0.1, 100.),
            amount: s[3].clamp(-8., 8.),
            operation: s[4] as u32,
            target: s[5].clamp(-200., 200.),
        }
    }
}
