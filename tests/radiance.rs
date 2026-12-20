//! Integration tests run without a GPU, including in an all-features build.
#![cfg(feature = "radiance")]
use schwartz::{
    gpu::{Frame, Light},
    math::{v, Quat, ONE, V3, X, Y, Z, ZERO},
    mesh::{Mesh, BASE},
    radiance::{Field, HEIGHT, WIDTH},
    scene::{kind, Actor, Scene, DYNAMIC},
    terrain::{STAGE, VOID},
};

fn panel(x: f32, tint: V3, glow: f32) -> Actor {
    let mut actor = Actor::new(kind::BOX, v(x, 2., 0.));
    actor.size = v(0.13, 4., 8.);
    actor.mat.color = tint;
    actor.mat.glow = glow;
    actor
}
fn black_frame() -> Frame {
    Frame {
        eye: v(0., 2., 0.).with(0.),
        sun: Y.with(0.),
        sunlight: ONE.with(0.),
        options: [2., 0., 0., 0.],
        ..Frame::default()
    }
}
fn settle(
    field: &mut Field,
    actors: &[Actor],
    poses: &[(V3, Quat)],
    hidden: &[bool],
    frame: &mut Frame,
) {
    for _ in 0..18 {
        field.update(actors, poses, hidden, frame);
        if field.stats.pending == 0 {
            return;
        }
    }
    panic!("Field failed to converge");
}
#[test]
fn empty_disable_and_static_reuse() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    field.update(&[], &[], &[], &mut frame);
    let (w, h, bytes) = field.upload().unwrap();
    assert_eq!((w, h, bytes.len()), (1, 1, 4));
    assert_eq!(frame.radiance[3], 0.);
    assert_eq!(field.stats.rays, 0);
    let actors = [panel(-2., X, 3.)];
    field.enabled = false;
    field.update(&actors, &[], &[], &mut frame);
    assert_eq!(frame.radiance[3], 0.);
    assert!(field.upload().is_none());
    field.enabled = true;
    field.update(&actors, &[], &[], &mut frame);
    assert!(frame.radiance[3] > 0. && field.stats.active > 0 && field.stats.occupied > 0);
    assert!(field.stats.updated && field.stats.rays > 0);
    let (w, h, bytes) = field.upload().unwrap();
    assert_eq!(
        (w as usize, h as usize, bytes.len()),
        (WIDTH, HEIGHT, 4 * WIDTH * HEIGHT)
    );
    assert!(field.upload().is_none());
    frame.eye[0] += 0.01;
    frame.eye[3] = 3.;
    field.update(&actors, &[], &[], &mut frame);
    assert!(!field.stats.updated);
    assert_eq!(field.stats.rays, 0);
    assert!(field.upload().is_none());
    field.update(&[], &[], &[], &mut frame);
    assert_eq!(frame.radiance[3], 0.);
    assert_eq!(field.stats.active, 0);
}
#[test]
fn sunlit_albedo_bleeds_and_occluded_sun_does_not() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    frame.sun = X.with(7.);
    let wall = panel(-3., v(1., 0.1, 0.07), 0.);
    let sample = v(-1., 0., 0.);
    settle(&mut field, &[wall], &[], &[], &mut frame);
    let direct = field.sample(sample, Y);
    eprintln!("sunlit wall {direct:?}");
    assert!(direct.bounce.x > 0.1);
    assert!(direct.bounce.x > direct.bounce.y * 20.);
    let mut blind = panel(2., ZERO, 0.);
    blind.size = v(0.2, 10., 22.);
    settle(&mut field, &[wall, blind], &[], &[], &mut frame);
    let blocked = field.sample(sample, Y);
    eprintln!("sun blocked {blocked:?}");
    assert!(blocked.bounce.x < direct.bounce.x * 0.1);
}
#[test]
fn hidden_divider_restores_emissive_light_and_moving_source_leaves_no_ghost() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let mut wall = panel(-3., X, 3.);
    wall.body = DYNAMIC;
    let mut divider = panel(-1.5, ZERO, 0.);
    divider.size = v(0.09, 12., 22.);
    let actors = [wall, divider];
    let pose = |position| [(position, Quat::IDENTITY), (divider.pos, Quat::IDENTITY)];
    let p = v(0., 1.5, 0.);
    settle(&mut field, &actors, &pose(wall.pos), &[], &mut frame);
    let blocked = field.sample(p, -X);
    let hide = [false, true];
    settle(&mut field, &actors, &pose(wall.pos), &hide, &mut frame);
    let left = field.sample(p, -X);
    let right = field.sample(p, X);
    eprintln!("divider {blocked:?}, facing emitter {left:?}, opposite {right:?}");
    assert!(left.bounce.x > 0.25 && left.confidence > 0.85);
    assert!(blocked.bounce.x < left.bounce.x * 0.05);
    assert!(right.bounce.x < left.bounce.x * 0.1);
    let saved = field.upload().unwrap().2.to_owned();
    settle(&mut field, &actors, &pose(v(3., 2., 0.)), &hide, &mut frame);
    assert!(field.sample(p, X).bounce.x > 0.25);
    assert!(field.sample(p, -X).bounce.x < left.bounce.x * 0.1);
    settle(&mut field, &actors, &pose(wall.pos), &hide, &mut frame);
    assert_eq!(field.upload().unwrap().2, saved);
}
#[test]
fn local_light_reuses_geometry_after_an_illumination_change() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let actors = [panel(-2.7, ONE, 0.)];
    settle(&mut field, &actors, &[], &[], &mut frame);
    let sample = v(-1., 0., 0.);
    assert_eq!(field.sample(sample, Y).bounce, ZERO);
    let rasters = field.stats.rasterizations;
    frame.options[2] = 1.;
    frame.lights[0] = Light {
        #[cfg(feature = "spotlights")]
        cone: [0.; 4],
        #[cfg(feature = "rect_lights")]
        rect_u: [0.; 4],
        #[cfg(feature = "rect_lights")]
        rect_v: [0.; 4],
        pos_radius: v(0., 1.8, 0.).with(7.),
        power: Z.with(0.).map(|x| x * 42.),
    };
    for _ in 0..12 {
        field.update(&actors, &[], &[], &mut frame);
        assert_eq!(
            field.stats.rays, 0,
            "Light-only edits should retain the ray links"
        );
    }
    let lit = field.sample(sample, Y);
    eprintln!("local illumination {lit:?}");
    assert!(lit.bounce.z > 0.01 && lit.bounce.x < 0.0001);
    assert_eq!(field.stats.rasterizations, rasters);
    frame.options[2] = 0.;
    settle(&mut field, &actors, &[], &[], &mut frame);
    assert_eq!(field.sample(sample, Y).bounce, ZERO);
}
#[test]
fn custom_geometry_preserves_a_real_opening() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let mut screen = Mesh::default();
    for sign in [-1., 1.] {
        screen.cuboid(Z * (sign * 4.), v(0.2, 8., 6.), BASE);
    }
    let mut a = Actor::new(kind::CUSTOM, v(-1.5, 2., 0.));
    a.mat.color = ZERO;
    let actors = [panel(-3., X, 2.), a];
    field.custom(a.kind, &screen);
    settle(&mut field, &actors, &[], &[], &mut frame);
    let through = field.sample(v(0., 2., 0.), -X);
    screen.cuboid(ZERO, v(0.2, 8., 2.), BASE);
    field.custom(a.kind, &screen);
    settle(&mut field, &actors, &[], &[], &mut frame);
    let shut = field.sample(v(0., 2., 0.), -X);
    field.clear_custom();
    settle(&mut field, &actors, &[], &[], &mut frame);
    let open = field.sample(v(0., 2., 0.), -X);
    eprintln!("opening {through:?}, closed {shut:?}, removed {open:?}");
    assert!(through.bounce.x > shut.bounce.x + 0.07);
    assert!(open.bounce.x >= through.bounce.x);
}
#[test]
fn cell_crossing_and_interpolation_handle_negative_positions() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let actors = [panel(-3., X, 2.)];
    settle(&mut field, &actors, &[], &[], &mut frame);
    let a = field.sample(v(-0.25 - 0.0001, 0., 0.), Y);
    let b = field.sample(v(-0.25 + 0.0001, 0., 0.), Y);
    assert!((a.bounce - b.bounce).len() < 0.01);
    let old = frame.radiance;
    frame.eye[0] = -3.;
    field.ground(&scene.ground, V3::from(&frame.eye));
    settle(&mut field, &actors, &[], &[], &mut frame);
    assert!(frame.radiance[0] < old[0]);
    assert!(field.sample(v(-1., 0., 0.), Y).bounce.x > 0.05);
    assert_eq!(field.sample(v(500., 0., 0.), Y).confidence, 0.);
    assert_eq!(field.sample(ZERO, ZERO).confidence, 0.);
}
#[test]
fn scrolling_reuses_the_overlap_and_matches_a_fresh_solve() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let actors = [panel(-3., X, 2.), panel(4., Z, 4.)];
    settle(&mut field, &actors, &[], &[], &mut frame);
    let cold = field.stats.rays;
    for eye in [v(2., 2., 0.), v(2., 2., -2.), v(2., 4., -2.), v(0., 2., 0.)] {
        frame.eye = eye.with(0.);
        field.ground(&scene.ground, eye);
        field.update(&actors, &[], &[], &mut frame);
        assert!(field.stats.rays < cold * 3 / 4);
        assert!(field.stats.pending > 0);
        let mut total = field.stats.rays;
        for _ in 0..4 {
            if field.stats.pending == 0 {
                break;
            }
            field.update(&actors, &[], &[], &mut frame);
            total += field.stats.rays;
        }
        assert_eq!(field.stats.pending, 0);
        assert!(
            total < cold * 3 / 4,
            "A scroll retraced {total} of {cold} rays"
        );
        let mut reference = Field::new(&scene);
        reference.ground(&scene.ground, eye);
        settle(&mut reference, &actors, &[], &[], &mut frame);
        assert!(
            field.upload().unwrap().2 == reference.upload().unwrap().2,
            "A translated volume retained stale probes at {eye:?}"
        );
    }
}
#[test]
fn changing_emitter_color_reuses_ray_intersections() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let mut wall = panel(-3., X, 1.);
    wall.body = DYNAMIC;
    settle(&mut field, &[wall], &[], &[], &mut frame);
    let p = v(0., 2., 0.);
    let before = field.sample(p, -X);
    wall.mat.color = Z;
    for _ in 0..4 {
        field.update(&[wall], &[], &[], &mut frame);
        assert_eq!(field.stats.rays, 0);
    }
    let after = field.sample(p, -X);
    assert!(before.bounce.x > 0.15 && after.bounce.z > 0.15);
    assert_eq!((before.bounce.z, after.bounce.x), (0., 0.));
    assert_eq!(field.stats.pending, 0);
}
#[test]
fn a_roof_cuts_sky_visibility_and_an_empty_level_deactivates_the_cache() {
    let mut scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    settle(&mut field, &[], &[], &[], &mut frame);
    let open = field.sample(ZERO, Y);
    let mut roof = Actor::new(kind::BOX, v(0., 2.8, 0.));
    roof.size = v(20., 0.1, 20.);
    settle(&mut field, &[roof], &[], &[], &mut frame);
    let closed = field.sample(ZERO, Y);
    assert!(open.sky > 0.9 && closed.sky < 0.24);
    scene = Scene::blank(VOID, 0);
    field.set_scene(&scene);
    field.update(&[], &[], &[], &mut frame);
    assert_eq!(field.sample(ZERO, Y).confidence, 0.);
    assert_eq!(field.stats.active, 0);
}
#[test]
fn secondary_diffuse_reflection_illuminates_the_side_facing_away_from_a_panel() {
    // A black room, with the detector facing away from a red source. No
    // first-bounce ray in this hemisphere can see the emissive panel.
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let emitter = panel(-3., X, 3.);
    let mut wall = panel(2., ZERO, 0.);
    let point = v(0., 2., 0.);
    settle(&mut field, &[emitter, wall], &[], &[], &mut frame);
    let black = field.sample(point, X);
    assert_eq!(black.bounce, ZERO);
    assert!(field.sample(point, -X).bounce.x > 0.3);
    wall.mat.color = ONE;
    settle(&mut field, &[emitter, wall], &[], &[], &mut frame);
    let white = field.sample(point, X);
    assert!(
        white.bounce.x > 0.025 && white.bounce.y == 0. && white.bounce.z == 0.,
        "{white:?}"
    );
    assert!(white.bounce.x < field.sample(point, -X).bounce.x);
}

#[test]
fn empty_frame_discards_old_static_geometry_before_adding_a_moving_source() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let divider = panel(-1.5, ZERO, 0.);
    settle(&mut field, &[divider], &[], &[], &mut frame);
    settle(&mut field, &[], &[], &[], &mut frame);
    let mut emitter = panel(-3., X, 3.);
    emitter.body = DYNAMIC;
    settle(&mut field, &[emitter], &[], &[], &mut frame);
    let mut reference = Field::new(&scene);
    settle(&mut reference, &[emitter], &[], &[], &mut frame);
    assert_eq!(field.stats.occupied, reference.stats.occupied);
    assert!(field.upload().unwrap().2 == reference.upload().unwrap().2);
}

#[test]
fn point_light_visibility_and_the_two_sides_of_a_thin_wall_are_distinct() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let wall = panel(-2.7, ONE, 0.);
    let p = v(0., 2., 0.);
    frame.options[2] = 1.;
    frame.lights[0] = Light {
        #[cfg(feature = "spotlights")]
        cone: [0.; 4],
        #[cfg(feature = "rect_lights")]
        rect_u: [0.; 4],
        #[cfg(feature = "rect_lights")]
        rect_v: [0.; 4],
        pos_radius: v(3., 1.8, 0.).with(10.),
        power: v(0., 0., 45.).with(0.),
    };
    settle(&mut field, &[wall], &[], &[], &mut frame);
    let clear = field.sample(p, -X);
    let mut slab = panel(1.7, ZERO, 0.);
    slab.size = v(0.06, 8., 20.);
    settle(&mut field, &[wall, slab], &[], &[], &mut frame);
    let shadowed = field.sample(p, -X);
    assert!(
        clear.bounce.z > 0.02 && shadowed.bounce.z < clear.bounce.z * 0.01,
        "{clear:?} {shadowed:?}"
    );
    // The local light is still on the far side of the thin receiver.
    // Brightening its albedo should light the exterior alone.
    slab.mat.color = ONE;
    settle(&mut field, &[slab], &[], &[], &mut frame);
    assert_eq!(field.sample(p, X).bounce, ZERO);
    assert!(field.sample(v(4., 2., 0.), -X).bounce.z > 0.2);
}
#[test]
fn pulse_works_with_raw_scene_data_and_is_applied_only_once_in_gameplay() {
    let scene = Scene::blank(VOID, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let mut wall = panel(-3., X, 1.);
    wall.action = schwartz::scene::PULSE;
    wall.speed = 1.;
    wall.amplitude = 1.;
    wall.phase = 0.;
    let p = v(0., 2., 0.);
    frame.eye[3] = std::f32::consts::FRAC_PI_2;
    settle(&mut field, &[wall], &[], &[], &mut frame);
    let bright = field.sample(p, -X).bounce.x;
    assert!(bright > 0.3);
    frame.eye[3] *= 3.;
    settle(&mut field, &[wall], &[], &[], &mut frame);
    assert_eq!(field.sample(p, -X).bounce, ZERO);
    let poses = [(wall.pos, Quat::IDENTITY)];
    settle(&mut field, &[wall], &poses, &[], &mut frame);
    let raw = field.sample(p, -X).bounce.x;
    assert!((raw * 2. - bright).abs() < 0.001);
}
#[test]
fn interrupted_scrolling_and_motion_converge_without_stale_visibility() {
    // Repeatedly move by one or two snap intervals before the normal
    // refresh cycle finishes. Include a moving occluder, some geometry
    // outside the old box, and an emitter crossing the volume boundary.
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    frame.sun = v(-1., 1., 0.1).norm().with(4.);
    let mut box_wall = panel(1.7, ONE, 0.);
    box_wall.body = DYNAMIC;
    let mut actors = [
        panel(-9., X, 1.7),
        panel(13., Z, 2.8),
        box_wall,
        panel(-3.1, Y, 0.8),
    ];
    let poses = [
        v(0., 2., 0.),
        v(2., 2., 0.),
        v(4., 4., 2.),
        v(8., 4., 0.),
        v(8., 2., 4.),
        v(6., 0., 4.),
        v(2., 0., 0.),
        v(0., 2., 0.),
    ];
    for q in 0..4 {
        frame.options[0] = q as f32;
        for (i, p) in poses.into_iter().enumerate() {
            if i == 4 {
                actors[2].pos.z += 1.2;
            }
            if i == 7 {
                actors[3].mat.color = ONE;
            }
            frame.eye = p.with(0.);
            field.ground(&scene.ground, p);
            field.update(&actors, &[], &[], &mut frame);
        }
        settle(&mut field, &actors, &[], &[], &mut frame);
        let mut reference = Field::new(&scene);
        reference.ground(&scene.ground, poses[7]);
        settle(&mut reference, &actors, &[], &[], &mut frame);
        assert!(
            field.upload().unwrap().2 == reference.upload().unwrap().2,
            "Old lighting survived at quality {q}"
        );
    }
}
#[test]
fn moving_a_panel_and_a_small_blocker_reuses_unaffected_rays() {
    let scene = Scene::blank(STAGE, 0);
    let mut field = Field::new(&scene);
    let mut frame = black_frame();
    let mut emitter = panel(-3., X, 2.);
    emitter.body = DYNAMIC;
    emitter.size = v(0.12, 3.8, 3.55);
    let mut shade = panel(-1.5, ZERO, 0.);
    shade.body = DYNAMIC;
    shade.size = v(0.08, 2.4, 1.3);
    let mut actors = [emitter, shade, panel(2., ONE, 0.)];
    field.update(&actors, &[], &[], &mut frame);
    let cold = field.stats.rays;
    let mut sum = 0;
    for step in 0..48 {
        let t = step as f32 * std::f32::consts::TAU / 48.;
        actors[0].pos.z = 1.85 * t.cos();
        actors[1].pos.z = 1.55 * t.sin();
        field.update(&actors, &[], &[], &mut frame);
        assert!(field.stats.updated);
        sum += field.stats.rays;
        // Let two representative poses settle and compare all voxel and
        // probe channels with an independently constructed field.
        if step == 12 || step == 47 {
            settle(&mut field, &actors, &[], &[], &mut frame);
            let mut reference = Field::new(&scene);
            settle(&mut reference, &actors, &[], &[], &mut frame);
            assert!(
                field.upload().unwrap().2 == reference.upload().unwrap().2,
                "Local visibility stayed stale at pose {step}"
            );
        }
    }
    assert!(
        sum > 0 && sum < cold * 2,
        "{sum} recasts for 48 small edits, {cold} for one cold solve"
    );
}
