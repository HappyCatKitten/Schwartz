//! Imported materials use UV0 for light transport. These tests run without
//! a graphics context and exercise the same atlas consumed by the GPU.
#![cfg(feature = "radiance")]

use schwartz::{
    gpu::Frame,
    math::{v, ONE, X, Y},
    radiance::Field,
    scene::{kind, Actor, Scene},
    terrain::VOID,
};

fn dark() -> Frame {
    Frame {
        sun: Y.with(0.),
        sunlight: ONE.with(0.),
        options: [3., 0., 0., 0.],
        ..Frame::default()
    }
}

#[test]
fn anchor_is_exact_stationary_and_transactional() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = dark();
    let mut src = Actor::new(kind::BOX, v(-2., 2., 0.));
    src.mat.glow = 3.;
    src.size = v(0.25, 4., 8.);
    let center = v(-1.25, 2.25, 0.75);
    let draw = |f: &mut Field, frame: &mut Frame| {
        f.ground(&scene.ground, schwartz::math::V3::from(&frame.eye));
        f.update(&[src], &[], &[], frame);
    };
    field.configure(Some(center), 0.5, &[]).unwrap();
    draw(&mut field, &mut frame);
    assert_eq!(frame.radiance, (center - v(12., 6., 12.)).with(2.));
    assert!(field.stats.rays > 0 && field.stats.active > 0);
    assert!(field.upload().is_some());
    let saved = field.sample(v(0., 2., 0.), -X).bounce;
    assert!(saved.len2() > 0.);
    for invalid in [0., f32::NAN, f32::INFINITY, 0.12, 4.1] {
        assert!(field.configure(None, invalid, &[]).is_err());
    }
    assert!(field.configure(Some(v(0., f32::NAN, 0.)), 1., &[]).is_err());
    assert!(field.configure(None, 1., &[255; 8]).is_err());
    for x in [-998., 0., 26., 5.5] {
        frame.eye = v(x, 5., 24.).with(x);
        draw(&mut field, &mut frame);
        assert!(field.upload().is_none());
        assert_eq!(field.stats.updates, 1);
        assert_eq!(field.stats.rasterizations, 1);
        assert_eq!(field.stats.rays, 0);
        assert_eq!(field.sample(v(0., 2., 0.), -X).bounce, saved);
    }
    field.configure(None, 0.5, &[]).unwrap();
    draw(&mut field, &mut frame);
    assert_eq!(field.sample(v(0., 2., 0.), -X).confidence, 0.);
}

#[cfg(feature = "surfaces")]
mod mapped {
    use super::*;
    use schwartz::{
        math::{Z, ZERO},
        mesh::{Mesh, Vertex},
    };

    const WHITE: [u8; 8] = [255, 255, 255, 0, 0, 0, 0, 255];
    const RED: [u8; 8] = [0, 0, 0, 0, 255, 0, 0, 255];
    const BLUE: [u8; 8] = [0, 0, 0, 0, 0, 0, 255, 255];

    fn material(gain: f32, left: [u8; 8], right: [u8; 8]) -> Vec<u8> {
        let mut table = Vec::new();
        table.extend(2u32.to_le_bytes());
        table.extend(1u32.to_le_bytes());
        for v in [1., 1., gain, 0.5, 1., 1., 1., 1.] {
            table.extend(v.to_le_bytes());
        }
        for texel in [left, right, left, right] {
            table.extend(texel);
        }
        table
    }

    fn panel() -> (Field, Actor) {
        let scene = Scene::blank(VOID, 0);
        let mut field = Field::new(&scene);
        let mut mesh = Mesh::default();
        for [u, w] in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            mesh.verts.push(Vertex {
                p: v(0., w * 6. - 3., u * 10. - 5.),
                n: X,
                uv: [u, w],
                // Deliberately non-colour data. This channel stores
                // lightmap UVs and tangent handedness in imported meshes.
                tint: v(0., 1., -5.),
                style: 32.,
            });
        }
        // Both faces need winding correction, which must keep UVs paired.
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        field.custom(kind::CUSTOM, &mesh);
        let mut actor = Actor::new(kind::CUSTOM, v(-2., 0., 0.));
        actor.mat.color = ONE;
        (field, actor)
    }

    #[test]
    fn one_quad_can_light_opposite_ends_in_different_colours() {
        let (mut field, a) = panel();
        let mut frame = dark();
        let m = material(2., RED, BLUE);
        field.configure(Some(ZERO), 0.5, &m).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        let left = field.sample(-Z * 2.5, -X).bounce;
        let right = field.sample(Z * 2.5, -X).bounce;
        assert!(
            left.x > 0.1 && left.x > 3. * left.z && left.y == 0.,
            "{left:?}"
        );
        assert!(
            right.z > 0.1 && right.z > 3. * right.x && right.y == 0.,
            "{right:?}"
        );
        field.configure(Some(ZERO), 0.5, &m).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        assert!(!field.stats.updated);
        let b = material(1., BLUE, RED);
        field.configure(Some(ZERO), 0.5, &b).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        assert!(field.stats.updated && field.stats.rays == 0);
        let edited = field.sample(-Z * 2.5, -X).bounce;
        assert!((edited.z - left.x * 0.5).abs() < 0.0001);
        // Negative UV scale wraps, flipping the left/right emissive texels.
        let mut flip = b.clone();
        flip[8..12].copy_from_slice(&(-1f32).to_le_bytes());
        field.configure(Some(ZERO), 0.5, &flip).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        assert!((field.sample(-Z * 2.5, -X).bounce.x - edited.z).abs() < 0.0001);
    }

    #[test]
    fn diffuse_follows_tint_metal_and_coverage() {
        let (mut field, mut a) = panel();
        a.mat.color = X;
        let mut frame = dark();
        frame.sun = X.with(5.);
        let white = material(0., WHITE, WHITE);
        field.configure(Some(ZERO), 0.5, &white).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        let sampled = field.sample(ZERO, -X).bounce;
        assert!(
            sampled.x > 0.1 && sampled.y == 0. && sampled.z == 0.,
            "{sampled:?}"
        );
        let mut metal = WHITE;
        metal[3] = 255;
        let m = material(0., metal, metal);
        field.configure(Some(ZERO), 0.5, &m).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        assert_eq!(field.sample(ZERO, -X).bounce, ZERO);
        assert!(field.stats.occupied > 0);
        field
            .configure(Some(ZERO), 0.5, &material(0., [0; 8], [0; 8]))
            .unwrap();
        field.update(&[a], &[], &[], &mut frame);
        assert_eq!(field.stats.occupied, 0);
        assert_eq!(frame.radiance[3], 0.);
    }

    #[test]
    fn malformed_table_cannot_clear_a_live_map() {
        let (mut field, a) = panel();
        let mut frame = dark();
        let table = material(2., BLUE, BLUE);
        field.configure(Some(ZERO), 0.5, &table).unwrap();
        field.update(&[a], &[], &[], &mut frame);
        let hit = field.sample(ZERO, -X).bounce;
        assert!(hit.z > 0.1);
        for (i, bad) in [
            (0, 3u32),
            (4, 1025),
            (8, f32::NAN.to_bits()),
            (16, (-1f32).to_bits()),
            (20, 1.1f32.to_bits()),
            (36, f32::INFINITY.to_bits()),
        ] {
            let mut data = table.clone();
            data[i..i + 4].copy_from_slice(&bad.to_le_bytes());
            assert!(field.configure(None, 1., &data).is_err());
        }
        for len in 1..table.len() {
            assert!(field.configure(None, 1., &table[..len]).is_err());
        }
        field.update(&[a], &[], &[], &mut frame);
        assert_eq!(hit, field.sample(ZERO, -X).bounce);
        assert!(!field.stats.updated);
    }
}
