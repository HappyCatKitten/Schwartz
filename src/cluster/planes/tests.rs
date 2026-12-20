use super::*;
use crate::{
    cluster::{build, build_compact, build_graph, repack_pages, BuildOptions, Catalog},
    math::{v, V3, ZERO},
    mesh::BASE,
};

#[test]
fn integer_fields_keep_wraparound_low_bits_and_signed_zero() {
    for shift in 0..32 {
        let mut seed = 0x5bad_f00d_u32;
        let words = (0..257)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed << shift) ^ 0xbeef
            })
            .collect::<Vec<_>>();
        let mut block = vec![0; FIELD_HEADER];
        field(&mut block, 11, words.iter().copied());
        let mut decoded = vec![[u32::MAX; FIELDS]; words.len()];
        let mut input = &block[FIELD_HEADER..];
        read_field(&block, &mut input, 11, &mut decoded).unwrap();
        assert!(input.is_empty());
        assert!(decoded.iter().map(|x| x[11]).eq(words));
    }
}

#[test]
fn normals_are_predicted_only_when_exactly_recoverable() {
    let mut records = Vec::new();
    for x in -127..=127 {
        let q = v(x as f32, 113., -32.)
            .norm()
            .array()
            .map(|x| (x * 127.).round() as i8);
        let mut raw = [0; FIELDS];
        raw[3..6].copy_from_slice(&predict(q));
        // Perturb the positive and negative components by one bit.
        raw[4] += 1;
        raw[5] -= 1;
        records.push(raw);
    }
    for n in [[-0., 1., 0.], [0.125, -7., 3.], [0.; 3]] {
        let mut raw = [0; FIELDS];
        raw[3..6].copy_from_slice(&n.map(f32::to_bits));
        records.push(raw);
    }
    let encoded = normals(&records);
    assert!(encoded.len() < 5 * records.len());
    let mut input = encoded.as_slice();
    let mut restored = vec![[0; FIELDS]; records.len()];
    read_normals(&mut input, &mut restored).unwrap();
    assert!(input.is_empty());
    assert_eq!(restored, records);
    assert!(read_normals(&mut &encoded[..encoded.len() - 1], &mut restored).is_err());
}

#[test]
fn seams_streams_and_corrupt_codes() {
    let mut m = Mesh::default();
    for q in [
        [127, 0, 0],
        [0, -127, 0],
        [0, 0, 127],
        [-127, 0, 0],
        [0, 127, 0],
        [0, 0, -127],
    ] {
        let n = V3::from(&predict(q).map(f32::from_bits));
        m.vertex(ZERO, n, [0., 0.], BASE);
    }
    m.indices = vec![0, 1, 2, 3, 4, 5, 0, 2, 1];
    let bytes = encode(&m).unwrap();
    assert_eq!(bytes[4], SHARED_POSITIONS | NORMAL_PREDICTOR);
    let load = |s: &[u8]| decode(s, &mut [[0; FIELDS]; 6], 3);
    assert_eq!(load(&bytes).unwrap(), m.indices);
    for end in 0..bytes.len() {
        assert!(load(&bytes[..end]).is_err());
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(load(&longer).is_err());

    // Call the stream decoder directly, beyond the archive CRC check.
    let normals = FIELD_HEADER + 6;
    let indices = normals + 4 * 6;
    for (offset, code) in [
        (4, 8),
        (5, 1),
        (8 + 4, 32),
        (8 + 5, 5),
        (8 + 6 * 3, 1),
        (95, 1),
        (FIELD_HEADER, 1),
        (FIELD_HEADER + 2, 3),
        (normals, 128),
        (normals + 18, 3),
        (normals + 18, 64),
        (normals + 18, ESCAPE),
        (indices, 1),
        (indices + 6, 0),
        (indices + 6, 7),
    ] {
        let mut bad = bytes.clone();
        bad[offset] = code;
        assert!(load(&bad).is_err(), "accepted {code} at {offset}");
    }
    m.indices.swap(0, 1);
    assert!(encode(&m).is_none());
    for x in [0, 1, 127, 128, 255, 16_383, 16_384, 196_608] {
        let mut raw = Vec::new();
        write_distance(&mut raw, x);
        assert_eq!(distance(&mut raw.as_slice()).unwrap(), x);
    }
    for bad in [&[128, 0][..], &[128], &[128, 128, 128, 1], &[255, 255, 0]] {
        assert!(distance(&mut &bad[..]).is_err());
    }
}

fn compare(raw: &[u8]) {
    let packed = repack_pages(raw).unwrap();
    assert!(packed.len() < raw.len());
    assert!(repack_pages(raw).unwrap() == packed);
    assert!(repack_pages(&packed).unwrap() == packed);
    let a = Catalog::parse(raw).unwrap();
    let prefix = Catalog::prefix_len(&packed).unwrap();
    let b = Catalog::parse(&packed[..prefix]).unwrap();
    assert_eq!(a.nodes.len(), b.nodes.len());
    for (i, node) in b.nodes.iter().enumerate().rev() {
        let before = a.mesh(i as u32, raw).unwrap();
        let after = b.decode(i as u32, &packed[node.range()]).unwrap();
        assert_eq!(before.indices, after.indices);
        assert!(before
            .verts
            .iter()
            .map(components)
            .eq(after.verts.iter().map(components)));
    }
    assert!(repack_pages(&packed[..packed.len() - 1]).is_err());
    let mut corrupt = packed;
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(repack_pages(&corrupt).is_err());
}

#[test]
fn archives_repack_without_loss_or_cross_page_dependencies() {
    let mut m = Mesh::default();
    m.torus(ZERO, 2., 0.38, 48, 20, BASE);
    for (i, vertex) in m.verts.iter_mut().enumerate() {
        let q = vertex.n.array().map(|x| (x * 127.).round() as i8);
        vertex.n = V3::from(&predict(q).map(f32::from_bits));
        vertex.style = (32 + i % 4) as f32;
        vertex.tint = v(0., -0., (i as f32).sin());
    }
    let mut seam = m.verts[0];
    seam.uv[0] = -0.;
    let id = m.verts.len() as u32;
    m.verts.push(seam);
    m.tri(id, 1, 2);
    compare(&build(&m).unwrap());
    let opts = BuildOptions {
        leaf_triangles: 128,
        weld: true,
    };
    compare(&build_graph(&m, opts).unwrap());
    let compact = build_compact(&m, opts).unwrap();
    assert!(repack_pages(&compact).unwrap() == compact);
}
