use super::*;

// Decode the transport using only the public shader ABI, independently
// of the Rust tile filler. A single stale bit duplicates energy.
fn decode(grid: &Grid, cell: usize) -> Vec<u32> {
    let [offset, count, masks, _] = grid.words[3 + cell];
    let word = |i: u32| grid.words[(i / 4) as usize][(i % 4) as usize];
    if masks == 0 {
        return (0..count).map(|i| word(offset + i)).collect();
    }
    let ids: Vec<_> = (0..32 * masks)
        .filter(|i| word(offset + i / 32) & (1 << (i % 32)) != 0)
        .collect();
    assert_eq!(ids.len(), count as usize);
    ids
}

fn scene() -> Frame {
    Frame {
        clip: Camera::new(Z * 6., ZERO, 60.).matrices(1., [0., 0.]).0,
        eye: (Z * 6.).with(1.),
        ..Frame::default()
    }
}

#[test]
fn no_truncation_or_stale_tail_when_switching_storage() {
    let mut grid = Grid::default();
    let frame = scene();
    let mut lamp = frame.lights[0];
    lamp.pos_radius = ZERO.with(1.);
    for n in [0, 1, 31, 32, 33, 64, 65, 4096, 34, 32, 0] {
        grid.begin();
        for i in 0..n {
            grid.push(i + 1, 0, -Z, lamp);
        }
        grid.pack(&frame);
        assert_eq!(grid.words[0], [1, n, STRIDE as u32, 259]);
        assert_eq!(grid.words[1][1], n);
        assert_eq!(grid.words[1][2] > 0, n > 32);
        assert_eq!(decode(&grid, 4 * 16 + 8), (0..n).collect::<Vec<_>>());
        for cell in 128..256 {
            assert!(decode(&grid, cell).is_empty());
        }
        if n == 4096 {
            assert!(grid.words.len() * 16 < 600_000);
        }
    }
}

#[test]
fn jittered_view_and_mirror_conservatively_cover_every_receiver() {
    let mut random = crate::noise::Rng(4657);
    let mut grid = Grid::default();
    for case in 0..12 {
        let eye = random.disc(60.) + Y * random.range(1., 25.);
        let camera = Camera::new(eye, Y * 5., random.range(28., 100.));
        let aspect = random.range(0.5, 2.);
        let mut frame = Frame {
            clip: camera.matrices(aspect, [0.001, -0.0007]).0,
            ..Frame::default()
        };
        frame.lake[0] = random.range(-4., 19.);
        frame.lake[3] = 1.;
        let mut cells = Vec::new();
        grid.begin();
        for i in 0..251 {
            let ray = camera.ray(random.range(-0.96, 0.96), random.range(-0.96, 0.96), aspect);
            let p = eye + ray * random.range(0.15, 350.);
            let offset = random.disc(25.) + Y * random.range(-8., 8.);
            let mut center = p + offset;
            let view = (case + i) % 2;
            if view == 1 {
                center.y = 2. * frame.lake[0] - center.y;
            }
            let mut lamp = frame.lights[0];
            lamp.pos_radius = center.with(offset.len() + 0.001);
            grid.push(i as u32 + 1, 0, -Z, lamp);
            let q = frame.clip.project(p);
            cells.push(128 * view + 16 * ((q.y + 1.) * 4.) as usize + ((q.x + 1.) * 8.) as usize);
        }
        grid.pack(&frame);
        for (i, &cell) in cells.iter().enumerate() {
            assert!(decode(&grid, cell).contains(&(i as u32)));
        }
    }
}

#[test]
fn unranked_lamp_survives_and_scoped_ids_receive_independent_profiles() {
    let mut grid = Grid {
        enabled: true,
        ..Grid::default()
    };
    let mut frame = scene();
    let mut rows: Vec<_> = (0..63)
        .map(|i| {
            let mut a = Actor::new(POINT, Z * (i as f32 * 0.02));
            a.id = i + 1;
            a.mat.glow = 18.;
            a
        })
        .collect();
    let mut accent = Actor::new(POINT, Z);
    accent.mat.glow = 0.01;
    accent.id = 1;
    let mut hidden = vec![false; rows.len()];
    hidden[2] = true;
    rows[3].flags |= crate::scene::GLASS;
    assert!(grid.profile(1, 1, 3., &[20., 10., 0.]));
    assert!(grid.profile(1, 0, 1., &[]));
    collect_lights(
        &mut frame,
        &rows,
        &[],
        &hidden,
        0.,
        std::iter::once((1, &accent)),
        Some(&mut grid),
    );
    assert_eq!(grid.sources.len(), 62);
    assert!(!grid.ranked.contains(&61));
    for (slot, &index) in grid.ranked.iter().enumerate() {
        assert_eq!(
            frame.lights[slot].pos_radius,
            grid.sources[index].light.pos_radius
        );
        frame.lights[slot].power[3] = slot as f32;
    }
    grid.sync_ranked(&frame);
    for (slot, &index) in grid.ranked.iter().enumerate() {
        assert_eq!(slot as f32, grid.sources[index].light.power[3]);
    }
    grid.pack(&frame);
    assert!(decode(&grid, 72).contains(&61));
    let meta = grid.words[BASE + 61 * STRIDE + 3];
    assert_eq!([meta[0], meta[1], meta[3]], [1, 1, 3]);
    let samples = grid.words[meta[2] as usize / 4].map(f32::from_bits);
    assert_eq!(samples, [1., 0.5, 0., 0.]);
    assert_eq!(grid.words[2], [2, 3, 0, 0]);
    assert_eq!(f32::from_bits(grid.words[BASE + 4][3]), 1.);
    assert_eq!(f32::from_bits(grid.words[BASE + 61 * STRIDE + 4][3]), 3.);
    grid.enabled = false;
    collect_lights(
        &mut frame,
        &rows,
        &[],
        &hidden,
        0.,
        std::iter::empty(),
        Some(&mut grid),
    );
    grid.upload(&frame);
    assert!(grid.sources.is_empty() && grid.words.is_empty());
}

#[test]
fn profile_validation_is_atomic() {
    let mut grid = Grid::default();
    assert!(grid.profile(1, 0, 8., &[2.; 181]));
    for values in [
        &[0., 0.][..],
        &[1., -1.],
        &[1., f32::NAN],
        &[1.],
        &[1.; 182],
    ] {
        assert!(!grid.profile(1, 0, 2., values));
    }
    for edge in [0., f32::NAN, 8.1] {
        assert!(!grid.profile(1, 0, edge, &[]));
    }
    assert!(!grid.profile(0, 0, 1., &[]));
    assert_eq!(grid.profiles[&(0, 1)].samples.len(), 181);
    assert!(grid.profile(1, 0, 2., &[]));
    assert!(grid.profiles.is_empty());
}

#[test]
fn distant_population_does_not_force_empty_mask_scans() {
    let frame = scene();
    let mut grid = Grid::default();
    let mut lamp = frame.lights[0];
    for i in 0..4096 {
        lamp.pos_radius = (if i % 124 == 0 { ZERO } else { Z * 1000. }).with(1.);
        grid.push(i + 1, 0, -Z, lamp);
    }
    grid.pack(&frame);
    let expected = (0..4096).step_by(124).collect::<Vec<_>>();
    assert_eq!(decode(&grid, 72), expected);
    assert_eq!(grid.words[HEADER + 72][2], 0);
    assert!(grid.words[1][2] > 0);
}

#[cfg(feature = "rect_lights")]
#[test]
fn unranked_panels_keep_their_shape_and_respect_the_cone_switch() {
    let mut frame = scene();
    let mut grid = Grid {
        enabled: true,
        ..Grid::default()
    };
    let mut actors = vec![Actor::new(POINT, Z); MAX_LIGHTS];
    for (i, a) in actors.iter_mut().enumerate() {
        a.id = i as u32 + 1;
        a.mat.glow = 18.;
    }
    let mut panel = Actor::new(POINT, Z);
    panel.id = 500;
    panel.mat.glow = 0.1;
    panel.flags = crate::scene::RECT_LIGHT;
    panel.size = v(2.4, 1.2, 0.1);
    actors.push(panel);
    collect_lights(
        &mut frame,
        &actors,
        &[],
        &[],
        0.,
        std::iter::empty(),
        Some(&mut grid),
    );
    assert!(!grid.ranked.contains(&MAX_LIGHTS));
    grid.configure_panels(true, false);
    grid.sync_ranked(&frame);
    grid.pack(&frame);
    let at = BASE + MAX_LIGHTS * STRIDE;
    assert_eq!(grid.words[at + 5].map(f32::from_bits), [1.2, 0., 0., 0.]);
    assert_eq!(
        grid.words[at + 6].map(f32::from_bits),
        [0., 0.6, 0., panel.id as f32]
    );
    assert_eq!(f32::from_bits(grid.words[at + 2][3]), -1.);
    grid.configure_panels(false, false);
    grid.pack(&frame);
    assert_eq!(grid.words[at + 5], [0; 4]);
    assert_eq!(grid.words[at + 6], [0; 4]);
    assert!(f32::from_bits(grid.words[at + 2][3]) > 0.);
}
