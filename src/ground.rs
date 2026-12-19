//! Stable world identifiers and terrain stroke records.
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
