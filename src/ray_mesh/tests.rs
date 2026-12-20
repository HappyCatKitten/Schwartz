use super::*;

fn triangle(z: f32, owner: u32) -> Record {
    [
        0.,
        0.,
        z,
        owner as f32,
        1.,
        0.,
        z,
        15.,
        0.,
        1.,
        z,
        6.,
        0.35,
        0.5,
        -0.,
        12.,
    ]
}

fn shot(x: f32, y: f32) -> [f32; 8] {
    [x, y, 0., 0., 0., -0., 2., 8.]
}

#[test]
fn two_sided_winding_nonunit_and_exact_endpoints() {
    let t = build(&triangle(2., 123)).unwrap();
    let mut ray = shot(0.25, 0.5);
    ray[3] = 1.;
    ray[7] = 1.;
    assert_eq!(
        trace(&t, &ray).unwrap(),
        [1., 0.25, 0.5, 0., 0., 0., 1., 123., 15., 6., 1., 1.]
    );
    ray[2] = 4.;
    ray[6] = -2.;
    assert_eq!(
        trace(&t, &ray).unwrap(),
        [1., 0.25, 0.5, 0., 0., 0., 1., 123., 15., 6., 1., 1.]
    );
    ray[3] = 1_f32.next_up();
    ray[7] = 2.;
    assert_eq!(trace(&t, &ray).unwrap()[3], -1.);
    ray[3] = 0.;
    ray[7] = 1_f32.next_down();
    assert_eq!(trace(&t, &ray).unwrap()[3], -1.);
    ray[3] = -1.;
    ray[7] = 0.;
    ray[2] = 0.;
    assert_eq!(trace(&t, &ray).unwrap()[0], -1.);
    ray[2] = 2.;
    ray[3] = 0.;
    ray[7] = 0.;
    assert_eq!(trace(&t, &ray).unwrap()[3], 0.);
    ray[4] = 1.;
    ray[6] = 0.;
    ray[7] = 2.;
    assert_eq!(trace(&t, &ray).unwrap()[3], -1.);
}

#[test]
fn touch_the_entire_shared_diagonal_without_cracks() {
    let a = triangle(4., 1);
    let mut b = triangle(4., 2);
    b[0] = 1.;
    b[1] = 1.;
    let tree = build(&[a, b].concat()).unwrap();
    let mut rays = Vec::new();
    for i in 0..=256 {
        let x = i as f32 / 256.;
        rays.extend(shot(x, 1. - x));
    }
    let output = trace(&tree, &rays).unwrap();
    for hit in output.as_chunks::<12>().0 {
        assert_eq!([hit[0], hit[3], hit[7], hit[11]], [2., 0., 1., 2.]);
        assert_eq!(hit[1] + hit[2], 1.);
    }
    let left = trace(&tree, &shot(0.5_f32.next_down(), 0.5)).unwrap();
    let right = trace(&tree, &shot(0.5_f32.next_up(), 0.5)).unwrap();
    assert_eq!([left[3], left[6], right[3], right[6]], [0., 1., 1., -1.]);
}

#[test]
fn empty_collapsed_slivers_and_large_translation() {
    let empty = build(&[]).unwrap();
    assert_eq!(empty, [0.; 4]);
    assert!(trace(&empty, &[]).unwrap().is_empty());
    assert_eq!(
        trace(&empty, &shot(0., 0.)).unwrap(),
        [0., 0., 0., -1., 0., 0., 0., 0., 0., 0., 0., 0.]
    );
    let mut line = triangle(2., 21);
    line[8] = 2.;
    line[9] = 0.;
    assert_eq!(build(&line).unwrap(), [0., 0., 1., 0.]);
    let mut skinny = triangle(3., 22);
    skinny[4] = 1.0e-14;
    let mut translated = triangle(6., 23);
    translated[0] = 999_999.75;
    translated[4] = 1_000_000.;
    translated[8] = 999_999.75;
    let t = build(&[line, skinny, translated].concat()).unwrap();
    assert_eq!(&t[..4], &[1., 2., 3., 0.]);
    assert_eq!(trace(&t, &shot(1.0e-15, 0.25)).unwrap()[7], 22.);
    assert_eq!(trace(&t, &shot(1.1e-14, 0.)).unwrap()[3], -1.);
    assert_eq!(trace(&t, &shot(1_000_000. - 0.125, 0.25)).unwrap()[7], 23.);
    // Subtracting the large vertex first rounds the tiny edge away even in f64.
    let mut needle = triangle(2., 35);
    needle[0] = 1e6;
    needle[1] = 1e6;
    needle[4] = 0.;
    needle[8] = f32::from_bits(1);
    needle[9] = 0.;
    let t = build(&needle).unwrap();
    assert_eq!(t[1], 1.);
    let at_vertex = trace(&t, &shot(0., 0.)).unwrap();
    assert_eq!([at_vertex[6], at_vertex[7]], [1., 35.]);
}

#[test]
fn opposite_winding_and_overlapping_nearest() {
    let mut back = triangle(1., 11);
    back.swap(4, 8);
    back.swap(5, 9);
    let tree =
        build(&[triangle(5., 10), back, triangle(1., 12), triangle(3., 13)].concat()).unwrap();
    let mut ray = shot(0.125, 0.25);
    let hit = trace(&tree, &ray).unwrap();
    assert_eq!(
        hit,
        [0.5, 0.25, 0.125, 1., 0., 0., -1., 11., 15., 6., 1., 4.]
    );
    ray[3] = 0.51;
    let hit = trace(&tree, &ray).unwrap();
    assert_eq!([hit[0], hit[7]], [1.5, 13.]);
}
#[test]
fn rejects_partial_invalid_and_oversized_builds() {
    for size in 1..16 {
        assert!(build(&[0.; 16][..size]).is_err());
    }
    assert!(build(&vec![0.; 16 * (LIMIT + 1)]).is_err());
    let mut t = triangle(1., 16_777_215);
    t[7] = 0.;
    t[11] = 16_777_215.;
    t[15] = 65_504.;
    assert!(build(&t).is_ok());
    for i in 0..16 {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut bad = t;
            bad[i] = invalid;
            assert!(build(&[t, bad].concat()).is_err());
        }
    }
    for i in [3, 7, 11] {
        for v in [-1., 1.5, 16_777_216.] {
            let mut bad = t;
            bad[i] = v;
            assert!(build(&bad).is_err());
        }
    }
    for (i, v) in [
        (0, 1_000_001.),
        (9, -1_000_001.),
        (12, -0.01),
        (14, 1.1),
        (15, -0.01),
        (15, 65_505.),
    ] {
        let mut bad = t;
        bad[i] = v;
        assert!(build(&bad).is_err());
    }
    t[4] = 0.;
    t[7] = 0.5;
    assert!(
        build(&t).is_err(),
        "Collapsed geometry still needs valid metadata"
    );
}

#[test]
fn rejects_bad_rays_even_for_an_empty_tree() {
    let tree = build(&[]).unwrap();
    let good = shot(0.5, 0.5);
    for n in 1..8 {
        assert!(trace(&tree, &good[..n]).is_err());
    }
    for i in 0..8 {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut bad = good;
            bad[i] = v;
            assert!(trace(&tree, &[good, bad].concat()).is_err());
        }
    }
    let mut ray = good;
    ray[3] = ray[7].next_up();
    assert!(trace(&tree, &ray).is_err());
    ray[3] = 0.;
    ray[6] = -0.;
    assert!(trace(&tree, &ray).is_err());
    ray[6] = f32::from_bits(1);
    assert!(trace(&tree, &ray).is_ok());
}

fn clusters() -> Vec<f32> {
    let mut source = Vec::new();
    for x in [80., -80.] {
        for id in 0..6 {
            let mut t = triangle(4., id);
            for k in [0, 4, 8] {
                t[k] += x;
            }
            source.extend_from_slice(&t);
        }
    }
    build(&source).unwrap()
}

#[test]
fn two_spatial_clusters_prune_each_other_and_preserve_records() {
    let tree = clusters();
    assert_eq!(tree, clusters());
    assert_eq!(&tree[..4], &[3., 12., 12., 0.]);
    let nodes = tree[4..28].as_chunks::<8>().0;
    assert_eq!(
        nodes.iter().map(|n| (n[3], n[7])).collect::<Vec<_>>(),
        [(-1., 3.), (0., 6.), (6., 12.)]
    );
    for (i, t) in tree[28..].as_chunks::<16>().0.iter().enumerate() {
        let mut expected = triangle(4., (i % 6) as u32);
        for k in [0, 4, 8] {
            expected[k] += if i < 6 { -80. } else { 80. };
        }
        assert_eq!(t.map(f32::to_bits), expected.map(f32::to_bits));
        for v in t[..12].as_chunks::<4>().0 {
            let leaf = &nodes[1 + i / 6];
            for j in 0..3 {
                assert!(leaf[j] < v[j] && leaf[j + 4] > v[j]);
            }
        }
    }
    let rays = [
        shot(-79.75, 0.25),
        shot(80.25, 0.25),
        shot(0., 0.25),
        shot(255., 0.25),
    ];
    let result = trace(&tree, rays.as_flattened()).unwrap();
    let work = result
        .as_chunks::<12>()
        .0
        .iter()
        .map(|h| (h[3], h[10], h[11]))
        .collect::<Vec<_>>();
    assert_eq!(
        work,
        [(0., 3., 6.), (6., 3., 6.), (-1., 3., 0.), (-1., 1., 0.)]
    );
}

#[test]
fn corrupt_headers_bounds_escapes_payloads_and_ranges_are_rejected() {
    let tree = clusters();
    let reject = |data: &[f32]| {
        assert!(trace(data, &[]).is_err());
        assert!(trace(data, &shot(0., 0.)).is_err());
    };
    for n in 0..tree.len() {
        reject(&tree[..n]);
    }
    let mut trailing = tree.clone();
    trailing.push(0.);
    reject(&trailing);
    for i in 0..tree.len() {
        let mut bad = tree.clone();
        bad[i] = f32::NAN;
        reject(&bad);
    }
    for (i, value) in [
        (0, 0.),
        (0, 1.25),
        (0, f32::MAX),
        (1, 11.),
        (2, 11.),
        (2, (LIMIT + 1) as f32),
        (3, 1.),
        (4, -1.),
        (4, 99.),
        (6, f32::INFINITY),
        (7, -2.),
        (7, 0.),
        (11, 0.),
        (11, 2.),
        (11, 4.),
        (12, -100.),
        (12, -79.),
        (15, -1.),
        (15, 1.),
        (19, 0.),
        (19, 7.),
        (19, 5.),
        (23, 5.),
        (23, 7.),
        (23, 6.1),
        (27, 11.),
        (27, 13.),
        (28, 0.),
        (31, 1.2),
        (40, 3.),
        (43, -1.),
    ] {
        let mut bad = tree.clone();
        bad[i] = value;
        reject(&bad);
    }
    let mut degenerate = tree.clone();
    degenerate[32] = degenerate[28];
    reject(&degenerate);
    let mut nested = build(&triangle(3., 1).repeat(100)).unwrap();
    nested[19] += 2.; // The left child falsely skips into its sibling's subtree.
    reject(&nested);
}

#[test]
#[ignore = "Allocates a full-size scene to check the public triangle limit"]
fn maximum_scene_and_centroid_ties() {
    let t = build(&triangle(4., 1).repeat(LIMIT)).unwrap();
    assert_eq!(t[1], LIMIT as f32);
    assert!(t.len() <= 32 * LIMIT - 4);
    let hits = trace(&t, &[shot(0.2, 0.2), shot(5., 5.)].concat()).unwrap();
    assert_eq!(hits[3], 0.);
    assert_eq!(hits[10], t[0]);
    assert_eq!(hits[11], LIMIT as f32);
    assert_eq!([hits[15], hits[22], hits[23]], [-1., 1., 0.]);
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// Independent f64 Möller–Trumbore oracle. No ray-box tests, edge-volume
// code, BVH traversal, reconstructed positions or tolerance-based culling.
fn brute(records: &[Record], raw: &[f32; 8]) -> [f32; 10] {
    let origin = point(raw);
    let dir = point(&raw[4..]);
    let mut best = raw[7] as f64;
    let mut out = [0.; 10];
    out[3] = -1.;
    for (i, row) in records.iter().enumerate() {
        let a = point(row);
        let b = sub(point(&row[4..]), a);
        let c = sub(point(&row[8..]), a);
        let p = cross(dir, c);
        let det = dot(b, p);
        if det == 0. {
            continue;
        }
        let s = sub(origin, a);
        let u = dot(s, p) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, b);
        let v = dot(dir, q) / det;
        if v < 0. || u + v > 1. {
            continue;
        }
        let t = dot(c, q) / det;
        if t < raw[3] as f64 || t > best || t == best && out[3] >= 0. {
            continue;
        }
        let n = cross(b, c);
        let length = dot(n, n).sqrt();
        best = t;
        out = [
            t as f32,
            u as f32,
            v as f32,
            i as f32,
            (n[0] / length) as f32,
            (n[1] / length) as f32,
            (n[2] / length) as f32,
            row[3],
            row[7],
            row[11],
        ];
    }
    out
}

fn verify(records: &[Record], rays: &[[f32; 8]]) -> (usize, usize) {
    let tree = build(records.as_flattened()).unwrap();
    let ordered = tree[4 + 8 * tree[0] as usize..].as_chunks::<16>().0;
    let actual = trace(&tree, rays.as_flattened()).unwrap();
    let mut hits = 0;
    let mut tests = 0;
    for (i, (ray, row)) in rays.iter().zip(actual.as_chunks::<12>().0).enumerate() {
        let expected = brute(ordered, ray);
        assert!(row.iter().all(|v| v.is_finite()));
        for (j, (&a, b)) in row.iter().zip(expected).enumerate() {
            if j == 3 || j >= 7 {
                assert_eq!(a, b, "ray {i} field {j}");
            } else {
                assert!(
                    (a - b).abs() <= 2e-6 * b.abs().max(1.),
                    "ray {i} field {j}, {a} versus {b}"
                );
            }
        }
        assert!(row[10] >= 1. && row[10] <= tree[0] && row[11] <= tree[1]);
        hits += usize::from(row[3] >= 0.);
        tests += row[11] as usize;
    }
    eprintln!(
        "{} triangles, {} rays, {hits} hits, {tests} triangle tests",
        records.len(),
        rays.len()
    );
    (hits, tests)
}

#[test]
fn disordered_scene_agrees_with_double_precision_oracle() {
    let mut seed = 0x5da67d10u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216. - 0.5
    };
    let mut mesh = Vec::new();
    let mut rays = Vec::new();
    for i in 0..251 {
        let mut row = triangle(0., i + 1);
        for axis in 0..3 {
            row[axis] = random() * 180.;
            row[axis + 4] = row[axis] + random() * 24.;
            row[axis + 8] = row[axis] + random() * 24.;
        }
        row[7] = i as f32;
        row[11] = (i % 7) as f32;
        mesh.push(row);
        let mut ray = [0.; 8];
        ray[3] = 0.01;
        ray[7] = 2.;
        for axis in 0..3 {
            ray[axis] = random() * 120.;
            ray[axis + 4] =
                row[axis] * 0.5 + row[axis + 4] * 0.25 + row[axis + 8] * 0.25 - ray[axis];
        }
        rays.push(ray);
        for _ in 0..3 {
            for axis in 0..3 {
                ray[axis] = random() * 240.;
                ray[axis + 4] = random() * 90.;
            }
            rays.push(ray);
        }
    }
    let (hits, cost) = verify(&mesh, &rays);
    assert!(hits >= mesh.len() && hits < rays.len());
    assert!(cost < rays.len() * mesh.len() / 5);
}

#[test]
fn doorway_rails_and_overlapping_wall_agree_with_oracle() {
    let mut mesh = Vec::new();
    let mut quad = |x: f32, y: f32, w: f32, h: f32, z: f32, id: f32| {
        let mut a = [
            x,
            y,
            z,
            id,
            x + w,
            y,
            z,
            1.,
            x,
            y + h,
            z,
            2.,
            0.4,
            0.4,
            0.4,
            1.,
        ];
        mesh.push(a);
        a[0] = x + w;
        a[1] = y + h;
        a[7] = 2.;
        mesh.push(a);
    };
    for x in -8..8 {
        for y in -4..4 {
            if !((-1..1).contains(&x) && (-2..2).contains(&y)) {
                quad(x as f32, y as f32, 1., 1., 4., 10.);
            }
        }
    }
    for i in -3..=3 {
        quad(i as f32 * 0.25, -2., 0.01, 4., 6., 20.);
    }
    quad(-2., -3., 3., 6., 9., 30.);
    quad(-1., -3., 1.5, 6., 8.5, 40.);
    let mut rays = Vec::new();
    for x in -110..110 {
        for y in -7..7 {
            rays.push(shot(x as f32 * 0.0105 + 0.002, y as f32 * 0.309 + 0.018));
        }
    }
    let (hits, cost) = verify(&mesh, &rays);
    assert!(hits > rays.len() * 9 / 10);
    assert!(cost < rays.len() * mesh.len() / 8);
}

#[test]
fn distant_vertex_hits_remain_inside_a_zero_width_interval() {
    // All coordinates are exact integers in f32. Hit B at t=1 or t=3.
    // Products in the plane division can nevertheless exceed 53 bits.
    let mut seed = 0x5da67d10u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 12) as i32 - 524_288) as f32
    };
    for i in 0..256 {
        let t = if i < 128 { 1. } else { 3. };
        let row = [
            random(),
            random(),
            random(),
            1.,
            random(),
            random(),
            random(),
            2.,
            random(),
            random(),
            random(),
            3.,
            1.,
            1.,
            1.,
            0.,
        ];
        let mut ray = [
            row[4] - t * 153_517.,
            row[5] + t * 338_942.,
            row[6] - t * 115_387.,
            t,
            153_517.,
            -338_942.,
            115_387.,
            t,
        ];
        let tree = build(&row).unwrap();
        let hit = trace(&tree, &ray).unwrap();
        assert_eq!(&hit[..4], &[t, 1., 0., 0.]);
        ray[3] = t.next_down();
        ray[7] = ray[3];
        assert_eq!(trace(&tree, &ray).unwrap()[3], -1.);
    }
}
