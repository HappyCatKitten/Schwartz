use super::*;
use crate::math::{v, ZERO};
use std::mem::{offset_of, size_of};

fn image() -> Vec<u8> {
    let mut bytes = Vec::from(b"SCCARDS1".as_slice());
    for x in [2u32, 1, 1, 1] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    for x in [-1f32, 0., 0., 0.5] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    bytes.resize(HEADER + 4 * (2048 + 512 * 13), 0);
    bytes[HEADER] = 1;
    bytes[HEADER + 7] = 8;
    bytes[HEADER + 4 * 2048 + 3] = 2;
    bytes[HEADER + 4 * (2048 + 512) + 3] = 127;
    bytes[HEADER + 4 * (2048 + 512 + 2048) + 2] = 255;
    bytes
}
#[test]
fn planes_and_uniforms_are_disjoint_and_aligned() {
    let mut input = vec![42];
    input.extend(image());
    let f = decode(&input[1..], 2048).unwrap();
    assert_eq!(f.stats.cells, [2, 1, 1]);
    assert_eq!(f.stats.cards, 1);
    assert_eq!(f.stats.pitch, 0.5);
    assert_eq!(f.uniforms.origin, [-1., 0., 0., 2.]);
    assert_eq!(f.uniforms.shape, [2., 1., 1., 1.]);
    assert_eq!(f.stats.static_bytes as usize + HEADER, input.len() - 1);
    assert_eq!(f.planes[0].width, 2048);
    assert_eq!(f.planes[1].data[3], 2);
    assert_eq!(f.planes[2].data[3], 127);
    assert_eq!(f.planes[3].data[2], 255);
    assert_eq!(f.planes[4].height, 2);
    assert_eq!(offset_of!(Frame, cards) % 16, 0);
    assert_eq!(
        size_of::<Uniforms>(),
        80 + 16 * usize::from(cfg!(feature = "radiosity"))
            + 16 * usize::from(cfg!(feature = "adaptive_probes"))
    );
}

#[test]
fn rejects_broken_bounds_ids_and_duplicate_ownership() {
    let valid = image();
    for at in [0, 1, 8, 36, 64, valid.len() - 1] {
        assert!(decode(&valid[..at], 8192).is_err());
    }
    assert!(decode(&valid, 1024).is_err());
    for (offset, invalid) in [
        (0, 91),
        (8, 0),
        (12, 257),
        (16, u32::MAX),
        (20, 2),
        (24, f32::NAN.to_bits()),
        (36, f32::INFINITY.to_bits()),
        (40, 1),
        (HEADER, 2),
        (HEADER + 4, 1),
        (HEADER + 4, 0),
        (HEADER + 8192, 1),
        (HEADER + 8192, 3 << 24),
    ] {
        let mut bytes = valid.clone();
        bytes[offset..offset + 4].copy_from_slice(&invalid.to_le_bytes());
        assert!(decode(&bytes, 8192).is_err(), "offset {offset}");
    }
}
#[test]
fn moved_light_dirties_both_rooms_but_reordering_is_free() {
    let mut a = Lighting {
        count: 3,
        ..Lighting::default()
    };
    a.lamps[0].pos_radius = [1., 2., 3., 1.];
    a.lamps[1].pos_radius = [20., 0., 0., 5.];
    a.lamps[2] = a.lamps[0];
    let mut b = Lighting {
        count: 3,
        lamps: a.lamps,
        ..Lighting::default()
    };
    b.lamps.swap(1, 2);
    assert_eq!(b.changed(Some(&a)), None);
    b.lamps[1].pos_radius = [-3., 3., 8., 2.];
    assert_eq!(b.changed(Some(&a)), Some((v(-5., 1., 2.), v(2., 5., 10.))));
    b.count = 2;
    assert_eq!(
        b.changed(Some(&a)),
        Some((v(-5., -5., -5.), v(25., 5., 10.)))
    );
    b.sun.direction[3] = 3.;
    assert_eq!(b.changed(Some(&a)), Some((ONE * -2e6, ONE * 2e6)));
}
#[test]
fn duplicate_lights_are_counted() {
    let a = Lighting {
        count: 2,
        ..Lighting::default()
    };
    let b = Lighting {
        count: 1,
        ..Lighting::default()
    };
    assert_eq!(a.changed(Some(&b)), Some((ZERO, ZERO)));
    assert_eq!(b.changed(Some(&a)), Some((ZERO, ZERO)));
}

#[cfg(not(feature = "desktop"))]
#[test]
fn plans_reset_probe_history_without_throwing_away_world_lighting() {
    use crate::scene::Scene;
    let mut e = Engine::new(Scene::new(0));
    let bytes = image();
    e.set_surface_cache(Some(&bytes)).unwrap();
    e.renderer.reset = false;
    assert!(e.set_surface_cache(Some(&bytes[..100])).is_err());
    assert!(e
        .configure_surface_cache(Config {
            diffuse: f32::NAN,
            ..Config::default()
        })
        .is_err());
    assert!(!e.renderer.reset);
    let mut frame = Frame {
        size: [1000., 602., 0.001, 1. / 602.],
        ..Frame::default()
    };
    frame.options[0] = 2.;
    frame.effects[1] = 1.;
    let c = &mut e.renderer.cache;
    let p = c.plan(&mut frame, false);
    assert!(p.relight && p.gather && !c.stats.history);
    assert_eq!(c.stats.probe_size, [100, 61]);
    let second = c.plan(&mut frame, false);
    assert!(!second.relight && second.gather && c.stats.history);
    assert_eq!(second.read, p.write);
    assert_eq!(second.write, p.read);
    assert!(!c.plan(&mut frame, true).relight);
    assert!(!c.stats.history);
    frame.options[0] = 1.;
    assert!(!c.plan(&mut frame, false).relight);
    assert!(!c.stats.history);
    frame.options[0] = 0.;
    assert!(!c.plan(&mut frame, false).gather);
    frame.sun[3] = 6.;
    frame.options[0] = 3.;
    assert!(c.plan(&mut frame, false).relight);
    assert!(!c.stats.history);
    c.config.emission = 0.;
    assert!(c.plan(&mut frame, false).relight);
    e.load(Scene::new(0));
    assert_eq!(e.surface_cache_stats(), Stats::default());
}

#[test]
fn secondary_record_requires_feature_and_exact_reverse_mapping() {
    let mut bytes = image();
    bytes[7] = b'2';
    bytes[20] = 2;
    bytes[40] = 1;
    bytes[HEADER + 2] = 128;
    let secondary = HEADER + 8192 + 4;
    bytes[secondary + 3] = 1;
    if cfg!(feature = "layered_cards") {
        assert_eq!(decode(&bytes, 2048).unwrap().stats.cards, 2);
        for (addr, v) in [
            (7, b'1'),
            (7, b'3'),
            (40, 2),
            (40, 0),
            (41, 2),
            (HEADER + 2, 0),
            (HEADER + 2, 144),
            (HEADER + 3, 1),
            (secondary, 1),
            (secondary + 3, 3),
            (secondary - 1, 4),
            (secondary - 1, 3),
        ] {
            let mut bad = bytes.clone();
            bad[addr] = v;
            assert!(decode(&bad, 2048).is_err(), "mutation at {addr}");
        }
    } else {
        assert_eq!(
            decode(&bytes, 2048).err(),
            Some("SCCARDS2 requires the layered_cards module")
        );
    }
}

#[cfg(feature = "layered_cards")]
#[test]
fn address_bits_cover_every_secondary_rank() {
    for rank in 0..131072usize {
        let grid = [
            255,
            255,
            128 | 7 | (((rank >> 8) & 7) as u8) << 4,
            rank as u8,
        ];
        let axis = 2 | ((rank >> 11) as u8) << 2;
        assert_eq!(secondary_rank(&grid, axis), rank);
    }
}
