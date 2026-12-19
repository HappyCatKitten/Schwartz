//! Independent forward rasterizer for acceptance tests. It transforms all
//! twelve triangles in f32, snaps vertices to an eight-bit subpixel grid,
//! applies CCW backface culling, and interpolates a 24-bit depth buffer.
//! It does not call the pyramid's projection, hull or edge routines.
use super::{DepthPyramid, EMPTY};
use crate::{math::*, noise::Rng, scene::Camera};

const CLEAR: u32 = (1 << 24) - 1;
const FACES: [[usize; 4]; 6] = [
    [0, 2, 3, 1],
    [4, 5, 7, 6],
    [0, 1, 5, 4],
    [2, 6, 7, 3],
    [0, 4, 6, 2],
    [1, 3, 7, 5],
];

#[derive(Clone, Copy)]
struct Vertex {
    x: i64,
    y: i64,
    z: f64,
}
fn edge(a: Vertex, b: Vertex, x: i64, y: i64) -> i64 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}
fn draw(clip: M4, model: M4, w: usize, h: usize, mut hit: impl FnMut(usize, u32)) {
    let vtx: [Vertex; 8] = std::array::from_fn(|i| {
        let c = |mask: usize| if i & mask == 0 { -0.5 } else { 0.5 };
        let p = clip.project(model.transform(v(c(1), c(2), c(4))));
        assert!(p.finite() && (-1.0..=1.0).contains(&p.z));
        Vertex {
            x: ((p.x + 1.) * 128. * w as f32).round() as i64,
            y: ((p.y + 1.) * 128. * h as f32).round() as i64,
            z: (p.z as f64 + 1.) * 0.5,
        }
    });
    for face in FACES {
        for t in [[0, 1, 2], [0, 2, 3]] {
            let [a, b, c] = t.map(|i| vtx[face[i]]);
            let area = edge(a, b, c.x, c.y);
            if area <= 0 {
                continue;
            }
            let bounds = |u: i64, v: i64, w: i64, n: usize| {
                let lo = (u.min(v).min(w) >> 8).max(0) as usize;
                let hi = ((u.max(v).max(w) >> 8) + 1).clamp(0, n as i64) as usize;
                lo..hi
            };
            for iy in bounds(a.y, b.y, c.y, h) {
                for ix in bounds(a.x, b.x, c.x, w) {
                    let x = (ix * 256 + 128) as i64;
                    let y = (iy * 256 + 128) as i64;
                    let wa = edge(b, c, x, y);
                    let wb = edge(c, a, x, y);
                    let wc = area - wa - wb;
                    if wa < 0 || wb < 0 || wc < 0 {
                        continue;
                    }
                    let z = (a.z * wa as f64 + b.z * wb as f64 + c.z * wc as f64) / area as f64;
                    hit(ix + w * iy, (z * CLEAR as f64).round() as u32);
                }
            }
        }
    }
}

#[test]
fn no_visible_samples_lost_under_jitter_and_camera_motion() {
    let mut rng = Rng(0xaf6e_471d);
    let mut pyramid = DepthPyramid::default();
    let mut hidden = 0;
    let mut tested = 0;
    let mut covered = 0;
    let mut pixels = 0;
    for frame in 0..24 {
        let (w, h) = [(191, 133), (299, 171), (401, 227), (215, 259)][frame % 4];
        let eye = rng.disc([0., 40., 200., 2000., 4500.][frame % 5]) + Y * rng.range(-6., 15.);
        let camera = Camera {
            pos: eye,
            yaw: rng.range(-PI, PI),
            pitch: rng.range(-0.6, 0.6),
            fov: rng.range(54., 88.),
        };
        let [right, up, back] = camera.axes();
        let aspect = w as f32 / h as f32;
        let clip = |x: f32, y: f32| {
            camera
                .matrices(aspect, [x * 2. / w as f32, y * 2. / h as f32])
                .0
        };
        let at = |x: f32, y: f32, d: f32| eye + (right * x * aspect + up * y - back) * d;
        let mut blockers = Vec::new();
        pyramid.begin(clip(0., 0.), w, h);
        for _ in 0..14 {
            let center = at(
                rng.range(-0.61, 0.61),
                rng.range(-0.51, 0.51),
                rng.range(7., 18.),
            );
            let size = v(
                rng.range(1.3, 6.5),
                rng.range(1.2, 5.8),
                rng.range(0.06, 2.1),
            );
            let rot = Quat::euler(v(
                rng.range(-65., 65.),
                rng.range(-160., 160.),
                rng.range(-60., 60.),
            ));
            let model = M4::trs(center, rot, size);
            if pyramid.add_box(model) {
                blockers.push(model);
            }
        }
        pyramid.finish();
        let mut rejected = Vec::new();
        for index in 0..320 {
            let pos = if index % 5 == 0 && !blockers.is_empty() {
                let c = blockers[index % blockers.len()].column(3);
                eye + (c - eye) * rng.range(1.5, 3.8)
            } else {
                at(
                    rng.range(-0.60, 0.60),
                    rng.range(-0.6, 0.6),
                    rng.range(5., 65.),
                )
            };
            let half = v(
                rng.range(0.04, 1.1),
                rng.range(0.04, 0.85),
                rng.range(0.03, 0.58),
            );
            tested += 1;
            if pyramid.hidden(pos, half) {
                rejected.push(M4::trs(pos, Quat::IDENTITY, half * 2.));
                hidden += 1;
            }
        }
        for (jx, jy) in [
            (0., 0.),
            (-0.49, -0.49),
            (0.49, -0.49),
            (-0.49, 0.49),
            (0.49, 0.49),
        ] {
            let matrix = clip(jx, jy);
            let mut reference = vec![CLEAR; (w * h) as usize];
            for &blocker in &blockers {
                draw(matrix, blocker, w as usize, h as usize, |i, z| {
                    reference[i] = reference[i].min(z)
                });
            }
            // Every raster sample whose centre lands in a certified cell
            // must have a real opaque depth at least as close as promised.
            let stats = pyramid.stats();
            for y in 0..h {
                let cy = (2 * y + 1) * stats.height / (2 * h);
                for x in 0..w {
                    let cx = (2 * x + 1) * stats.width / (2 * w);
                    let d = pyramid.depths[(cx + stats.width * cy) as usize];
                    if d == EMPTY {
                        continue;
                    }
                    let actual = reference[(x + y * w) as usize];
                    let bound = ((1. + 0.5 * d as f64) * CLEAR as f64).ceil() as u32;
                    assert!(
                        actual != CLEAR && actual <= bound,
                        "uncovered cell at frame {frame}, ({x},{y}) jitter ({jx},{jy})"
                    );
                    covered += 1;
                }
            }
            for &target in &rejected {
                draw(matrix, target, w as usize, h as usize, |i, z| {
                    assert!(
                        reference[i] < z,
                        "visible sample at frame {frame}, pixel {i}, jitter ({jx},{jy})"
                    );
                    pixels += 1;
                });
            }
        }
    }
    assert!(
        hidden > 500 && pixels > 30_000 && covered > 100_000,
        "insufficient test coverage ({hidden} boxes, {pixels} samples, {covered} covered)"
    );
    println!("Oracle accepted {hidden}/{tested} rejections. Verified {pixels} rejected fragments and {covered} covered samples.");
}
