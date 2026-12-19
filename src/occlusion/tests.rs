use super::*;
use crate::{math::*, scene::Camera};

fn camera() -> M4 {
    Camera::new(ZERO, -Z, 68.).matrices(16. / 9., [0., 0.]).0
}
fn wall() -> M4 {
    M4::trs(-Z * 5., Quat::IDENTITY, v(8., 4., 0.5))
}

#[test]
fn basic_coverage_and_no_self_occlusion() {
    let mut p = DepthPyramid::default();
    let behind = -Z * 10.;
    assert!(!p.hidden(behind, ONE));
    p.begin(camera(), 1280, 720);
    assert!(p.add_box(wall()));
    assert!(!p.hidden(behind, ONE));
    p.finish();
    assert!(p.hidden(behind, ONE));
    assert!(!p.hidden(-Z * 5., v(4., 2., 0.25)));
    assert!(!p.hidden(behind, ONE * 4.));
}

#[test]
fn reset_incomplete_and_invalid_views_always_fail_open() {
    let mut p = DepthPyramid::default();
    let behind = -Z * 12.;
    assert!(!p.add_box(wall()));
    p.finish();
    assert_eq!(p.stats(), Stats::default());
    let mut invalid = camera();
    invalid.0[3] = f32::NAN;
    for (clip, width, height) in [
        (camera(), 0, 17),
        (camera(), 17, 0),
        (M4::IDENTITY, 1280, 720),
        (invalid, 1280, 720),
    ] {
        p.begin(camera(), 1920, 1080);
        assert!(p.add_box(wall()));
        p.finish();
        assert!(p.hidden(behind, ONE));
        assert!(!p.add_box(wall()));
        p.begin(clip, width, height);
        p.finish();
        assert!(!p.hidden(behind, ONE));
        assert_eq!(p.stats(), Stats::default());
    }
    p.begin(camera(), 1280, 720);
    p.finish();
    assert_eq!(p.stats().covered, 0);
    assert!(!p.hidden(behind, ONE));
    let ptr = p.depths.as_ptr();
    for _ in 0..5 {
        p.begin(camera(), 1280, 720);
        p.add_box(wall());
        p.finish();
        assert!(p.hidden(behind, ONE));
        assert_eq!(ptr, p.depths.as_ptr());
        assert!(p.depths.iter().all(|d| d.is_finite() && *d <= EMPTY));
    }
}

#[test]
fn camera_crossing_far_plane_and_malformed_boxes_are_conservative() {
    let mut p = DepthPyramid::default();
    p.begin(camera(), 1280, 720);
    let mut projective = wall();
    projective.0[3] = 0.5;
    for model in [
        M4::IDENTITY, // straddles the camera
        M4::trs(Z * 8., Quat::IDENTITY, ONE),
        M4::trs(-Z * 0.6, Quat::IDENTITY, ONE), // front inside the near clip
        M4::trs(-Z * 4150., Quat::IDENTITY, ONE * 40.),
        M4::trs(-Z * 4., Quat::IDENTITY, v(1., 1., 0.)),
        M4::trs(-Z * 4., Quat::IDENTITY, v(1., 1., 1e-9)),
        M4::trs(-Z * 5., Quat::IDENTITY, v(1., 1., -1.)),
        M4::trs(-Z * 4., Quat::IDENTITY, ONE * f32::INFINITY),
        M4::trs(-Z * 5., Quat::IDENTITY, v(10., 0.001, 0.1)), // no fully covered cell
        M4([f32::NAN; 16]),
        projective,
    ] {
        assert!(!p.add_box(model), "{model:?}");
    }
    assert_eq!(p.stats().covered, 0);
    assert!(p.add_box(M4::trs(-Z * 2., Quat::IDENTITY, v(20., 20., 0.2))));
    p.finish();
    assert!(p.hidden(-Z * 3., ONE * 0.1));
    for (c, e) in [
        (ZERO, ONE),
        (Z * 9., ONE),
        (-Z * 0.6, ONE * 0.5),
        (-Z * 4150., ONE * 25.),
        (-Z * 3., ONE * -0.1),
        (X * f32::NAN, ONE),
        (-Z * 10., Y * f32::INFINITY),
        (v(4., 0., -3.), ONE),
        (X * f32::MAX, ONE),
    ] {
        assert!(!p.hidden(c, e), "center {c:?}, extent {e:?}");
    }
}

#[test]
fn projected_hull_rejects_empty_corners_and_subpixel_openings() {
    let mut p = DepthPyramid::default();
    p.begin(camera(), 1280, 720);
    let diamond = M4::trs(-Z * 6., Quat::axis(Z, PI * 0.25), v(4., 4., 0.25));
    assert!(p.add_box(diamond));
    let once = p.stats().covered;
    assert!(p.add_box(diamond));
    assert_eq!(p.stats().covered, once);
    p.finish();
    assert!(p.hidden(-Z * 12., ONE * 0.25));
    // Inside the projected rectangle but outside the rotated silhouette.
    assert!(!p.hidden(v(4., 4., -12.), ONE * 0.1));
    p.begin(camera(), 1280, 720);
    for x in [-2.001, 2.001] {
        assert!(p.add_box(M4::trs(v(x, 0., -5.), Quat::IDENTITY, v(4., 4., 0.25))));
    }
    p.finish();
    assert!(p.hidden(v(1., 0., -10.), ONE * 0.1));
    assert!(!p.hidden(-Z * 10., ONE * 0.01));
    assert!(!p.hidden(v(7.7, 0., -10.), ONE * 0.65));
}

#[test]
fn nearest_candidate_and_farthest_solid_depth_remain_separated() {
    let mut p = DepthPyramid::default();
    p.begin(camera(), 1280, 720);
    let thick = M4::trs(-Z * 5., Quat::IDENTITY, v(6., 6., 4.));
    assert!(p.add_box(thick));
    p.finish();
    assert!(!p.hidden(-Z * 6., ONE * 0.5));
    assert!(!p.hidden(-Z * 7.5, ONE * 0.5));
    assert!(p.hidden(-Z * 7.6, ONE * 0.5));
    p.begin(camera(), 1280, 720);
    p.add_box(wall());
    p.add_box(thick);
    p.finish();
    assert!(p.hidden(-Z * 6., ONE * 0.5));
}

#[test]
fn exact_hierarchical_queries_agree_with_linear_max_on_odd_sized_grids() {
    let mut rng = crate::noise::Rng(7341);
    let mut p = DepthPyramid::default();
    for (w, h) in [
        (1, 1),
        (3, 7),
        (9, 17),
        (159, 95),
        (160, 96),
        (160, 1),
        (1, 95),
    ] {
        p.begin(camera(), w * 8, h * 8);
        let b = p.levels[0];
        let count = b.width * b.height;
        for v in &mut p.depths[..count] {
            *v = if rng.unit() < 0.014 {
                EMPTY
            } else {
                -rng.unit()
            };
        }
        p.stats.covered = count as u32;
        p.finish();
        let top = p.levels[p.stats.levels as usize - 1];
        assert_eq!((top.width, top.height), (1, 1));
        assert_eq!(
            p.depths[top.start],
            p.depths[..count].iter().copied().fold(-2., f32::max)
        );
        for _ in 0..650 {
            let mut sample = |n: usize| (rng.unit() * n as f32) as usize;
            let x0 = sample(b.width);
            let y0 = sample(b.height);
            let x1 = x0 + sample(b.width - x0);
            let y1 = y0 + sample(b.height - y0);
            let q = Rect { x0, y0, x1, y1 };
            let near = -rng.unit().powi(5);
            let expected = (y0..=y1).all(|y| {
                p.depths[y * b.width + x0..=y * b.width + x1]
                    .iter()
                    .all(|&d| d < near)
            });
            // Exercise every start level, including above the normal choice.
            for k in 0..p.stats.levels as usize {
                assert_eq!(p.occluded(k, q, near), expected, "{w}x{h} level {k}");
            }
        }
    }
}

/// CPU-only workload. Run the exact command in docs/occlusion.md on a
/// quiet host. An ignored test keeps wall-clock time out of normal CI.
#[test]
#[ignore = "CPU timing depends on the host"]
fn benchmark_moving_view() {
    use crate::noise::Rng;
    use std::{hint::black_box, time::Instant};
    let mut rng = Rng(5726);
    let solids: [M4; 32] = std::array::from_fn(|i| {
        let c = v(
            ((i % 8) as f32 - 3.5) * 5.1,
            ((i / 8) as f32 - 1.5) * 4.5,
            -rng.range(17.5, 20.),
        );
        let q = Quat::euler(v(
            rng.range(-5., 5.),
            rng.range(-18., 18.),
            rng.range(-8., 8.),
        ));
        M4::trs(c, q, v(4.8, 4., 0.7))
    });
    let candidates: Vec<_> = (0..8192)
        .map(|_| {
            let d = rng.range(26., 95.);
            let c = v(rng.range(-0.94, 0.94) * d, rng.range(-0.56, 0.56) * d, -d);
            let half = v(
                rng.range(0.05, 0.57),
                rng.range(0.05, 0.72),
                rng.range(0.1, 0.62),
            );
            (c, half)
        })
        .collect();
    const WARM: usize = 20;
    const N: usize = 200;
    let (mut builds, mut queries) = ([0u128; N], [0u128; N]);
    let (mut hidden, mut covered) = (0usize, 0usize);
    let mut p = DepthPyramid::default();
    for frame in 0..WARM + N {
        let phase = frame as f32 * TAU / N as f32;
        let eye = v(phase.cos(), phase.sin() * 0.5, 0.);
        let clip = Camera::new(eye, -Z * 38., 68.)
            .matrices(16. / 9., [0., 0.])
            .0;
        let start = Instant::now();
        p.begin(black_box(clip), 1920, 1080);
        for &model in black_box(&solids) {
            p.add_box(model);
        }
        p.finish();
        let mid = Instant::now();
        let mut count = 0;
        for &(c, half) in black_box(&candidates) {
            count += usize::from(p.hidden(c, half));
        }
        let end = Instant::now();
        black_box(count);
        if frame >= WARM {
            builds[frame - WARM] = (mid - start).as_nanos();
            queries[frame - WARM] = (end - mid).as_nanos();
            hidden += count;
            covered += p.stats().covered as usize;
        }
    }
    let stats = p.stats();
    let mut total = std::array::from_fn::<_, N, _>(|i| builds[i] + queries[i]);
    println!(
        "{}×{}, {} levels, {} depth bytes",
        stats.width,
        stats.height,
        stats.levels,
        p.depths.len() * 4
    );
    println!(
        "Covered {covered}/{} cells, rejected {hidden}/{} candidates",
        N * (stats.width * stats.height) as usize,
        N * candidates.len()
    );
    for (name, times) in [
        ("Build", &mut builds),
        ("Query", &mut queries),
        ("Total", &mut total),
    ] {
        times.sort_unstable();
        let median = (times[N / 2 - 1] + times[N / 2]) as f64 / 2000.;
        let p95 = times[N * 95 / 100 - 1] as f64 / 1000.;
        println!("{name:5}  median {median:8.3} us    p95 {p95:8.3} us");
    }
    assert!(hidden > 0 && hidden < N * candidates.len());
}
