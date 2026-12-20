use super::*;
use crate::{
    mesh::{Finish as Paint, Mesh},
    scene::{Actor, DYNAMIC, GLASS, HIDDEN, HOVER, PULSE},
    terrain::VOID,
};

fn config(dims: [usize; 3]) -> Config {
    Config {
        center: V3::from(&dims.map(|x| x as f32)) * 0.5,
        pitch: 1.,
        dims,
    }
}

fn panel(level: &mut Level, p: V3, u: V3, w: V3, style: f32) -> Actor {
    let mut m = Mesh::default();
    m.panel([p, p + u, p + u + w, p + w], Paint(ONE, style));
    let mut a = Actor::new(level.register(m).unwrap(), ZERO);
    a.mat.color = ONE;
    a
}

fn word(data: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) as usize
}

// Read each image from its documented dimensions, independently of the writer.
fn pixel(data: &[u8], image: usize, card: usize, sub: usize) -> [u8; 4] {
    let volume = word(data, 8) * word(data, 12) * word(data, 16);
    let count = word(data, 20);
    let field = volume.div_ceil(2048) * 2048;
    let rows = count.div_ceil(512);
    let i = match image {
        0 => card,
        1 => field + card,
        _ => {
            field
                + 512 * rows
                + (image - 2) * 1024 * 2 * rows
                + (card / 512 * 2 + sub / 2) * 1024
                + card % 512 * 2
                + sub % 2
        }
    };
    data[64 + i * 4..68 + i * 4].try_into().unwrap()
}

#[test]
fn distance_matches_exhaustive_search_on_uneven_grids() {
    for dims in [[1, 1, 1], [9, 7, 5], [1, 11, 13], [256, 2, 1], [23, 1, 7]] {
        let [nx, _, nz] = dims;
        let size: usize = dims.iter().product();
        let coords = |i: usize| [i % nx, i / nx / nz, i / nx % nz];
        let mut ids = vec![0; size];
        for i in [0, size / 5, size / 2, size - 1] {
            ids[i] = 1;
        }
        let sites: Vec<_> = (0..size)
            .filter(|&i| i * 17 % 73 == 0 || ids[i] != 0)
            .collect();
        for &i in &sites {
            ids[i] = 1;
        }
        let field = distance::transform(&ids, dims);
        for (i, &d) in field.iter().enumerate() {
            let expected = sites
                .iter()
                .map(|&j| {
                    coords(i)
                        .into_iter()
                        .zip(coords(j))
                        .map(|(a, b)| a.abs_diff(b).pow(2))
                        .sum::<usize>()
                })
                .min()
                .unwrap();
            assert_eq!(d as usize, expected);
        }
    }
}

#[test]
fn open_surface_distances_are_unsigned_rounded_down_and_saturated() {
    let mut level = Level::new(VOID, 0);
    let a = panel(&mut level, Z * 1.25, X, Y, 0.);
    level.scene.spawn(a).unwrap();
    let data = cook(&level, &[], config([41, 2, 3])).unwrap();
    assert_eq!(&data[0..8], b"SCCARDS1");
    assert_eq!(word(&data, 20), 1);
    assert_eq!(&data[24..36], &[0; 12]);
    assert_eq!(&data[36..40], &1f32.to_le_bytes());
    assert_eq!(&data[40..64], &[0; 24]);
    assert_eq!(data.len(), 64 + 2048 * 4 + 512 * 4 + 3 * 1024 * 2 * 4);
    for y in 0..2 {
        for z in 0..3 {
            for x in 0..41 {
                let d2 = x * x + y * y + usize::from(z != 1);
                let d = ((d2 as f64).sqrt() * 8.) as u8;
                assert_eq!(
                    pixel(&data, 0, x + 41 * (z + 3 * y), 0),
                    [u8::from(d == 0), 0, 0, d]
                );
            }
        }
    }
    assert_eq!(pixel(&data, 1, 0, 0), [0, 0, 1, 2]);
    assert!(data[64 + 41 * 2 * 3 * 4..64 + 2048 * 4]
        .iter()
        .all(|&x| x == 0));
    for img in 1..5 {
        for s in 0..4 {
            assert_eq!(pixel(&data, img, 1, s), [0; 4]);
        }
    }
}

#[test]
fn imported_cutout_metal_emission_and_uvs_follow_all_three_card_axes() {
    let mut maps = vec![];
    maps.extend(2u32.to_le_bytes());
    maps.extend(1u32.to_le_bytes());
    for x in [1f32, 1., 3., 0.5, 0.5, 1., 1., 0.5] {
        maps.extend(x.to_le_bytes());
    }
    maps.extend([255, 0, 0, 0, 255, 0, 0, 255]);
    maps.extend([0, 255, 0, 255, 0, 0, 0, 255]);
    maps.extend([0, 0, 255, 0, 0, 0, 255, 0]);
    maps.extend([255, 255, 255, 0, 0, 255, 0, 255]);
    for (axis, n, encoded) in [(0, X, [255, 128]), (1, Y, [128, 255]), (2, Z, [128, 128])] {
        let mut level = Level::new(VOID, 0);
        let mut a = panel(&mut level, n * 0.25, [Y, Z, X][axis], [Z, X, Y][axis], 32.);
        a.mat.color = v(0.5, 1., 1.);
        for vertex in &mut level.meshes[0].verts {
            vertex.tint = v(0.4, 0.7, -7.);
        }
        level.scene.spawn(a).unwrap();
        let data = cook(&level, &maps, config([1; 3])).unwrap();
        assert_eq!(pixel(&data, 1, 0, 0), [0, 0, 0, axis as u8]);
        assert_eq!(pixel(&data, 2, 0, 0), [128, 0, 0, 65]);
        assert_eq!(pixel(&data, 2, 0, 1), [0, 180, 0, 65]);
        assert_eq!(pixel(&data, 2, 0, 3), [128, 255, 255, 65]);
        assert_eq!(pixel(&data, 3, 0, 0), [encoded[0], encoded[1], 255, 0]);
        assert_eq!(pixel(&data, 4, 0, 0), [64, 0, 0, 0]);
        assert_eq!(pixel(&data, 4, 0, 3), [0, 64, 0, 0]);
        for img in 2..5 {
            assert_eq!(pixel(&data, img, 0, 2), [0; 4]);
        }
        assert!(cook(&level, &[], config([1; 3])).is_err());
        let target = ONE * 0.5 - n * 0.25;
        let view = card_view(target + n * 1.8, target);
        let (masked, stats) =
            cook_coverage(&level, &maps, config([1; 3]), false, 1, &[view]).unwrap();
        assert_eq!(masked, data);
        assert!(stats.visible_samples > 640 && stats.visible_samples < 900);
        assert_eq!(stats.material_views, 1);
        assert_eq!(stats.emissive_views, 1);
    }
}

#[test]
fn sloped_open_quad_splits_even_a_sliver_at_the_depth_boundary() {
    let mut level = Level::new(VOID, 0);
    let a = panel(&mut level, Z * 0.95, X + Z * 0.5, Y, 0.);
    level.scene.spawn(a).unwrap();
    let data = cook(&level, &[], config([1, 1, 2])).unwrap();
    assert_eq!(word(&data, 20), 2);
    for left in [0, 2] {
        assert_eq!(pixel(&data, 3, 0, left)[2], 51);
        assert_eq!(pixel(&data, 3, 0, left + 1)[2], 0);
        assert_eq!(pixel(&data, 3, 1, left)[2], 204);
        assert_eq!(pixel(&data, 3, 1, left + 1)[2], 255);
        assert_eq!(pixel(&data, 2, 0, left)[3], 249);
        assert_eq!(pixel(&data, 2, 1, left)[3], 20);
    }
}

#[test]
fn precise_capture_keeps_legacy_rgb_and_recovers_dim_light() {
    let mut level = Level::new(VOID, 0);
    let mut a = panel(&mut level, Z * 0.5, X, Y, 0.);
    a.mat.glow = 0.003;
    a.mat.color = X;
    level.scene.spawn(a).unwrap();
    let original = cook(&level, &[], config([1; 3])).unwrap();
    let mut precise = cook_precise_emission(&level, &[], config([1; 3])).unwrap();
    for i in [0, 1, 1024, 1025] {
        let p = precise.len() - 1024 * 2 * 4 + 4 * i;
        // A red base code of 0 with digit 3 from the coarse table.
        assert_eq!(&precise[p..p + 4], &[0, 0, 0, 4]);
        precise[p + 3] = 0;
    }
    assert_eq!(precise, original);
}

#[test]
fn residual_never_reduces_accuracy_or_changes_black() {
    // Independent unpack, sweeping combinations of weak and strong channels.
    let mut before = 0.;
    let mut after = 0.;
    for i in 0..8192 {
        let f = |k: usize| (k as f32 / 256. - 22.).exp2();
        let light = [
            f(i),
            f(i * 151 % 8192),
            if i % 2 == 0 { 0. } else { f(8191 - i) },
        ];
        let base = light.map(|x| byte((1. + x).log2() / 8.));
        let extra = super::super::card_energy::residual(base, light);
        assert!(extra <= 250);
        for c in 0..3 {
            let code = base[c] as f64;
            let source = light[c].min(255.) as f64;
            let delta = if extra == 0 {
                0.
            } else {
                let idx = ((extra - 1) / [1, 5, 25][c] % 5) as usize;
                match (code == 0., extra > 125) {
                    (false, false) => [-0.4, -0.2, 0., 0.2, 0.4][idx],
                    (false, true) => [-0.3, -0.1, 0., 0.1, 0.3][idx],
                    (true, false) => [0., 1., 8., 27., 64.][idx] / 160.,
                    (true, true) => [0., 1., 8., 27., 64.][idx] / 640.,
                }
            };
            let error = |v: f64| ((v.min(255.) * 8. / 255.).exp2() - 1. - source).abs();
            let a = error(code);
            let b = error(code + delta);
            assert!(b <= a + 1e-12);
            if source == 0. || source == 255. {
                assert_eq!(b, 0.);
            }
            before += a;
            after += b;
        }
    }
    assert!(after < before * 0.2);
}

#[test]
fn thin_emissive_strip_contributes_only_when_in_front_of_opaque_panel() {
    for front in [true, false] {
        for reversed in [true, false] {
            let mut level = Level::new(VOID, 0);
            let wall = panel(&mut level, Z * 0.5, X, Y, 0.);
            let mut light = panel(
                &mut level,
                v(0.02, 0., if front { 0.6 } else { 0.4 }),
                X * 0.1,
                Y,
                0.,
            );
            light.mat.glow = 3.;
            light.mat.color = X;
            let order = if reversed {
                [light, wall]
            } else {
                [wall, light]
            };
            for a in order {
                level.scene.spawn(a).unwrap();
            }
            let data = cook(&level, &[], config([1; 3])).unwrap();
            for s in 0..4 {
                // A 0.1-wide strip covers 20% of a 0.5-wide texel.
                let emission = if front && s % 2 == 0 { 22 } else { 0 };
                assert_eq!(pixel(&data, 4, 0, s), [emission, 0, 0, 0]);
                assert_eq!(pixel(&data, 3, 0, s)[2], 255);
                assert_eq!(pixel(&data, 2, 0, s)[3], 128);
            }
        }
    }
}

#[test]
fn static_transforms_use_inverse_transpose_and_exclude_transient_actors() {
    let mut level = Level::new(VOID, 0);
    let mut a = panel(&mut level, ZERO, X * 0.5, Y, 0.);
    for vertex in &mut level.meshes[0].verts {
        vertex.n = (X + Z).norm();
    }
    a.rot = Y * 90.;
    a.size = v(2., 1., 0.5);
    a.pos = v(2.25, 1., 4.);
    level.scene.spawn(a).unwrap();
    a.pos = v(0.25, 0., 1.);
    for (i, mut item) in [a; 6].into_iter().enumerate() {
        match i {
            0 => item.flags = HIDDEN,
            1 => {
                item.flags = GLASS;
                item.mat.glow = 1.52;
            }
            2 => item.body = DYNAMIC,
            3 => item.action = HOVER,
            4 => item.action = PULSE,
            _ => item.link = 1,
        }
        level.scene.spawn(item).unwrap();
    }
    let decoded = Level::decode(&level.encode().unwrap()).unwrap();
    let data = cook(&decoded, &[], config([4, 3, 5])).unwrap();
    assert_eq!(word(&data, 20), 1);
    assert_eq!(pixel(&data, 1, 0, 0), [2, 1, 3, 0]);
    for s in 0..4 {
        assert_eq!(pixel(&data, 3, 0, s), [255, 153, 255, 0]);
        assert_eq!(pixel(&data, 2, 0, s)[3], 65);
    }
    assert_eq!(oct(-Z), [255, 255]);
}

#[test]
fn high_card_id_and_last_padded_row_keep_their_coordinates() {
    let mut level = Level::new(VOID, 0);
    let mut a = panel(&mut level, Z * 0.5, X * 256., Y * 129., 0.);
    level.scene.spawn(a).unwrap();
    a.pos = Z;
    level.scene.spawn(a).unwrap();
    let data = cook(&level, &[], config([255, 129, 2])).unwrap();
    assert_eq!(word(&data, 20), 65790);
    assert_eq!(pixel(&data, 0, 65535, 0), [0, 0, 1, 0]);
    assert_eq!(pixel(&data, 1, 65789, 0), [254, 128, 1, 2]);
    assert_eq!(pixel(&data, 2, 65789, 3), [255, 255, 255, 128]);
    assert_eq!(pixel(&data, 2, 65790, 3), [0; 4]);
}

#[test]
fn invalid_volume_empty_capture_and_bad_table_are_rejected() {
    let level = Level::new(VOID, 0);
    let cfg = config([1; 3]);
    for bad in [
        Config {
            dims: [0, 1, 1],
            ..cfg
        },
        Config {
            dims: [1, 257, 1],
            ..cfg
        },
        Config {
            pitch: f32::NAN,
            ..cfg
        },
        Config { pitch: 0., ..cfg },
        Config {
            center: Y * 1e7,
            ..cfg
        },
    ] {
        assert_eq!(
            cook(&level, &[], bad).unwrap_err(),
            "Invalid surface card volume"
        );
    }
    assert!(cook(&level, &[], cfg).is_err());
    assert!(cook(&level, &[0; 10], cfg).is_err());
}

#[test]
fn secondary_projections_recover_corners_and_opposing_faces_with_a_cap() {
    let mut level = Level::new(VOID, 0);
    for a in [
        panel(&mut level, Z * 0.25, X * 2., Y, 0.),
        panel(&mut level, X * 0.375, Y, Z, 0.),
        panel(&mut level, X + Z * 0.75, Y, X, 0.),
    ] {
        level.scene.spawn(a).unwrap();
    }
    let cfg = config([2, 1, 1]);
    let legacy = cook(&level, &[], cfg).unwrap();
    assert_eq!(word(&legacy, 20), 2);
    assert_eq!(cook_layered(&level, &[], cfg, false, 0).unwrap(), legacy);
    assert!(cook_layered(&level, &[], cfg, false, 131073).is_err());
    let one = cook_layered(&level, &[], cfg, false, 1).unwrap();
    assert_eq!(word(&one, 20), 3);
    assert_eq!(word(&one, 40), 1);
    let both = cook_layered(&level, &[], cfg, false, 2).unwrap();
    assert_eq!(&both[..8], b"SCCARDS2");
    assert_eq!(word(&both, 20), 4);
    assert_eq!(word(&both, 40), 2);
    assert_eq!(pixel(&both, 0, 0, 0), [1, 0, 128, 1]);
    assert_eq!(pixel(&both, 0, 1, 0), [2, 0, 128, 0]);
    assert_eq!(pixel(&both, 1, 0, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(&both, 1, 2, 0), [0, 0, 0, 2]);
    assert_eq!(pixel(&both, 1, 1, 0), [1, 0, 0, 2]);
    assert_eq!(pixel(&both, 1, 3, 0), [1, 0, 0, 2]);
    for q in 0..4 {
        let mut sides = [1, 3].map(|i| (pixel(&both, 2, i, q)[3], pixel(&both, 3, i, q)[0]));
        sides.sort_unstable();
        assert_eq!(sides, [(65, 128), (192, 255)]);
    }
}

fn card_view(eye: V3, target: V3) -> CaptureView {
    CaptureView {
        camera: crate::scene::Camera::new(eye, target, 30.),
        size: [32, 32],
    }
}

#[test]
fn rejects_empty_nonfinite_and_excessive_views_before_rasterisation() {
    let level = Level::new(VOID, 0);
    let valid = card_view(Z, ZERO);
    let mut invalid = valid;
    invalid.camera.yaw = f32::NAN;
    let check = |views: &[CaptureView], msg| {
        assert_eq!(
            cook_coverage(&level, &[], config([1; 3]), false, 1, views).unwrap_err(),
            msg
        );
    };
    check(&[], "Provide one to sixteen coverage cameras");
    check(&[valid; 17], "Provide one to sixteen coverage cameras");
    check(&[invalid], "Invalid surface coverage camera");
    check(
        &[CaptureView {
            size: [0, 1],
            ..valid
        }],
        "Invalid surface coverage camera",
    );
    check(
        &[CaptureView {
            size: [1024, 1024],
            ..valid
        }; 3],
        "Too many projected coverage samples",
    );
}

#[test]
fn a_single_extra_follows_projected_importance_not_instance_order() {
    let mut level = Level::new(VOID, 0);
    for x in [0., 4.] {
        for a in [
            panel(&mut level, X * x + Z * 0.75, X, Y, 0.),
            panel(&mut level, X * x + Z * 0.25, Y, X, 0.),
        ] {
            level.scene.spawn(a).unwrap();
        }
    }
    let views = [0.5, 4.5].map(|x| card_view(v(x, 0.5, -1.), v(x, 0.5, 0.25)));
    let cfg = config([5, 1, 1]);
    let cook = |views: &[CaptureView], n| cook_coverage(&level, &[], cfg, true, n, views).unwrap();
    let baseline = cook_layered(&level, &[], cfg, true, 0).unwrap();
    assert_eq!(cook(&views, 0).0, baseline);
    for i in [0, 1] {
        let (data, stats) = cook(&[views[i]], 1);
        assert_eq!(stats.objects, 4);
        assert_eq!(stats.material_views, 4);
        assert_eq!(stats.candidates, 2);
        assert_eq!(stats.thin, 1);
        assert_eq!(stats.projected, 1);
        assert!(stats.improved > 800);
        assert_eq!(word(&data, 40), 1);
        assert_eq!(pixel(&data, 1, 2, 0), [4 * i as u8, 0, 0, 2]);
        assert_eq!(cook(&[views[i]], 1).0, data);
    }
    let (data, stats) = cook(&views, 2);
    assert_eq!(stats.projected, 2);
    assert_eq!(word(&data, 40), 2);
}

#[test]
fn parallel_light_requires_visibility_and_does_not_bleed_through_the_substrate() {
    let mut level = Level::new(VOID, 0);
    let mut light = panel(&mut level, Z * 0.25, X, Y, 0.);
    light.mat.glow = 16.;
    let wall = panel(&mut level, Z * 0.75, X, Y, 0.);
    level.scene.spawn(light).unwrap();
    level.scene.spawn(wall).unwrap();
    let target = v(0.5, 0.5, 0.25);
    let cook = |eye| {
        cook_coverage(
            &level,
            &[],
            config([1; 3]),
            false,
            1,
            &[card_view(eye, target)],
        )
        .unwrap()
    };
    let (front, hidden) = cook(v(0.5, 0.5, 1.5));
    assert_eq!(hidden.visible_samples, 1024);
    assert_eq!(hidden.parallel, 0);
    assert_eq!(hidden.emissive_views, 1);
    assert_eq!(word(&front, 40), 0);
    for q in 0..4 {
        assert_eq!(pixel(&front, 4, 0, q), [0; 4]);
    }
    let (side, exposed) = cook(v(2.5, 0.5, 1.5));
    assert_eq!(exposed.parallel, 1);
    assert_eq!(exposed.emissive, 1);
    assert_eq!(word(&side, 40), 1);
    for q in 0..4 {
        assert_eq!(pixel(&side, 4, 0, q), [0; 4]);
        assert!(pixel(&side, 4, 1, q)[0] > 0);
    }
}

#[test]
fn one_mesh_preserves_distinct_material_views_and_clips_at_the_eye() {
    let mut level = Level::new(VOID, 0);
    let mut mesh = Mesh::default();
    let p = Z * 0.5;
    mesh.panel([p, p + X, p + X + Y, p + Y], Paint(ONE, 0.));
    mesh.panel(
        [p + X, p + X * 2., p + X * 2. + Y, p + X + Y],
        Paint(ONE, 1.),
    );
    let p = X * 0.52;
    mesh.panel([p, p + Y, p + Y + Z, p + Z], Paint(ONE, 1.));
    let actor = Actor::new(level.register(mesh).unwrap(), ZERO);
    level.scene.spawn(actor).unwrap();
    let views = [card_view(v(0.7, 0.5, 0.86), v(0.5, 0.5, 0.25))];
    let (_, stats) = cook_coverage(&level, &[], config([2, 1, 1]), false, 1, &views).unwrap();
    assert_eq!(stats.material_views, 3);
    assert_eq!(stats.objects, 1);
    assert_eq!(stats.multi_view_objects, 1);
    assert!(stats.visible_samples > 0 && stats.visible_samples <= 1024);
}
