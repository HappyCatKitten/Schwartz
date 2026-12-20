use super::*;

#[test]
fn the_removed_center_alone_can_miss_a_changed_surface() {
    // p lies on one of the new triangles. Its spoke toward d crosses
    // diagonal a-c at (0, 1/3, 0), above the new surface at the origin.
    let p = v(-0.5, 0., 0.5);
    let [a, b, c, d] = [
        v(-1., 0., -1.),
        v(-1., 0., 1.),
        v(1., 0., 1.),
        v(1., 1., -1.),
    ];
    assert_eq!(simplify::surface_sq(a, b, c, p), 0.);
    let limit = bounded::fan_error(p, a, &[a, b, c, d], Y);
    assert!((1. / 3. ..=1.).contains(&limit), "{limit}");
    assert!(bounded::straight(Z, Z * 0.1, Z * 2.));
    assert!(!bounded::straight(Z + X * 0.001, Z * 0.1, Z * 2.));
    assert!(!bounded::straight(-Z, Z * 0.1, Z * 2.));
}

#[test]
fn off_axis_projection_requires_extra_margin() {
    let a = v(639., 359., 720.);
    let b = a + Z;
    let project = |p: V3| v(p.x, p.y, 0.) * (720. / p.z);
    let measured = (project(a) - project(b)).len();
    let view = View {
        focal_px: 720.,
        ..View::default()
    };
    let corrected = view.for_viewport(1280, 720);
    assert!(measured > view.focal_px / a.len());
    assert!(measured < corrected.focal_px / a.len());
    assert_eq!(view.for_viewport(0, 720).threshold, 0.);
}

fn fan(m: &mut Mesh, x: f32) {
    let o = m.vertex(v(x, 0.5, 0.), Y, [0.5, 0.5], BASE);
    for [x, z] in [[-1., -1.], [-1., 1.], [1., 1.], [1., -1.]] {
        m.vertex(v(x, 0., z), Y, [x, z], BASE);
    }
    for i in 0..4 {
        m.tri(o, o + 1 + i, o + 1 + (i + 1) % 4);
    }
}

#[test]
fn compact_encloses_roundoff_and_falls_back_on_collisions_or_moving_borders() {
    let original = vec![
        bounded::Lineage {
            normal: Y,
            error: 0.
        };
        8
    ];
    let mut m = Mesh::default();
    let x = 0.1234567_f32;
    fan(&mut m, x);
    let (page, _, error) = bounded::compact_page(&m, &original[..4]).unwrap();
    assert_eq!(boundary(&[&m]), boundary(&[&page]));
    assert!(error > 0.);
    assert!(error >= (page.verts[0].p.x - x).abs());
    // Two distinct interior points would alias even at the finest permitted
    // grid. Their own triangles stay well-shaped, so a normal test alone
    // would not detect this.
    fan(&mut m, x.next_up());
    assert!(bounded::compact_page(&m, &original).is_none());
    let mut m = Mesh::default();
    fan(&mut m, x);
    m.verts[1].n = v(0.13, 0.8, 0.23).norm();
    assert!(bounded::compact_page(&m, &original[..4]).is_none());
    m.verts[1].n = Y;
    m.verts[1].p.x = 1.0e-10;
    assert!(bounded::compact_page(&m, &original[..4]).is_none());
}

#[test]
fn preserve_mirrored_uv_regions_and_complete_cuts_through_zoom() {
    let mut source = strip_rows(32);
    for a in &mut source.verts {
        a.p.y = (a.p.x * 0.65).sin() * (a.p.z * 0.31).cos() * 0.8;
    }
    let outline = boundary(&[&source]);
    let bytes = build_graph_bounded(&source, cfg(), true).unwrap();
    assert_eq!(bytes, build_graph_bounded(&source, cfg(), true).unwrap());
    let cat = Catalog::parse(&bytes).unwrap();
    let root = cat.nodes[0];
    assert!(root.triangles < root.source_triangles);
    let pages = (0..cat.nodes.len())
        .map(|i| cat.mesh(i as u32, &bytes).unwrap())
        .collect::<Vec<_>>();
    let mut transitions = 0;
    let mut last = Vec::new();
    let mut cut = Cut::default();
    for frame in 0..=240 {
        let phase = frame as f32 * std::f32::consts::TAU / 240.;
        let d = 2.0f32.powf(4.5 + 6.5 * phase.cos());
        let eye = root.center + v(phase.sin() * 0.25, d, 0.) * root.radius;
        let view = View {
            eye,
            threshold: 2.,
            focal_px: 720.,
            pages: u32::MAX,
            triangles: u32::MAX,
            ..View::default()
        }
        .for_viewport(1280, 720);
        cut.update(&cat, view, |_| true);
        assert!(cut.max_error_px <= view.threshold);
        assert_eq!((cut.limited, cut.fallbacks), (0, 0));
        cut.draw.sort_unstable();
        if last == cut.draw {
            continue;
        }
        transitions += 1;
        last.clone_from(&cut.draw);
        let visible = cut
            .draw
            .iter()
            .map(|&id| &pages[id as usize])
            .collect::<Vec<_>>();
        assert_eq!(boundary(&visible), outline);
        let mut area = [0.; 9];
        for m in visible {
            for &tri in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| m.verts[i as usize]);
                let strip = a.style as usize - 32;
                let start = 4. * strip as f32;
                assert!(simplify::uv_area(a.uv, b.uv, c.uv) * a.tint.z < 0.);
                for r in [a, b, c] {
                    assert_eq!(r.style, a.style);
                    assert_eq!(r.tint.z, a.tint.z);
                    assert!(r.n.x * r.tint.z > 0.);
                    assert!((start..=start + 4.).contains(&r.p.x));
                }
                area[strip] += (b.p - a.p).cross(c.p - a.p).y * 0.5;
            }
        }
        // Positive orientation, original outline and exact area for each
        // material strip rule out lost, folded and overlapping chart patches.
        assert_eq!(area, [192.; 9]);
    }
    assert!(transitions > 4, "only {transitions} distinct cuts");
    let near = View {
        threshold: 0.,
        ..View::default()
    };
    cut.update(&cat, near, |id| id == 0);
    assert_eq!(cut.draw, [0]);
    assert!(cut.fallbacks > 0 && cut.max_error_px > 0.);
}

#[test]
fn bounded_cook_rejects_degenerate_input_without_changing_legacy_mode() {
    let mut m = grid(4);
    m.indices[1] = m.indices[0];
    assert!(build_graph_bounded(&m, cfg(), false).is_err());
    assert!(build_graph(&m, cfg()).is_ok());
    assert_eq!(remove_collapsed_faces(&mut m), Ok(1));
    assert!(build_graph_bounded(&m, cfg(), false).is_ok());
}

#[test]
fn import_cleanup_preserves_thin_faces_and_uv_seams() {
    let mut m = Mesh::default();
    for (i, p) in [ZERO, X, X * 2., X + Y * 1e-10, ZERO, Y]
        .into_iter()
        .enumerate()
    {
        m.vertex(p, Z, [i as f32, 0.], BASE);
    }
    let original = m.verts.clone();
    m.indices = vec![0, 1, 2, 0, 1, 3, 0, 4, 5, 4, 1, 5, 5, 5, 2];
    assert_eq!(remove_collapsed_faces(&mut m), Ok(3));
    assert_eq!(m.verts, original);
    assert_eq!(m.indices, [0, 1, 3, 4, 1, 5]);
    assert_eq!(remove_collapsed_faces(&mut m), Ok(0));
    assert!(!bounded::collapsed(X, ZERO, Y * 1e-27));
}

#[test]
fn import_cleanup_rejects_bad_inputs_atomically() {
    let mut m = grid(2);
    for ids in [
        vec![1, 1, 3],
        vec![0, 0, 1, 2, 3],
        vec![3, 4, 5, 1, 2, u32::MAX],
    ] {
        m.indices = ids.clone();
        assert!(remove_collapsed_faces(&mut m).is_err());
        assert_eq!(m.indices, ids);
    }
}
