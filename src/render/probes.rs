//! A small, local, six-direction scene capture. Keep each face's eye for
//! distance-based parallax correction when updates span multiple frames.
use crate::{
    gpu::{self, Frame},
    math::{M4, V3, X, Y, Z, ZERO},
    visibility::{List, View, Visibility},
};
pub(super) const PROGRAM: u32 = 14;
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Uniforms {
    pub center: [f32; 4],
    pub eyes: [[f32; 4]; 6],
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub side: u32,
    pub faces: u32,
    pub triangles: u32,
    pub active: bool,
    pub origin: V3,
}
pub struct Capture {
    pub enabled: bool,
    stats: Stats,
    eyes: [V3; 6],
    next: usize,
    valid: bool,
    light: [f32; 4],
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            enabled: true,
            stats: Stats::default(),
            eyes: [ZERO; 6],
            next: 0,
            valid: false,
            light: [0.; 4],
        }
    }
}

fn face_matrix(origin: V3, face: usize, side: u32) -> M4 {
    let (right, up, forward) = [
        (Z, Y, X),
        (-Z, Y, -X),
        (X, Z, Y),
        (X, -Z, -Y),
        (-X, Y, Z),
        (X, Y, -Z),
    ][face];
    let slope = side as f32 / (side - 4) as f32;
    M4::perspective(2. * slope.atan(), 1., 0.05, 64., [0.; 2]).0
        * M4::view(origin, right, up, -forward)
}

impl Capture {
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn invalidate(&mut self) {
        self.valid = false;
    }
    pub(super) fn prepare(
        &mut self,
        visibility: &mut Visibility,
        frame: &mut Frame,
        eye: V3,
        q: u32,
    ) -> Vec<(u32, List)> {
        let anchor = visibility
            .anchor(eye)
            .filter(|p| self.enabled && (*p - eye).len2() < 52. * 52.);
        let side = if anchor.is_some() {
            [96, 144, 224, 320][q as usize]
        } else {
            1
        };
        if side != self.stats.side {
            gpu::target(31, side * 3, side * 2, gpu::CAPTURE);
            self.invalidate();
        }
        self.stats = Stats {
            side,
            ..Stats::default()
        };
        let Some(origin) = anchor else {
            self.invalidate();
            return Vec::new();
        };
        let moved = self.eyes.iter().any(|c| (*c - origin).len2() > 5. * 5.);
        let full = !self.valid || moved || self.light != frame.sun;
        self.light = frame.sun;
        let mut jobs = Vec::new();
        let limit = if full {
            6
        } else if q >= 2 {
            2
        } else {
            1
        };
        for _ in 0..6 {
            let face = self.next;
            self.next = (face + 1) % 6;
            if !full && (origin - self.eyes[face]).len2() < 0.11 * 0.11 {
                continue;
            }
            let m = face_matrix(origin, face, side);
            #[cfg(feature = "geometry_views")]
            visibility.virtual_geometry.view_face(face);
            let list = visibility.collect(m, View::Probe, origin, q);
            self.eyes[face] = origin;
            self.stats.triangles += list.triangles;
            jobs.push((face as u32, list));
            if jobs.len() == limit {
                break;
            }
        }
        self.valid = true;
        self.stats.active = true;
        self.stats.faces = jobs.len() as u32;
        self.stats.origin = origin;
        frame.probe.center = origin.with(side as f32);
        frame.probe.eyes = self.eyes.map(|e| e.with(1. - 4. / side as f32));
        jobs
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn face_orientation_matches_lookup() {
        let origin = V3 {
            x: 2.,
            y: 0.72,
            z: -13.,
        };
        let side = 224;
        let k = 1. - 4. / side as f32;
        for (face, r) in [X, Y, Z].into_iter().enumerate() {
            for (s, sign) in [1., -1.].into_iter().enumerate() {
                let idx = 2 * face + s;
                let clip = face_matrix(origin, idx, side);
                let center = clip.project(origin + r * sign * 8.);
                assert!(center.x.abs() < 1e-5 && center.y.abs() < 1e-5);
                let edge = clip.project(origin + r * sign + X + Y + Z - r);
                assert!((edge.x.abs() - k).abs() < 2e-5 && (edge.y.abs() - k).abs() < 2e-5);
            }
        }
    }
}
