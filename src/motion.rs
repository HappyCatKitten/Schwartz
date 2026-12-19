//! Display-history reprojection for rigid and scaled actors.
//!
//! The fourth byte in the existing identity attachment carries a motion
//! record (3 through 194) or a disocclusion flag (255). The lower codes
//! remain material classes. No velocity attachment or float texture needed.
use crate::{
    gpu::{Frame, Instance},
    math::{v, M4, ZERO},
    scene::Camera,
};
use std::collections::BTreeMap;

pub const MAX_MOTIONS: usize = 192;
const SKIP: u8 = 255;
type Rows = [[f32; 4]; 3];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Matrices(pub [Rows; MAX_MOTIONS]);
impl Default for Matrices {
    fn default() -> Self {
        Self([[[0.; 4]; 3]; MAX_MOTIONS])
    }
}
const _: () = assert!(std::mem::size_of::<Frame>() <= 16384);
const _: () = assert!(MAX_MOTIONS + 2 < SKIP as usize);

fn matrix([x, y, z]: Rows) -> M4 {
    let col = |i| v(x[i], y[i], z[i]);
    M4::basis(col(0), col(1), col(2), col(3))
}
/// Return previous * inverse(current). Cross products also cover shear.
fn backward(from: Rows, to: Rows) -> Option<Rows> {
    let current = matrix(from);
    let [x, y, z, t] = [0, 1, 2, 3].map(|i| current.column(i));
    let det = x.dot(y.cross(z));
    if det.abs() < 1e-10 || !det.is_finite() {
        return None;
    }
    let mut inv = M4::basis(y.cross(z) / det, z.cross(x) / det, x.cross(y) / det, ZERO).transpose();
    let p = inv.vector(-t);
    inv.0[12..15].copy_from_slice(&p.array());
    let m = matrix(to) * inv;
    m.0.iter()
        .all(|n| n.is_finite())
        .then(|| [m.row(0), m.row(1), m.row(2)])
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub tracked: u32,
    pub moving: u32,
    pub rejected: u32,
    pub history: bool,
    pub cut: bool,
}
struct Pose {
    epoch: u64,
    rows: Rows,
    code: u8,
}
#[derive(Default)]
pub struct History {
    last: Option<Camera>,
    temporal: bool,
    epoch: u64,
    poses: BTreeMap<u32, Pose>,
    pub stats: Stats,
}
impl History {
    /// Detect large discontinuities, including a change from spatial-only
    /// output. Smaller camera moves are compensated by the projection.
    pub fn camera(&mut self, camera: Camera, taa: bool) -> bool {
        let cut = self.temporal != taa
            || self.last.is_none_or(|last| {
                (camera.pos - last.pos).len2() > 36.
                    || camera.axes()[2].dot(last.axes()[2]) < 0.92
                    || (camera.fov - last.fov).abs() > 10.
            });
        self.temporal = taa;
        self.last = Some(camera);
        self.stats = Stats {
            cut: taa && cut,
            ..Default::default()
        };
        cut
    }
    pub fn prepare(&mut self, instances: &mut [Instance], frame: &mut Frame) {
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        let allow = frame.lens[2] > 0.;
        self.stats.history = allow;
        for data in instances {
            let id = data.color_id[3] as u32;
            // Terrain, procedural scenery and flocks use shared IDs. Their
            // pixels use camera motion, variance clipping and depth checks.
            if !(1..=60000).contains(&id) {
                continue;
            }
            let last = self.poses.get(&id);
            let code = match last {
                Some(p) if p.epoch == epoch && p.rows == data.rows => p.code,
                Some(p) if p.epoch == epoch => SKIP,
                _ => {
                    let code = match last {
                        _ if !allow => 0,
                        Some(p) if data.rows == p.rows => 0,
                        Some(p) if (self.stats.moving as usize) < MAX_MOTIONS => {
                            if let Some(record) = backward(data.rows, p.rows) {
                                let i = self.stats.moving;
                                frame.motion.0[i as usize] = record;
                                self.stats.moving += 1;
                                3 + i as u8
                            } else {
                                SKIP
                            }
                        }
                        _ => SKIP,
                    };
                    if code == SKIP {
                        self.stats.rejected += 1;
                    }
                    self.poses.insert(
                        id,
                        Pose {
                            epoch,
                            rows: data.rows,
                            code,
                        },
                    );
                    code
                }
            };
            // 60000 + (255 << 16) fits exactly in the f32 significand.
            data.color_id[3] = (id | (u32::from(code) << 16)) as f32;
        }
        self.poses.retain(|_, p| p.epoch == epoch);
        self.stats.tracked = self.poses.len() as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{math::*, scene::Surface};
    fn instance(pos: V3, id: u32) -> Instance {
        Instance::new(M4::basis(X, Y, Z, pos), Surface::default(), id)
    }
    fn code(x: &Instance) -> u32 {
        (x.color_id[3] as u32) >> 16
    }
    #[test]
    fn affine_previous_position_matches() {
        let a = M4::trs(
            v(0.9, 1.1, -13.),
            Quat::euler(v(-41., 88., 11.)),
            v(0.33, 1.6, 2.1),
        );
        let b = M4::trs(
            v(2.4, -3.15, -7.),
            Quat::euler(v(11., -76., 14.)),
            v(3.1, 0.69, 1.1),
        );
        let rows = |m: M4| [m.row(0), m.row(1), m.row(2)];
        let previous = matrix(backward(rows(b), rows(a)).unwrap());
        for v in [X, Y, Z, ZERO, -ONE] {
            assert!((previous.transform(b.transform(v)) - a.transform(v)).len() < 0.00001);
        }
        assert!(backward([[0.; 4]; 3], rows(a)).is_none());
    }
    #[test]
    fn shared_pages_dont_duplicate_matrices_and_old_ids_expire() {
        let mut h = History::default();
        let mut frame = Frame::default();
        let cam = Camera::new(Z * 3., ZERO, 45.);
        assert!(h.camera(cam, true));
        h.prepare(&mut [instance(ZERO, 123)], &mut frame);
        assert!(!h.camera(cam, true));
        frame.lens[2] = 0.875;
        let mut items = [
            instance(X, 123),
            instance(X, 123),
            instance(ZERO, 60000),
            instance(Y, 60001),
        ];
        h.prepare(&mut items, &mut frame);
        assert_eq!(items.map(|x| code(&x)), [3, 3, 255, 0]);
        assert_eq!(items[2].color_id[3] as u32 & 65535, 60000);
        assert_eq!(h.stats.moving, 1);
        assert_eq!(h.stats.rejected, 1);
        h.camera(cam, true);
        h.prepare(&mut [], &mut frame);
        h.camera(cam, true);
        let mut again = [instance(X, 123)];
        h.prepare(&mut again, &mut frame);
        assert_eq!(code(&again[0]), 255);
        assert!(h.camera(Camera::new(Z * 13., ZERO, 45.), true));
        assert!(h.camera(Camera::new(X * 13., ZERO, 45.), true));
        h.camera(cam, false);
        assert!(h.camera(cam, true));
    }
    #[test]
    fn overflow_and_singular_objects_reject_history() {
        let mut h = History::default();
        let mut frame = Frame::default();
        let cam = Camera::new(Z * 3., ZERO, 45.);
        h.camera(cam, true);
        let mut items: Vec<_> = (1..=400).map(|i| instance(Y, i)).collect();
        h.prepare(&mut items, &mut frame);
        h.camera(cam, true);
        frame.lens[2] = 0.875;
        items.iter_mut().for_each(|i| i.rows[0][3] = 0.02);
        items[0].rows = [[0.; 4]; 3];
        h.prepare(&mut items, &mut frame);
        assert_eq!(code(&items[0]), 255);
        assert_eq!(code(&items[192]), 194);
        assert_eq!(code(&items[193]), 255);
        assert_eq!(h.stats.moving, 192);
        assert_eq!(h.stats.rejected, 208);
    }
}
