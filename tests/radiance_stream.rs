#![cfg(feature = "radiance_stream")]
use schwartz::{
    gpu::Frame,
    math::{v, ONE, V3, X, Y, Z, ZERO},
    radiance::{Field, HEIGHT, WIDTH},
    scene::{kind, Actor, Camera, Scene},
    terrain::{STAGE, VOID},
};

fn room(terrain: u32, limit: u32) -> (Scene, Field, Frame) {
    let scene = Scene::blank(terrain, 0);
    let mut field = Field::new(&scene);
    field.configure_stream(0.5, &[], limit).unwrap();
    let mut frame = Frame {
        options: [2., 0., 0., 0.],
        sun: Y.with(0.),
        sunlight: ONE.with(0.16),
        ..Frame::default()
    };
    pose(&mut frame, v(0., 2., 0.), -Z);
    (scene, field, frame)
}

fn panel(p: V3, colour: V3) -> Actor {
    let mut a = Actor::new(kind::BOX, p);
    a.size = v(0.25, 4., 8.);
    a.mat.color = colour;
    a.mat.glow = 2.;
    a
}

fn pose(frame: &mut Frame, position: V3, direction: V3) {
    let camera = Camera::new(position, position + direction, 68.);
    frame.eye = position.with(0.);
    frame.clip = camera.matrices(1.7, [0., 0.]).0;
}

fn tick(field: &mut Field, scene: &Scene, frame: &mut Frame, actors: &[Actor]) {
    field.ground(&scene.ground, V3::from(&frame.eye));
    field.update(actors, &[], &[], frame);
    if let Some(levels) = field.region_stats() {
        for s in levels {
            assert!(s.relit <= s.limit && s.fresh <= s.relit && s.visible <= s.relit);
            assert!(s.queued_visible <= s.queued && s.queued <= s.occupied);
        }
        assert_eq!(
            field.stats.pending == 0,
            levels.iter().all(|l| l.slices == 0 && l.queued == 0)
        );
    }
}

fn settle(field: &mut Field, scene: &Scene, frame: &mut Frame, actors: &[Actor]) {
    for _ in 0..96 {
        tick(field, scene, frame, actors);
        if field.stats.pending == 0 {
            return;
        }
    }
    panic!("station failed to converge");
}

// Check whole quantized atlases, including samples behind the camera. The
// independently cold-built single-field path computes all sources at once.
fn compare_cold(field: &mut Field, scene: &Scene, frame: &Frame, actors: &[Actor]) {
    let [near, far] = field.region_stats().unwrap();
    let (width, height, buffer) = field.upload().expect("expected an updated atlas");
    assert_eq!((width as usize, height as usize), (WIDTH, 2 * HEIGHT + 1));
    let header = &buffer[WIDTH * HEIGHT * 8..];
    let delta = (near.origin - far.origin) / near.spacing;
    assert_eq!(&header[..3], &delta.array().map(|n| n as u8));
    assert_eq!(header[3], 3);
    for (pitch, layer) in [0.5, 2.]
        .into_iter()
        .zip(buffer.as_chunks::<{ WIDTH * HEIGHT * 4 }>().0)
    {
        let mut reference = Field::new(scene);
        reference.configure(None, pitch, &[]).unwrap();
        let mut fixed = *frame;
        tick(&mut reference, scene, &mut fixed, actors);
        assert!(reference.stats.occupied > 0);
        let bytes = reference.upload().unwrap().2;
        assert_eq!(bytes.len(), layer.len());
        let errors = layer.iter().zip(bytes).filter(|(a, b)| a != b).count();
        assert_eq!(errors, 0, "pitch {pitch} differed at {:?}", frame.eye);
    }
}

#[test]
fn survives_scrolling_return_vertical_teleport_and_unfinished_motion() {
    let (scene, mut field, mut frame) = room(STAGE, 1024);
    let actors = [
        panel(v(-3., 2., 0.), X),
        panel(v(2., 2., -74.), Z),
        panel(v(1021., 34., 128.), Y),
        panel(v(-18., 2., -58.), Z),
    ];
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
    let mut shifts = [false; 2];
    for dir in [-1, 1] {
        for m in 1..=36 {
            let z = if dir < 0 {
                -2. * m as f32
            } else {
                -72. + 2. * m as f32
            };
            pose(&mut frame, v(0., 2., z), Z * dir as f32);
            tick(&mut field, &scene, &mut frame, &actors);
            for (shift, level) in shifts.iter_mut().zip(field.region_stats().unwrap()) {
                *shift |= level.scrolled && level.retained > 0;
            }
        }
        settle(&mut field, &scene, &mut frame, &actors);
        compare_cold(&mut field, &scene, &frame, &actors);
    }
    assert_eq!(shifts, [true, true]);
    pose(&mut frame, v(1024., 34., 128.), -X);
    tick(&mut field, &scene, &mut frame, &actors);
    assert!(field
        .region_stats()
        .unwrap()
        .iter()
        .all(|s| s.cold && s.retained == 0));
    assert_eq!(field.sample(ZERO, Y).confidence, 0.);
    assert!(field.sample(v(1024., 34., 128.), -X).bounce.y > 0.15);
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
    tick(&mut field, &scene, &mut frame, &actors);
    assert!(!field.stats.updated && field.upload().is_none());
}

#[test]
fn empty_near_level_and_disappearing_far_layer_are_rejected() {
    let (scene, mut field, mut frame) = room(VOID, 1024);
    let actors = [panel(v(24., 2., 0.), X)];
    settle(&mut field, &scene, &mut frame, &actors);
    let [near, far] = field.region_stats().unwrap();
    assert_eq!(near.occupied, 0);
    assert!(far.occupied > 0 && frame.radiance[3] > 0.);
    assert_eq!(field.upload().unwrap().2[WIDTH * HEIGHT * 8 + 3], 2);
    assert!(field.sample(v(29., 2., 0.), -X).bounce.x > 0.04);
    assert_eq!(field.sample(v(57., 2., 0.), -X).confidence, 0.);
    tick(&mut field, &scene, &mut frame, &[]);
    assert_eq!(frame.radiance, [0.; 4]);
    assert_eq!(field.sample(v(29., 2., 0.), -X).confidence, 0.);
    let atlas = field.upload().unwrap().2;
    assert!(atlas[..WIDTH * HEIGHT * 8].iter().all(|b| *b == 0));
    assert_eq!(atlas[WIDTH * HEIGHT * 8 + 3], 0);
}

#[test]
fn dirty_visible_faces_first_then_queued_faces_after_turn() {
    let (scene, mut field, mut frame) = room(VOID, 96);
    let mut front = panel(v(0., 2., -6.), X);
    front.size = v(9., 4., 0.25);
    let mut back = front;
    back.pos.z = 6.;
    let actors = [front, back];
    tick(&mut field, &scene, &mut frame, &actors);
    let near = field.region_stats().unwrap()[0];
    assert_eq!(near.visible, near.limit);
    assert_eq!(near.fresh, near.limit);
    assert!(near.queued_visible > 0 && near.queued > near.queued_visible);
    pose(&mut frame, v(0., 2., 0.), Z);
    tick(&mut field, &scene, &mut frame, &actors);
    let turned = field.region_stats().unwrap()[0];
    assert_eq!(turned.visible, near.limit);
    assert_eq!(turned.queued, near.queued - turned.limit);
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
}

#[test]
fn colour_and_finite_light_edits_keep_links_and_update_only_affected_cells() {
    let (scene, mut field, mut frame) = room(STAGE, 1024);
    let mut actors = [panel(v(-3., 2., 0.), X)];
    settle(&mut field, &scene, &mut frame, &actors);
    actors[0].mat.color = Y;
    tick(&mut field, &scene, &mut frame, &actors);
    let n = field.region_stats().unwrap()[0];
    assert!(n.relit > 0 && n.relit < n.occupied);
    assert_eq!(field.stats.rays, 0);
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
    let count = field.stats.rasterizations;
    frame.options[2] = 1.;
    frame.lights[0].pos_radius = v(1., 1., 0.).with(3.);
    frame.lights[0].power = Z.with(0.).map(|x| x * 42.);
    tick(&mut field, &scene, &mut frame, &actors);
    let n = field.region_stats().unwrap()[0];
    assert!(n.relit > 0 && n.relit < n.occupied / 4 && n.fresh == 0);
    assert_eq!(field.stats.rays, 0);
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
    frame.lights[0].pos_radius = v(110., 1., 0.).with(3.);
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
    frame.lights[0].power = Y.with(0.);
    tick(&mut field, &scene, &mut frame, &actors);
    assert!(!field.stats.updated);
    assert_eq!(field.stats.rasterizations, count);
}

#[test]
fn invalid_options_retain_pending_work_and_single_mode_restores_one_atlas() {
    let (scene, mut field, mut frame) = room(STAGE, 256);
    tick(&mut field, &scene, &mut frame, &[]);
    let pending = field.stats.pending;
    assert!(pending > 0);
    for (spacing, budget) in [
        (0.01, 32),
        (1.1, 32),
        (f32::NAN, 32),
        (0.5, 1),
        (0.5, 16385),
    ] {
        assert!(field.configure_stream(spacing, &[], budget).is_err());
    }
    assert!(field.configure_stream(0.5, &[0, 1], 256).is_err());
    assert_eq!(field.stats.pending, pending);
    assert_eq!(field.upload().unwrap().1 as usize, HEIGHT * 2 + 1);
    field.configure(Some(ZERO), 1.25, &[]).unwrap();
    assert!(field.region_stats().is_none());
    tick(&mut field, &scene, &mut frame, &[]);
    assert_eq!(field.upload().unwrap().1 as usize, HEIGHT);
}

#[test]
fn distant_activity_cannot_keep_a_still_room_stale() {
    let (scene, mut field, mut frame) = room(STAGE, 1024);
    let mut actors = [panel(v(-3., 2., 0.), X), panel(v(100., 2., 0.), Z)];
    settle(&mut field, &scene, &mut frame, &actors);
    field.upload();
    for x in [110., 95., 65., -80.] {
        actors[1].pos.x = x;
        tick(&mut field, &scene, &mut frame, &actors);
        assert!(field
            .region_stats()
            .unwrap()
            .iter()
            .all(|l| l.relit == 0 && l.retained == l.occupied));
        assert_eq!(field.stats.pending, 0);
        assert!(!field.stats.updated && field.upload().is_none());
    }
    pose(&mut frame, v(0., 2., 0.), X);
    actors[1].pos.x = 30.;
    tick(&mut field, &scene, &mut frame, &actors);
    let [near, far] = field.region_stats().unwrap();
    assert_eq!((near.relit, near.rays, near.slices), (0, 0, 0));
    assert!(far.fresh > 0 && far.rays > 0 && far.slices > 0, "{far:?}");
    settle(&mut field, &scene, &mut frame, &actors);
    compare_cold(&mut field, &scene, &frame, &actors);
}
