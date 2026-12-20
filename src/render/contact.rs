//! Analytic contact patches share the same small per-view list as marked
//! actors. Animation systems can replace the patch poses before every draw.
use crate::{
    engine::Engine,
    gpu::Frame,
    math::{smooth, Frustum, V3},
};

pub const SLOTS: usize = 8;
pub const MAX_PATCHES: usize = 64;

/// Integrated shading combines estimates of missing environment light.
/// Legacy is provided to reproduce the older final-colour multiply.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ContactMode {
    #[default]
    Integrated,
    Legacy,
}

/// A patch at the bottom of a foot, tyre or other small support. All
/// lengths are metres. Positive yaw rotates local X towards world +Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPatch {
    pub point: V3,
    pub half_size: [f32; 2],
    pub yaw: f32,
    pub feather: f32,
    pub strength: f32,
    /// Interpolates between a rounded box (0) and a tyre-like patch (1).
    pub roundness: f32,
}

impl ContactPatch {
    fn valid(&self) -> bool {
        self.point.finite()
            && self.point.abs().max_component() <= 1_000_000.
            && self.yaw.is_finite()
            && self.half_size.iter().all(|v| (0.005..=12.).contains(v))
            && (0.005..=2.).contains(&self.feather)
            && (0.0..=1.).contains(&self.strength)
            && (0.0..=1.).contains(&self.roundness)
    }
}

/// CPU selection counts for the last submitted view. These are counts of
/// inputs and uploaded records, not estimates of affected screen pixels.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactStats {
    pub marked: u32,
    pub submitted: u32,
    pub rejected: u32,
    pub distant: u32,
    pub offscreen: u32,
    pub overflow: u32,
    pub active: u32,
}

#[derive(Default)]
pub(crate) struct State {
    pub mode: ContactMode,
    pub stats: ContactStats,
    pub patches: Vec<ContactPatch>,
}
impl State {
    fn replace(&mut self, patches: &[ContactPatch]) -> Result<(), &'static str> {
        if patches.len() > MAX_PATCHES || patches.iter().any(|p| !p.valid()) {
            return Err("Invalid contact patch set");
        }
        self.patches.clear();
        self.patches.extend_from_slice(patches);
        Ok(())
    }
}
impl Engine {
    pub fn set_contact_mode(&mut self, mode: ContactMode) {
        if self.renderer.contact.mode != mode {
            self.renderer.contact.mode = mode;
            self.renderer.reset = true;
        }
    }
    /// Replaces the complete application-supplied list. The marked actor
    /// path is independent. Invalid input leaves the previous poses intact.
    pub fn set_contact_patches(&mut self, values: &[ContactPatch]) -> Result<(), &'static str> {
        self.renderer.contact.replace(values)
    }
    pub fn contact_stats(&self) -> ContactStats {
        self.renderer.contact.stats
    }
}

#[derive(Clone, Copy, Default)]
struct Entry {
    distance: f32,
    rows: [[f32; 4]; 3],
}

pub(crate) struct Selection {
    eye: V3,
    frustum: Frustum,
    nearest: [Entry; SLOTS],
    pub stats: ContactStats,
}

impl Selection {
    pub fn new(eye: V3, frame: &Frame) -> Self {
        Self {
            eye,
            frustum: Frustum::new(frame.clip),
            nearest: [Entry::default(); SLOTS],
            stats: ContactStats::default(),
        }
    }
    pub fn add(&mut self, patch: ContactPatch, axis: [f32; 2]) {
        let [rx, rz] = patch.half_size;
        if !patch.point.finite()
            || !(rx > 0. && rz > 0. && patch.strength > 0.)
            || !rx.is_finite()
            || !rz.is_finite()
            || !patch.feather.is_finite()
            || !axis.iter().all(|v| v.is_finite())
        {
            self.stats.rejected += 1;
            return;
        }
        let d2 = (patch.point - self.eye).len2();
        let size = (rx * rx + rz * rz).sqrt();
        let range = d2.sqrt() - size;
        if range >= 45. {
            self.stats.distant += 1;
            return;
        }
        // Include the penumbra even when the centre has left the screen.
        let reach = 2.7 * patch.feather + 0.035;
        if !self.frustum.visible(patch.point, size + 2. * reach) {
            self.stats.offscreen += 1;
            return;
        }
        let used = self.stats.active as usize;
        let slot = self.nearest[..used].partition_point(|p| p.distance <= d2);
        if used == SLOTS {
            self.stats.overflow += 1;
        }
        if slot == SLOTS {
            return;
        }
        self.nearest
            .copy_within(slot..used.min(SLOTS - 1), slot + 1);
        self.nearest[slot] = Entry {
            distance: d2,
            rows: [
                patch.point.with(0.),
                [axis[0], axis[1], rx, rz],
                [
                    patch.feather,
                    patch.strength,
                    1. - smooth(24., 45., range),
                    patch.roundness,
                ],
            ],
        };
        self.stats.active = (used + 1).min(SLOTS) as u32;
    }
    pub fn publish(mut self, frame: &mut Frame, state: &mut State) {
        self.stats.submitted = state.patches.len() as u32;
        for &patch in &state.patches {
            let (s, c) = patch.yaw.sin_cos();
            self.add(patch, [c, s]);
        }
        let integrated = state.mode == ContactMode::Integrated;
        frame.contacts[0] = [self.stats.active as f32, integrated as u32 as f32, 0., 0.];
        for (i, p) in self.nearest[..self.stats.active as usize]
            .iter()
            .enumerate()
        {
            let start = 1 + 3 * i;
            frame.contacts[start..start + 3].copy_from_slice(&p.rows);
        }
        state.stats = self.stats;
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn decode(row: &[f32]) -> ContactPatch {
    ContactPatch {
        point: crate::math::v(row[0], row[1], row[2]),
        half_size: [row[3], row[4]],
        yaw: row[5],
        feather: row[6],
        strength: row[7],
        roundness: row[8],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::{v, X, Y, Z, ZERO},
        scene::Camera,
    };

    fn patch(point: V3) -> ContactPatch {
        ContactPatch {
            point,
            half_size: [0.1, 0.2],
            yaw: 0.,
            feather: 0.04,
            strength: 0.87,
            roundness: 0.4,
        }
    }
    fn view() -> Frame {
        let c = Camera::new(ZERO, -Z, 60.);
        Frame {
            clip: c.matrices(1., [0.; 2]).0,
            ..Default::default()
        }
    }

    #[test]
    fn invalid_inputs_never_partially_replace_application_poses() {
        let mut state = State::default();
        let base = patch(-Z);
        state.replace(&[base]).unwrap();
        let invalid = [
            ContactPatch {
                point: v(0., f32::NAN, -1.),
                ..base
            },
            ContactPatch {
                point: X * 1_000_001.,
                ..base
            },
            ContactPatch {
                yaw: f32::INFINITY,
                ..base
            },
            ContactPatch {
                feather: 0.,
                ..base
            },
            ContactPatch {
                half_size: [0., 0.17],
                ..base
            },
            ContactPatch {
                half_size: [1., 12.01],
                ..base
            },
            ContactPatch {
                strength: -0.01,
                ..base
            },
            ContactPatch {
                roundness: 1.01,
                ..base
            },
        ];
        for bad in invalid {
            assert!(state.replace(&[base, bad]).is_err());
        }
        assert!(state.replace(&[base; MAX_PATCHES + 1]).is_err());
        assert_eq!(state.patches, [base]);
        state.replace(&[]).unwrap();
        assert!(state.patches.is_empty());
    }

    #[test]
    fn closest_supports_share_the_capacity_in_spite_of_reverse_order() {
        let mut f = view();
        let mut state = State::default();
        state.replace(&[patch(-Z), patch(-Z * 2.)]).unwrap();
        let mut selection = Selection::new(ZERO, &f);
        for i in (3..=11).rev() {
            selection.stats.marked += 1;
            selection.add(patch(-Z * i as f32), [1., 0.]);
        }
        selection.publish(&mut f, &mut state);
        assert_eq!(
            state.stats,
            ContactStats {
                marked: 9,
                submitted: 2,
                active: 8,
                overflow: 3,
                ..Default::default()
            }
        );
        assert_eq!(f.contacts[0], [8., 1., 0., 0.]);
        for i in 0..SLOTS {
            assert_eq!(f.contacts[1 + i * 3][2], -(i as f32 + 1.));
        }
    }

    #[test]
    fn conservative_frustum_keeps_a_partial_patch_and_retires_offscreen_records() {
        let mut f = view();
        let at_edge = v(1.19, 0., -2.);
        assert!(!Frustum::new(f.clip).visible(at_edge, 0.));
        let mut state = State::default();
        state
            .replace(&[
                patch(at_edge),
                patch(X * 4. - Z),
                patch(Z * 2.),
                patch(-Z * 46.),
                patch(-Z * 35.),
                ContactPatch {
                    strength: 0.,
                    ..patch(-Z)
                },
            ])
            .unwrap();
        Selection::new(ZERO, &f).publish(&mut f, &mut state);
        assert_eq!(
            state.stats,
            ContactStats {
                submitted: 6,
                active: 2,
                offscreen: 2,
                rejected: 1,
                distant: 1,
                ..Default::default()
            }
        );
        assert_eq!(f.contacts[1], at_edge.with(0.));
        assert!(f.contacts[6][2] > 0. && f.contacts[6][2] < 1.);
        state.mode = ContactMode::Legacy;
        state.replace(&[]).unwrap();
        Selection::new(ZERO, &f).publish(&mut f, &mut state);
        assert_eq!(f.contacts[0], [0.; 4]);
        assert_eq!(state.stats, ContactStats::default());
    }

    #[test]
    fn moving_point_and_heading_replace_the_previous_frame() {
        let mut f = view();
        let mut state = State::default();
        for index in 0..18 {
            let p = patch(-2. * Z + Y * (index as f32 * 0.012));
            let yaw = index as f32 * 0.1;
            state.replace(&[ContactPatch { yaw, ..p }]).unwrap();
            Selection::new(ZERO, &f).publish(&mut f, &mut state);
            assert_eq!(f.contacts[1], p.point.with(0.));
            assert_eq!(f.contacts[2], [yaw.cos(), yaw.sin(), 0.1, 0.2]);
            assert_eq!(state.stats.active, 1);
        }
    }
}
