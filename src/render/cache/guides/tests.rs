use super::*;
use crate::render::cache::{decode, HEADER};

// A compact row of independent cards, each with a full projected tile.
fn row(brightness: &[u8], axis: u8, coverage: u8) -> Vec<u8> {
    let n = brightness.len() as u32;
    let mut data = Vec::from(b"SCCARDS1".as_slice());
    for x in [n, 1, 1, n] {
        data.extend_from_slice(&x.to_le_bytes());
    }
    for x in [2f32, 4., 6., 0.25] {
        data.extend_from_slice(&x.to_le_bytes());
    }
    data.resize(HEADER + 4 * (2048 + 512 * 13), 0);
    let meta = HEADER + 4 * 2048;
    let base = meta + 4 * WIDTH;
    let layer = 4 * 4 * WIDTH;
    for (i, &value) in brightness.iter().enumerate() {
        data[HEADER + i * 4] = (i + 1) as u8;
        data[meta + i * 4..meta + i * 4 + 4].copy_from_slice(&[i as u8, 0, 0, axis]);
        for sub in [0, 1, 1024, 1025] {
            let at = base + 4 * (i * 2 + sub);
            data[at + 3] = 128;
            data[at + layer + 2] = coverage;
            data[at + 2 * layer] = value;
        }
    }
    data
}

fn guides(codes: &[u8], axis: u8, coverage: u8) -> [Guide; LIMIT] {
    proposals(&decode(&row(codes, axis, coverage), 2048).unwrap())
}

#[test]
fn clusters_share_a_plane_and_preserve_projected_bounds() {
    let t = guides(&[51, 51, 51, 51], 2, 255);
    let guide = t[0];
    assert_eq!(&guide.center[..3], &[2.5, 4.125, 6.125]);
    assert!((guide.center[3] - 0.25 * (1.6f32.exp2() - 1.)).abs() < 1e-5);
    assert!((guide.shape[0] - 0.513).abs() < 1e-5);
    assert!((guide.shape[1] - 0.138).abs() < 1e-5);
    assert_eq!(guide.shape[2], 2.);
    assert!((4. * guide.shape[0] * guide.shape[1] * guide.shape[3] - 1.).abs() < 1e-5);
    assert_eq!(t[1], Guide::default());
    // X is the plane normal here. Adjacency across that axis does not
    // manufacture an impossible wide emitter spanning parallel walls.
    let separate = guides(&[51, 51, 51, 51], 0, 255);
    assert_eq!(separate.iter().filter(|g| g.center[3] > 0.).count(), 4);
}

#[test]
fn residual_alone_can_define_a_guide() {
    let mut bytes = row(&[0], 2, 255);
    let layer = bytes.len() - WIDTH * 16;
    for (alpha, code) in [(0, 0.), (5, 0.4), (130, 0.1), (255, 0.)] {
        for sub in [0, 1, 1024, 1025] {
            bytes[layer + 4 * sub + 3] = alpha;
        }
        let energy = proposals(&decode(&bytes, 2048).unwrap())[0].center[3];
        let reference = ((code * 8.0f32 / 255.).exp2() - 1.) * 0.25 * 0.25;
        assert!((energy - reference).abs() < 1e-7);
    }
}

#[test]
fn fragmented_and_dark_captures_fall_back_to_cosine() {
    for codes in [&[0; 3][..], &[51, 0, 51, 0].repeat(8)] {
        assert_eq!(guides(codes, 2, 255), [Guide::default(); LIMIT]);
    }
    assert_eq!(guides(&[51; 3], 2, 80), [Guide::default(); LIMIT]);
    assert_eq!(guides(&[51; 3], 2, 0), [Guide::default(); LIMIT]);
}

#[test]
fn keep_the_strongest_components_in_order() {
    let t = guides(
        &[14, 0, 36, 0, 15, 0, 21, 0, 39, 0, 42, 0, 43, 0, 12, 0, 33],
        2,
        255,
    );
    assert!(t.iter().all(|g| g.center[3] > 0.));
    assert!(t
        .windows(2)
        .all(|pair| pair[0].center[3] > pair[1].center[3]));
    assert_eq!(t[0].center[0], 2. + 12.5 * 0.25);
    assert_eq!(t[7].center[0], 2. + 0.5 * 0.25);
}

#[cfg(feature = "layered_cards")]
#[test]
fn adjacent_two_sided_panels_form_two_distinct_guides() {
    // Primary, primary, then corresponding secondary cards. The first
    // pair has a nonzero fourth field byte, which is not a distance.
    let mut bytes = row(&[51; 4], 2, 255);
    bytes[7] = b'2';
    bytes[8] = 2;
    bytes[40] = 2;
    bytes[HEADER + 2] = 128;
    bytes[HEADER + 3] = 1;
    bytes[HEADER + 6] = 128;
    let meta = HEADER + 8192;
    let normal = meta + 4 * WIDTH + WIDTH * 16;
    for i in 0..4 {
        bytes[meta + 4 * i] = (i % 2) as u8;
        let sign = if i < 2 { 128 } else { 255 };
        for q in [0, 1, 1024, 1025] {
            let at = normal + 4 * (i * 2 + q);
            bytes[at..at + 2].copy_from_slice(&[sign, sign]);
        }
    }
    let guides = proposals(&decode(&bytes, 2048).unwrap());
    assert_eq!(guides[0].center[0], 2.25);
    assert_eq!(guides[0], guides[1]);
    assert_eq!(guides[2], Guide::default());
}
