//! Fixed paths for comparing resident cuts across camera angles. Each
//! replay uses the same camera transforms, including the no-history run.
use super::{Catalog, Cut, Frustum, View, M4, X, Y, Z};
use schwartz::math::V3;
use std::f32::consts::TAU;

const STEPS: usize = 240;
const TARGET: f32 = 1.;

fn view(catalog: &Catalog, cut: &mut Cut, history: bool, offset: V3) {
    if !history {
        *cut = Cut::default();
    }
    let root = &catalog.nodes[0];
    let eye = root.center + offset;
    let z = offset.norm();
    let x = Y.cross(z).norm();
    let v = M4::view(eye, x, z.cross(x), z);
    let r = root.radius;
    let (p, _) = M4::perspective(0.9272952, 16. / 9., 0.001 * r, 100. * r, [0.; 2]);
    let frustum = Frustum::new(p * v);
    let state = View {
        eye,
        frustum: Some(&frustum),
        focal_px: 720.,
        threshold: TARGET,
        triangles: 120_000,
        pages: 512,
    };
    cut.update(catalog, state, |_| true);
}

// Shake the camera through the first split, with the projected estimate
// alternating just above and below threshold. Count only root transitions.
fn oscillation(catalog: &Catalog, direction: V3, history: bool) -> usize {
    let root = &catalog.nodes[0];
    let range = |px| {
        let (mut lo, mut hi) = (0., root.radius * 64.);
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            if root.projected_error(root.center + direction * mid, 720.) > px {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        direction * hi
    };
    let poses = [range(TARGET * 1.04), range(TARGET * 0.96)];
    let mut cut = Cut::default();
    let mut flips = 0;
    let mut last = false;
    for i in 0..=40 {
        view(catalog, &mut cut, history, poses[i % 2]);
        let coarse = cut.draw == [0];
        flips += usize::from(i != 0 && last != coarse);
        last = coarse;
    }
    flips
}

pub(super) fn check(catalog: &Catalog) {
    for elevation in [5, 75] {
        let angle = (elevation as f32).to_radians();
        let direction = |a: f32| (Z * a.cos() + X * a.sin()) * angle.cos() + Y * angle.sin();
        for history in [false, true] {
            let mut cut = Cut::default();
            let mut last = Vec::new();
            let mut far = 0;
            let mut peak = 0;
            let mut sum = 0u64;
            let mut changes = 0;
            let mut entered = 0;
            for step in 0..=STEPS {
                let t = step as f32 / STEPS as f32 * TAU;
                let radius = catalog.nodes[0].radius * 4f32.powf(1. + t.cos());
                view(
                    catalog,
                    &mut cut,
                    history,
                    direction(0.24 * t.sin()) * radius,
                );
                if step == 0 {
                    far = cut.triangles;
                }
                cut.draw.sort_unstable();
                if step > 0 && last != cut.draw {
                    changes += 1;
                    entered += cut
                        .draw
                        .iter()
                        .filter(|&id| last.binary_search(id).is_err())
                        .count();
                }
                std::mem::swap(&mut cut.draw, &mut last);
                sum += u64::from(cut.triangles);
                peak = peak.max(cut.triangles);
            }
            let mean = sum / (STEPS + 1) as u64;
            let flips = oscillation(catalog, direction(0.), history);
            let mode = if history { "retained" } else { "fresh" };
            println!("Motion {elevation} deg {mode}, far {far}, mean {mean}, peak {peak}, changes {changes}, entered {entered}, root flips {flips}");
        }
    }
}
