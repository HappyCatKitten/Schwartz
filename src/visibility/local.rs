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
    pub(crate) fn contacts(&self, frame: &mut gpu::Frame, eye: V3) {
        use crate::scene::{CONTACT_SHADOW, ROLLER};
        let mut nearest = [(f32::INFINITY, 0usize); 8];
        for (i, item) in self.dynamic_items.iter().enumerate() {
            if item.flags & CONTACT_SHADOW == 0 || item.no_shadow {
                continue;
            }
            let d2 = (item.center - eye).len2();
            if d2 >= nearest[7].0 || d2 > (item.radius + 45.).powi(2) {
                continue;
            }
            let pos = nearest.partition_point(|(d, _)| *d <= d2);
            nearest.copy_within(pos..7, pos + 1);
            nearest[pos] = (d2, i);
        }
        let mut count = 0;
        for (d, i) in nearest {
            if !d.is_finite() {
                break;
            }
            let item = &self.dynamic_items[i];
            let g = self.geometry[slot(item.kind, 0)];
            let [x, y, z] = item.data.rows;
            let col = |i: usize| v(x[i], y[i], z[i]);
            let (a, b, c) = (col(0), col(1), col(2));
            let (ex, ey, ez) = (a * g.extent.x, b * g.extent.y, c * g.extent.z);
            let dir = v(a.x, 0., a.z).norm();
            if dir.len2() < 0.99 {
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
            let k = 1 + 3 * count;
            frame.contacts[k] = item.center.with(h);
            frame.contacts[k + 1] = [dir.x, dir.z, rx, rz];
            frame.contacts[k + 2] = [
                edge.max(0.025),
                if rolling { 0.95 } else { 0.86 },
                (1. - smooth(24., 45., d.sqrt() - item.radius)).clamp(0., 1.),
                rolling as u32 as f32,
            ];
            count += 1;
        }
        frame.contacts[0][0] = count as f32;
    }
}
