use super::*;
use crate::math::{ONE, X, Y, Z, ZERO};

fn glb(metadata: &str, data: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
    let mut append = |tag: &[u8; 4], body: &[u8], pad| {
        let size = body.len().next_multiple_of(4);
        bytes.extend((size as u32).to_le_bytes());
        bytes.extend(tag);
        bytes.extend(body);
        bytes.resize(bytes.len() + size - body.len(), pad);
    };
    append(b"JSON", metadata.as_bytes(), b' ');
    if let Some(data) = data {
        append(b"BIN\0", data, 0);
    }
    let size = bytes.len() as u32;
    bytes[8..12].copy_from_slice(&size.to_le_bytes());
    bytes
}

const TRIANGLE: &str = r#"{
    "asset":{"version":"2.0"},
    "buffers":[{"byteLength":36}],
    "bufferViews":[{"buffer":0,"byteLength":36}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],
    "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]
}"#;

fn points(verts: &[V3]) -> Vec<u8> {
    verts
        .iter()
        .flat_map(|p| p.array())
        .flat_map(f32::to_le_bytes)
        .collect()
}

fn triangle(metadata: &str) -> Load<Mesh> {
    from_glb(&glb(metadata, Some(&points(&[ZERO, X, Y]))))
}

fn near(a: V3, b: V3) {
    assert!((a - b).len() < 1e-5, "{a:?} != {b:?}");
}

#[test]
fn glb_bakes_scene_transforms_and_interleaved_attributes() {
    // One padded stream, then a second buffer view with its own leading bytes.
    let mut data = vec![0; 4];
    for (p, uv) in [(ZERO, [0u16, 0]), (X + Z, [65535, 0]), (Y, [0, 32768])] {
        data.extend([0; 4]);
        data.extend(points(&[p, (Z - X).norm()]));
        data.extend(uv.into_iter().flat_map(u16::to_le_bytes));
        data.extend([255, 128, 64, 0]);
    }
    data.extend([0xffff, 0, 1, 2u16].into_iter().flat_map(u16::to_le_bytes));
    let json = r#"{
        "asset":{"version":"2.0"}, "scene":1, "scenes":[{"nodes":[2]},{"nodes":[0]}],
        "nodes":[
            {"translation":[2,3,4],"rotation":[0,0,0.70710678,0.70710678],"children":[1]},
            {"matrix":[-2,0,0,0, 0,3,0,0, 0,0,1,0, 1,0,0,1],"mesh":0},
            {"mesh":0}
        ],
        "buffers":[{"byteLength":120}],
        "bufferViews":[
            {"buffer":0,"byteOffset":4,"byteLength":108,"byteStride":36},
            {"buffer":0,"byteOffset":112,"byteLength":8}
        ],
        "accessors":[
            {"bufferView":0,"byteOffset":4,"count":3,"componentType":5126,"type":"VEC3"},
            {"bufferView":0,"byteOffset":16,"count":3,"componentType":5126,"type":"VEC3"},
            {"bufferView":0,"byteOffset":28,"count":3,"componentType":5123,"type":"VEC2","normalized":true},
            {"bufferView":0,"byteOffset":32,"count":3,"componentType":5121,"type":"VEC4","normalized":true},
            {"bufferView":1,"byteOffset":2,"count":3,"componentType":5123,"type":"SCALAR"}
        ],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.25,1,0.5,0]}}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2,"COLOR_0":3},
            "indices":4,"material":0}]}]
    }"#;
    let mesh = from_glb(&glb(json, Some(&data))).unwrap();
    assert_eq!(mesh.indices, [0, 2, 1]);
    let vs = &mesh.verts;
    near(vs[0].p, v(2., 4., 4.));
    near(vs[1].p, v(2., 2., 5.));
    near(vs[2].p, v(-1., 4., 4.));
    near(vs[0].n, v(0., 0.5, 1.).norm());
    near(vs[0].n, (vs[2].p - vs[0].p).cross(vs[1].p - vs[0].p).norm());
    near(vs[0].tint, v(0.25, 128. / 255., 32. / 255.));
    assert_eq!(vs[1].uv, [1., 0.]);
    assert_eq!(vs[2].uv, [0., 32768. / 65535.]);
    assert!(vs.iter().all(|v| v.style == 0.));
}

#[test]
fn glb_flattens_instances_meshes_and_primitives_in_order() {
    let json = TRIANGLE.replace(
        r#""meshes":["#,
        r#"
        "nodes":[{"translation":[1,0,0],"children":[1,2]},{"mesh":0},
                 {"mesh":1,"translation":[0,2,0]},{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}},{"attributes":{"POSITION":0}}]},"#,
    );
    let mesh = triangle(&json).unwrap();
    assert_eq!(mesh.indices, (0..15).collect::<Vec<_>>());
    assert_eq!(mesh.verts[0].p, X);
    assert_eq!(mesh.verts[3].p, X);
    assert_eq!(mesh.verts[6].p, X + Y * 2.);
    assert_eq!(mesh.verts[9].p, ZERO);
    assert_eq!(mesh.verts[12].p, ZERO);
    assert!(mesh.verts.iter().all(|v| v.n == Z && v.tint == ONE));
}

#[test]
fn glb_walks_deep_hierarchies_without_recursion() {
    let mut nodes = String::new();
    for next in 1..=4096 {
        nodes.push_str(&format!(
            r#"{{"translation":[0,1,0],"children":[{next}]}}, "#
        ));
    }
    let graph = format!(r#""nodes":[{nodes}{{"mesh":0}}],"meshes""#);
    let mesh = triangle(&TRIANGLE.replace(r#""meshes""#, &graph)).unwrap();
    assert_eq!(mesh.verts[0].p, Y * 4096.);
    assert_eq!(mesh.indices.len(), 3);
}

#[test]
fn glb_flat_normals_respect_strip_and_fan_winding() {
    for (mode, verts) in [(5, [ZERO, X, Y, X + Y]), (6, [ZERO, X, X + Y, Y])] {
        let json = TRIANGLE
            .replace("36", "48")
            .replace(r#""count":3"#, r#""count":4"#)
            .replace(r#""attributes""#, &format!(r#""mode":{mode},"attributes""#));
        let mesh = from_glb(&glb(&json, Some(&points(&verts)))).unwrap();
        assert_eq!(mesh.indices.len(), 6);
        assert!(mesh.verts.iter().all(|v| v.n == Z));
    }
}

#[test]
fn glb_decodes_all_unsigned_index_widths_and_rejects_bad_indices() {
    for (kind, width) in [(5121, 1usize), (5123, 2), (5125, 4)] {
        let n = 3 * width;
        let json = TRIANGLE
            .replacen("36",&(36+n).to_string(),1)
            .replace(r#""bufferViews":["#,&format!(r#""bufferViews":[{{"buffer":0,"byteOffset":36,"byteLength":{n}}},"#))
            .replace(r#""accessors":[{"bufferView":0"#,&format!(r#""accessors":[{{"bufferView":0,"componentType":{kind},"type":"SCALAR","count":3}},{{"bufferView":1"#))
            .replace(r#""attributes":{"POSITION":0}"#,r#""indices":0,"attributes":{"POSITION":1}"#);
        let mut data = points(&[ZERO, X, Y]);
        for i in [1u32, 2, 0] {
            data.extend(&i.to_le_bytes()[..width]);
        }
        let mesh = from_glb(&glb(&json, Some(&data))).unwrap();
        assert_eq!(mesh.verts[0].p, X);
        data[36] = 3;
        assert!(from_glb(&glb(&json, Some(&data))).is_err());
    }
}

#[test]
fn glb_rejects_truncation_missing_data_and_non_finite_attributes() {
    let mut data = points(&[ZERO, X, Y]);
    let bytes = glb(TRIANGLE, Some(&data));
    for size in 0..bytes.len() {
        assert!(from_glb(&bytes[..size]).is_err());
    }
    assert!(from_glb(&glb(TRIANGLE, None)).is_err());
    assert!(from_glb(&glb(TRIANGLE, Some(&data[..32]))).is_err());
    data[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(from_glb(&glb(TRIANGLE, Some(&data))).is_err());
    let mut broken = bytes;
    broken[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(from_glb(&broken).is_err());
}

#[test]
fn glb_rejects_unsupported_or_malformed_data() {
    for (key, replacement) in [
        (r#""buffers""#, r#""unused""#),
        (
            r#""byteLength":36"#,
            r#""byteLength":36,"uri":"outside.bin""#,
        ),
        (r#""buffer":0"#, r#""buffer":1"#),
        (r#""buffer":0"#, r#""buffer":0,"byteStride":8"#),
        (
            r#""bufferView":0"#,
            r#""bufferView":0,"byteOffset":4294967295"#,
        ),
        (r#""count":3"#, r#""count":0"#),
        (r#""count":3"#, r#""count":4294967295"#),
        (r#""count":3"#, r#""count":3,"sparse":{}"#),
        (r#""POSITION":0"#, r#""POSITION":2"#),
        (
            r#""attributes""#,
            r#""extensions":{"KHR_draco_mesh_compression":{}},"attributes""#,
        ),
        (
            r#""meshes""#,
            r#""extensionsRequired":["EXT_meshopt_compression"],"meshes""#,
        ),
        (
            r#""meshes""#,
            r#""nodes":[{"mesh":0,"scale":[1,0,1]}],"meshes""#,
        ),
        (r#""meshes""#, r#""nodes":[{"children":[0]}],"meshes""#),
        (
            r#""meshes""#,
            r#""scenes":[{"nodes":[0]}],"nodes":[{"children":[0]}],"meshes""#,
        ),
        (r#""meshes""#, r#""nodes":[{"mesh":0,"skin":0}],"meshes""#),
    ] {
        let changed = TRIANGLE.replacen(key, replacement, 1);
        assert_ne!(TRIANGLE, changed);
        assert!(triangle(&changed).is_err(), "{replacement}");
    }
}

#[test]
fn json_validates_escapes_numbers_and_nesting() {
    let value =
        json::parse(br#"{"name":"\uD83C\uDF0D","values":[true,false,null,-1.7e+2]}"#).unwrap();
    assert_eq!(value.required("name").unwrap().text().unwrap(), "🌍");
    for invalid in [
        r#"{"a":1,"a":2}"#,
        r#""\ud800""#,
        r#""\udc00""#,
        "false true",
        "[1,]",
        "01",
        "3.",
        "-e2",
        "2e-",
        "1e9999",
    ] {
        assert!(json::parse(invalid.as_bytes()).is_err(), "{invalid}");
    }
    assert!(json::parse(&[0xff]).is_err());
    assert!(json::parse(&[b'['; 80]).is_err());
}

#[test]
fn obj_relative_indices_and_separate_uv_streams_preserve_seams() {
    let mesh = from_obj(
        "\u{feff}v 0 0 0 1 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n\
        vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 4\n\
        f -4/-4/-1 -3/-3/-1 -2/-2/-1 # first\nf 1/2/1 3/3/1 4/4/1",
    )
    .unwrap();
    assert_eq!(mesh.indices, [0, 1, 2, 3, 2, 4]);
    assert_eq!(mesh.verts[3].uv, [1., 0.]);
    assert_eq!(mesh.verts[3].p, mesh.verts[0].p);
    assert_eq!(mesh.verts[0].tint, X);
    assert!(mesh.verts.iter().all(|v| v.n == Z && v.style == 0.));
}

#[test]
fn obj_triangulates_concave_faces_in_both_directions() {
    let outline = "v 3 0 0\nv 3 1 0\nv 1 1 0\nv 1 3 0\nv 0 3 0\nv 0 0 0\n";
    for (face, n) in [("f 1 2 3 4 5 6", Z), ("f 6 5 4 3 2 1", -Z)] {
        let mesh = from_obj(&format!("{outline}{face}")).unwrap();
        assert_eq!(mesh.indices.len(), 12);
        assert!(mesh.verts.iter().all(|v| v.n == n));
        let p = |i: u32| mesh.verts[i as usize].p;
        let mut area = 0.;
        for t in mesh.indices.as_chunks::<3>().0 {
            let cross = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
            assert!(cross.dot(n) > 0.);
            area += cross.len() * 0.5;
        }
        assert_eq!(area, 5.);
    }
}

#[test]
fn obj_handles_untextured_normals_and_reports_bad_lines() {
    let base = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 -2\n";
    let mesh = from_obj(&format!("{base}f 1//1 2//1 3//1")).unwrap();
    assert!(mesh.verts.iter().all(|v| v.n == -Z));
    for bad in [
        "f 1 2",
        "f 0 1 2",
        "f -4 1 2",
        "f 1//2 2 3",
        "f 1/ 2 3",
        "f 1 1 1",
        "v NaN 0 1",
        "vn 0 0 0",
    ] {
        let err = from_obj(&format!("{base}{bad}")).err().unwrap();
        assert!(err.contains("line 5"), "{err}");
    }
    assert!(from_obj(base).is_err());
}
