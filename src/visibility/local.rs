//! Small, optional per-view lighting inputs. Read submitted transforms so
//! physics, animation and paused-camera frames all use the same poses.
use super::*;

impl Visibility {
    #[cfg(feature = "probes")]
    pub(crate) fn anchor(&self, eye: V3) -> Option<V3> {
        self.dynamic_items
            .iter()
            .filter(|item| item.flags & crate::scene::PROBE_ANCHOR != 0)
            .min_by(|a, b| (a.center - eye).len2().total_cmp(&(b.center - eye).len2()))
            .map(|item| item.center)
    }

    #[cfg(feature = "contact_shadows")]
    pub(crate) fn contacts(
        &self,
        frame: &mut gpu::Frame,
        eye: V3,
        state: &mut crate::render::contact::State,
    ) {
        use crate::render::contact::{ContactPatch, Selection};
        use crate::scene::{CONTACT_SHADOW, ROLLER};
        let mut selection = Selection::new(eye, frame);
        for item in &self.dynamic_items {
            if item.flags & CONTACT_SHADOW == 0 || item.no_shadow {
                continue;
            }
            selection.stats.marked += 1;
            let g = self.geometry[slot(item.kind, 0)];
            let [x, y, z] = item.data.rows;
            let col = |i: usize| v(x[i], y[i], z[i]);
            let (a, b, c) = (col(0), col(1), col(2));
            let (ex, ey, ez) = (a * g.extent.x, b * g.extent.y, c * g.extent.z);
            let dir = v(a.x, 0., a.z).norm();
            if dir.len2() < 0.99 {
                selection.stats.rejected += 1;
                continue;
            }
            let rolling = item.flags & ROLLER != 0;
            let (h, rx, rz, edge) = if rolling {
                // The wheel spins around local X. Its world AABB would
                // otherwise pump up to sqrt(2) times per quarter turn.
                let r = ey.len().max(ez.len());
                (r, ex.len() * 1.04, r * 0.52, r * 0.45)
            } else {
                let forward = dir.cross(Y);
                let support =
                    |axis: V3| ex.dot(axis).abs() + ey.dot(axis).abs() + ez.dot(axis).abs();
                let rx = support(dir);
                let rz = support(forward);
                let half = support(Y);
                (
                    half,
                    rx * 0.92,
                    rz * 0.89,
                    (rx.min(rz) * 0.32 + half * 0.14).clamp(0.06, 1.7),
                )
            };
            selection.add(
                ContactPatch {
                    point: item.center - Y * h,
                    half_size: [rx, rz],
                    yaw: 0.,
                    feather: edge.max(0.025),
                    strength: if rolling { 0.95 } else { 0.86 },
                    roundness: rolling as u32 as f32,
                },
                [dir.x, dir.z],
            );
        }
        selection.publish(frame, state);
    }
}

#[cfg(all(test, feature = "contact_shadows"))]
mod tests {
    use super::*;
    use crate::{
        render::contact::State,
        scene::{Camera, CONTACT_SHADOW, ROLLER},
    };

    #[test]
    fn roller_support_does_not_pump_with_spin_and_no_shadow_is_respected() {
        let mut visibility = Visibility::new();
        visibility.geometry[slot(BOX, 0)].extent = v(0.15, 0.37, 0.37);
        let eye = v(0., 1., 3.);
        let c = Camera::new(eye, ZERO, 50.);
        let mut state = State::default();
        for i in 0..=32 {
            let q = Quat::axis(Y, 0.45) * Quat::axis(X, i as f32 * TAU / 32.);
            let mut item = visibility.item(
                BOX,
                M4::trs(Y * 0.37, q, ONE),
                ONE,
                Surface::default(),
                1,
                false,
            );
            item.flags = CONTACT_SHADOW | ROLLER;
            visibility.dynamic_items = vec![
                item,
                Item {
                    no_shadow: true,
                    ..item
                },
            ];
            let mut frame = gpu::Frame {
                clip: c.matrices(1., [0.; 2]).0,
                ..Default::default()
            };
            visibility.contacts(&mut frame, eye, &mut state);
            assert_eq!((state.stats.active, state.stats.marked), (1, 1));
            assert!(frame.contacts[1][1].abs() < 1e-6);
            assert!((frame.contacts[2][2] - 0.15 * 1.04).abs() < 1e-6);
            assert!((frame.contacts[2][3] - 0.37 * 0.52).abs() < 1e-6);
            assert_eq!(frame.contacts[3][3], 1.);
        }
    }
}
