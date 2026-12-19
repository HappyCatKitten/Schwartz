use super::*;
use crate::{
    animation::Playback,
    math::{v, ONE, X, Y, Z, ZERO},
};

fn glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut bytes = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
    for (tag, body, pad) in [(*b"JSON", json.as_bytes(), b' '), (*b"BIN\0", bin, 0)] {
        let n = body.len().next_multiple_of(4);
        bytes.extend((n as u32).to_le_bytes());
        bytes.extend(tag);
        bytes.extend(body);
        bytes.resize(bytes.len() + n - body.len(), pad);
    }
    let n = bytes.len() as u32;
    bytes[8..12].copy_from_slice(&n.to_le_bytes());
    bytes
}

/// One quad with a reversed joint palette and three independent clocks.
/// Position-only input tests per-corner reindexing at a flat shaded seam.
fn fixture() -> (String, Vec<u8>) {
    let mut bin = Vec::new();
    let mut accessors = Vec::new();
    let mut views = Vec::new();
    let mut add = |shape: &str, component: u32, count: u32, values: Vec<u8>, normalized: bool| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let id = views.len();
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
            bin.len(),
            values.len()
        ));
        accessors.push(format!(r#"{{"bufferView":{id},"type":"{shape}","componentType":{component},"count":{count},"normalized":{normalized}}}"#));
        bin.extend(values);
    };
    let floats = |x: &[f32]| x.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>();
    add(
        "VEC3",
        5126,
        4,
        floats(&[2., 1., 0., 3., 1., 0., 2., 2., 0., 3., 2., 0.]),
        false,
    );
    add("SCALAR", 5121, 6, vec![0, 1, 2, 2, 1, 3], false);
    add(
        "VEC4",
        5121,
        4,
        vec![1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0],
        false,
    );
    add(
        "VEC4",
        5121,
        4,
        vec![255, 0, 0, 0, 255, 0, 0, 0, 128, 127, 0, 0, 255, 0, 0, 0],
        true,
    );
    let inverse = |p| M4::trs(p, Quat::IDENTITY, ONE).0;
    add(
        "MAT4",
        5126,
        2,
        floats(&[inverse(-2. * X - Y), inverse(-2. * X)].concat()),
        false,
    );
    add("SCALAR", 5126, 2, floats(&[0., 2.]), false);
    add("VEC3", 5126, 2, floats(&[2., 0., 0., 4., 0., 0.]), false);
    add("SCALAR", 5126, 2, floats(&[0., 1.]), false);
    add(
        "VEC4",
        5122,
        2,
        [0i16, 0, 0, 32767, 0, 0, 32767, 0]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect(),
        true,
    );
    add("SCALAR", 5126, 2, floats(&[0., 0.5]), false);
    add("VEC3", 5126, 2, floats(&[1., 1., 1., 2., 2., 2.]), false);
    add(
        "VEC3",
        5126,
        6,
        floats(&[
            0., 0., 0., 2., 0., 0., 0., 2., 0., 0., 0., 0., 4., 0., 0., 0., 0., 0.,
        ]),
        false,
    );
    add("VEC3", 5126, 4, floats(&[0., 0., 1.].repeat(4)), false);
    let json=r#"{
        "asset":{"version":"2.0"},"buffers":[{"byteLength":$SIZE}],
        "bufferViews":[$VIEWS],"accessors":[$ACCESSORS],
        "scene":0,"scenes":[{"nodes":[1,2]}],
        "nodes":[{"name":"elbow","translation":[0,1,0]},
                 {"name":"body","mesh":0,"skin":0,"translation":[50,0,0]},
                 {"name":"root","translation":[2,0,0],"children":[0]}],
        "skins":[{"skeleton":2,"joints":[0,2],"inverseBindMatrices":4}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":2,"WEIGHTS_0":3},"indices":1}]}],
        "animations":[{"name":"Lift","samplers":[{"input":5,"output":6},{"input":7,"output":8},
            {"input":9,"output":10,"interpolation":"STEP"}],
            "channels":[{"sampler":0,"target":{"node":2,"path":"translation"}},
                        {"sampler":1,"target":{"node":0,"path":"rotation"}},
                        {"sampler":2,"target":{"node":0,"path":"scale"}}]},
            {"name":"Curve","samplers":[{"input":5,"output":11,"interpolation":"CUBICSPLINE"}],
            "channels":[{"sampler":0,"target":{"node":2,"path":"translation"}}]}]
        }"#.replace("$SIZE",&bin.len().to_string()).replace("$VIEWS",&views.join(",")).replace("$ACCESSORS",&accessors.join(","));
    (json, bin)
}

fn near(a: V3, b: V3) {
    assert!((a - b).len() < 1e-5, "{a:?} versus {b:?}");
}

#[test]
fn reversed_palette_flat_indices_and_independent_channel_interpolation() {
    let (json, bin) = fixture();
    let mut asset = from_animated_glb(&glb(&json, &bin)).unwrap();
    let elbow = asset.find_joint("elbow").unwrap();
    assert_eq!(asset.joint_for_node(0), Some(elbow));
    assert_eq!(asset.rig.parent(elbow), asset.joint_for_node(2));
    assert_eq!(asset.clip_names, ["Lift", "Curve"]);
    assert_eq!(asset.skin.mesh().verts.len(), 6);
    near(asset.skin.mesh().verts[1].p, v(3., 1., 0.));
    let mut pose = asset.rig.pose();
    pose.sample(asset.find_clip("Lift").unwrap(), 0.5).unwrap();
    let mesh = asset.skin.deform(&mut pose).unwrap();
    near(mesh.verts[0].p, v(2.5, 1., 0.));
    near(mesh.verts[1].p, v(2.5, 3., 0.));
    near(
        mesh.verts[2].p,
        v(0.5, 1., 0.).lerp(v(2.5, 2., 0.), 127. / 255.),
    );
    near(mesh.verts[3].p, mesh.verts[2].p);
    near(mesh.verts[4].p, mesh.verts[1].p);
    assert!(mesh.verts.iter().all(|v| v.n == Z));
    pose.sample(&asset.clips[0], 0.25).unwrap();
    near(pose.locals()[elbow].scale, ONE);
    near(pose.locals()[elbow].rotation.rotate(X), (X + Y).norm());
    pose.sample(&asset.clips[0], 1.5).unwrap();
    near(pose.locals()[elbow].rotation.rotate(X), -X);
    let clip = &mut asset.clips[0];
    clip.set_playback(Playback::Loop);
    pose.sample(clip, -0.5).unwrap();
    near(pose.locals()[elbow].rotation.rotate(X), -X);
    pose.sample(&asset.clips[1], 1.).unwrap();
    near(pose.joint_position(elbow).unwrap(), v(3., 1.5, 0.));
}

#[test]
fn explicit_normals_share_vertices_and_missing_inverse_binds_are_identity() {
    let (json, bin) = fixture();
    let json = json
        .replace(r#""POSITION":0"#, r#""POSITION":0,"NORMAL":12"#)
        .replace(r#","inverseBindMatrices":4"#, "");
    let asset = from_animated_glb(&glb(&json, &bin)).unwrap();
    assert_eq!(asset.skin.mesh().verts.len(), 4);
    near(asset.skin.mesh().verts[0].p, v(4., 1., 0.));
    near(asset.skin.mesh().verts[1].p, v(5., 2., 0.));
}

#[test]
fn rigid_attachments_and_different_skin_binds_follow_one_hierarchy() {
    let (json, bin) = fixture();
    let json = json
        .replace(r#""nodes":[1,2]"#, r#""nodes":[1,2,3]"#)
        .replace(r#""name":"elbow""#, r#""name":"elbow","mesh":0"#)
        .replace(
            r#""children":[0]}]"#,
            r#""children":[0]},{"mesh":0,"skin":1}]"#,
        )
        .replace(
            r#""inverseBindMatrices":4}]"#,
            r#""inverseBindMatrices":4},{"joints":[0,2]}]"#,
        );
    let mut asset = from_animated_glb(&glb(&json, &bin)).unwrap();
    let mut pose = asset.rig.pose();
    pose.sample(&asset.clips[0], 0.5).unwrap();
    let mesh = asset.skin.deform(&mut pose).unwrap();
    assert_eq!(mesh.verts.len(), 18);
    near(mesh.verts[1].p, v(2.5, 3., 0.));
    near(mesh.verts[7].p, v(0.5, 7., 0.));
    near(mesh.verts[13].p, mesh.verts[7].p);
}

#[test]
fn rejects_broken_animation_channels_palettes_and_truncation() {
    let (json, bin) = fixture();
    for (before, after) in [
        (r#""joints":[0,2]"#, r#""joints":[0,0]"#),
        (r#""skeleton":2"#, r#""skeleton":0"#),
        (r#""skin":0"#, r#""skin":50"#),
        (r#""JOINTS_0":2"#, r#""JOINTS_0":3"#),
        (r#""WEIGHTS_0":3"#, r#""WEIGHTS_1":3"#),
        (r#""inverseBindMatrices":4"#, r#""inverseBindMatrices":12"#),
        (r#""output":11"#, r#""output":6"#),
        (
            r#""node":2,"path":"translation""#,
            r#""node":65535,"path":"translation""#,
        ),
        (
            r#""node":0,"path":"scale""#,
            r#""node":0,"path":"rotation""#,
        ),
        (r#""input":7"#, r#""input":8"#),
        (r#""interpolation":"STEP""#, r#""interpolation":"BEZIER""#),
        (
            r#""translation":[0,1,0]"#,
            r#""translation":[0,1,0],"children":[2]"#,
        ),
    ] {
        let bad = json.replacen(before, after, 1);
        assert_ne!(bad, json);
        assert!(from_animated_glb(&glb(&bad, &bin)).is_err(), "{bad}");
    }
    for (offset, bytes) in [
        (56, vec![9]),
        (72, vec![0; 4]),
        (88, f32::NAN.to_le_bytes().to_vec()),
        (100, 1f32.to_le_bytes().to_vec()),
        (220, vec![0; 4]),
    ] {
        let mut bad = bin.clone();
        bad[offset..offset + bytes.len()].copy_from_slice(&bytes);
        assert!(
            from_animated_glb(&glb(&json, &bad)).is_err(),
            "accepted malformed byte {offset}"
        );
    }
    let bytes = glb(&json, &bin);
    for size in 0..bytes.len() {
        assert!(from_animated_glb(&bytes[..size]).is_err());
    }
}

#[test]
fn imported_matrix_rotations_include_all_half_turn_branches() {
    for axis in [X, Y, Z, v(1., 2., -3.).norm()] {
        for angle in [0., 0.35, std::f32::consts::PI] {
            let q = Quat::axis(axis, angle);
            let m = M4::trs(ZERO, q, v(0.8, 1.3, 1.));
            let s = format!(r#"{{"matrix":{:?}}}"#, m.0);
            let node = super::super::json::parse(s.as_bytes()).unwrap();
            let tr = trs(&node).unwrap();
            near(tr.rotation.rotate(X), q.rotate(X));
            near(tr.rotation.rotate(Y), q.rotate(Y));
        }
    }
}
