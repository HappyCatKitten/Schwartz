use super::*;

#[cfg(feature = "wildlife")]
#[test]
fn flock_reuses_mesh_buffers() {
    let mut flock = Flock::new();
    let mut addresses = [std::ptr::null(); 3];
    let mut previous = [ZERO; 5];
    let mut wing_height = [0.0_f32; 3];
    for frame in 0..180 {
        let mut birds = 0;
        let mut positions = [ZERO; 5];
        for (i, mesh, batch) in flock.sample(frame as f32 * 0.1, ZERO) {
            assert!(mesh.verts.len() < 550);
            assert!(mesh
                .verts
                .iter()
                .all(|v| v.p.finite() && v.n.finite() && (v.n.len2() - 1.).abs() < 1.0e-5));
            let addr = &mut addresses[i as usize];
            if frame == 0 {
                *addr = mesh.verts.as_ptr();
            }
            assert_eq!(mesh.verts.as_ptr(), *addr);
            let height = &mut wing_height[i as usize];
            *height = height.max(mesh.bounds().1.y);
            for &m in batch {
                assert!(
                    (m.column(0).cross(m.column(1)).norm() - m.column(2).norm()).len() < 1.0e-5
                );
                let center = m.column(3);
                assert!(center.y > 5.);
                // Clear adjacent wings and keep the beak aligned with travel.
                for &p in &positions[..birds] {
                    assert!((center - p).len() > 1.7);
                }
                if frame > 0 {
                    let direction = (center - previous[birds]).norm();
                    assert!(direction.dot(-m.column(2).norm()) > 0.99);
                }
                positions[birds] = center;
                birds += 1;
            }
        }
        assert_eq!(birds, 5);
        previous = positions;
    }
    assert!(wing_height.into_iter().all(|half| half > 0.18));
    assert_eq!(flock.sample(0., Y * 1000.).count(), 0);
    assert_eq!(flock.sample(f32::NAN, ZERO).count(), 0);
}

fn near(actual: V3, target: V3) {
    assert!((actual - target).len() < 2.0e-5, "{actual:?} != {target:?}");
}
fn link(p: V3, angle: f32) -> Transform {
    Transform {
        rotation: Quat::axis(Z, angle.to_radians()),
        ..Transform::at(p)
    }
}
fn chain() -> Skeleton {
    Skeleton::new([
        (None, Transform::default()),
        (Some(0), Transform::at(X)),
        (Some(1), Transform::at(X)),
    ])
    .unwrap()
}
fn triangle() -> Mesh {
    let mut m = Mesh::default();
    for p in [X * 2., X + Y, Z] {
        m.vertex(p, (X + Y).norm(), [0.4, 0.2], crate::mesh::IVORY);
    }
    m.tri(0, 1, 2);
    m
}

#[test]
fn parent_rotation_and_child_pivot_propagate() {
    let mut pose = chain().pose();
    pose.set_local(0, link(v(3., 1., 0.), 90.)).unwrap();
    pose.set_local(1, link(X, 90.)).unwrap();
    let m = pose.matrices().unwrap();
    near(m[1].column(3), v(3., 2., 0.));
    near(m[2].column(3), v(2., 2., 0.));
    near(m[2].vector(X), -X);
    pose.reset();
    near(pose.matrices().unwrap()[2].column(3), X * 2.);
}

#[test]
fn bind_pose_cancels_nonuniform_scale_and_rotated_hierarchy() {
    let root = Transform {
        scale: v(2., 0.4, 1.3),
        ..link(X, 32.)
    };
    let rig = Skeleton::new([(None, root), (Some(0), link(Z, 58.))]).unwrap();
    let mut skin = rig.bind(triangle(), vec![Weights::rigid(1); 3]).unwrap();
    let mut pose = rig.pose();
    for (a, b) in skin
        .deform(&mut pose)
        .unwrap()
        .verts
        .iter()
        .zip(triangle().verts)
    {
        near(a.p, b.p);
        near(a.n, b.n);
    }
}

#[test]
fn weighted_deformation_preserves_material_topology_and_source() {
    let rig = chain();
    let mut pose = rig.pose();
    let blend = Weights {
        joints: [0, 0, 1, 0],
        values: [1., 0., 3., 0.],
    };
    let mut skin = rig.bind(triangle(), vec![blend; 3]).unwrap();
    let other = skin.clone();
    pose.set_local(1, link(X, 90.)).unwrap();
    for _ in 0..3 {
        let mesh = skin.deform(&mut pose).unwrap();
        let a = mesh.verts[0];
        near(a.p, v(1.25, 0.75, 0.));
        near(a.n, v(-0.5, 1., 0.).norm());
        assert_eq!(a.tint, other.mesh().verts[0].tint);
        assert_eq!(a.uv, [0.4, 0.2]);
        assert_eq!(a.style, 1.);
        assert_eq!(mesh.indices, [0, 1, 2]);
    }
    near(other.mesh().verts[0].p, X * 2.);
    pose.reset();
    near(skin.deform(&mut pose).unwrap().verts[0].p, X * 2.);
}

#[test]
fn four_influences_and_inverse_transpose_normals() {
    let rig = Skeleton::new([(None, Transform::default()); 4]).unwrap();
    let mut pose = rig.pose();
    let weight = Weights {
        joints: [0, 1, 2, 3],
        values: [1., 2., 3., 4.],
    };
    let mut skin = rig.bind(triangle(), vec![weight; 3]).unwrap();
    for i in 0..4 {
        pose.set_local(
            i,
            Transform {
                scale: v(2., 1., 4.),
                ..Transform::at(Y * i as f32)
            },
        )
        .unwrap();
    }
    let a = skin.deform(&mut pose).unwrap().verts[0];
    near(a.p, v(4., 2., 0.));
    near(a.n, v(0.5, 1., 0.).norm());
}

#[test]
fn loop_fills_key_gap_and_handles_reverse_time() {
    let rig = chain();
    let mut pose = rig.pose();
    let clip = rig
        .clip(
            4.,
            Playback::Loop,
            [(
                0,
                vec![(1., Transform::at(ZERO)), (3., Transform::at(X * 2.))],
            )],
        )
        .unwrap();
    for (seconds, x) in [
        (-0.5, 1.5),
        (0., 1.),
        (0.5, 0.5),
        (1., 0.),
        (2., 1.),
        (3., 2.),
        (4., 1.),
        (8.5, 0.5),
    ] {
        pose.sample(&clip, seconds).unwrap();
        near(pose.locals()[0].translation, X * x);
        near(pose.locals()[1].translation, X);
    }
}

#[test]
fn once_clamps_and_slerp_takes_the_short_arc() {
    let rig = chain();
    let mut pose = rig.pose();
    let clip = rig
        .clip(
            1.,
            Playback::Once,
            [(0, vec![(0.25, link(ZERO, 170.)), (0.75, link(X, -170.))])],
        )
        .unwrap();
    pose.sample(&clip, -1.).unwrap();
    near(pose.locals()[0].translation, ZERO);
    pose.sample(&clip, 0.5).unwrap();
    near(pose.locals()[0].rotation.rotate(X), -X);
    pose.sample(&clip, 1.2).unwrap();
    near(pose.locals()[0].translation, X);
}

#[test]
fn crossfade_is_local_with_independent_clocks() {
    let rig = chain();
    let mut pose = rig.pose();
    let a = rig
        .clip(
            1.,
            Playback::Loop,
            [(0, vec![(0., link(ZERO, 0.)), (1., link(X, 90.))])],
        )
        .unwrap();
    let b = rig
        .clip(
            1.,
            Playback::Once,
            [(0, vec![(0., link(ZERO, 45.)), (1., link(Y, 135.))])],
        )
        .unwrap();
    pose.blend((&a, 1.5), (&b, 2.), 0.5).unwrap();
    let root = X * 0.25 + Y * 0.5;
    near(pose.locals()[0].translation, root);
    near(pose.matrices().unwrap()[2].column(3), root + Y * 2.);
}

#[test]
fn invalid_hierarchy_keyframes_and_samples_are_rejected() {
    assert!(Skeleton::new([]).is_err());
    assert!(Skeleton::new([(Some(0), Transform::at(X))]).is_err());
    let zero_rotation = Quat { xyz: ZERO, w: 0. };
    assert!(Skeleton::new([(
        None,
        Transform {
            rotation: zero_rotation,
            ..Default::default()
        }
    )])
    .is_err());
    let rig = chain();
    let t = Transform::default();
    let mut pose = rig.pose();
    assert!(pose.set_local(0, Transform { scale: ZERO, ..t }).is_err());
    assert!(pose.set_local(3, t).is_err());
    assert!(rig.clip(0., Playback::Loop, []).is_err());
    assert!(rig.clip(1., Playback::Once, [(3, vec![(0., t)])]).is_err());
    assert!(rig
        .clip(1., Playback::Once, [(0, vec![(0., t)]), (0, vec![(0., t)])])
        .is_err());
    for seconds in [0., 0.1, 1.2, f32::NAN] {
        assert!(rig
            .clip(1., Playback::Loop, [(0, vec![(0.1, t), (seconds, t)])])
            .is_err());
    }
    let a = rig.clip(1., Playback::Once, []).unwrap();
    assert!(pose.sample(&a, f32::NAN).is_err());
    assert!(pose.blend((&a, 0.), (&a, 0.), f32::INFINITY).is_err());
    let mut foreign = chain().pose();
    assert!(foreign.sample(&a, 0.).is_err());
    let mut skin = rig.bind(triangle(), vec![Weights::rigid(0); 3]).unwrap();
    assert!(skin.deform(&mut foreign).is_err());
}

#[test]
fn invalid_vertices_indices_and_weights_are_rejected() {
    let rig = chain();
    for w in [
        Weights::rigid(3),
        Weights::pair(0, 1, -1.),
        Weights::pair(0, 1, f32::NAN),
        Weights {
            joints: [0; 4],
            values: [0.; 4],
        },
    ] {
        assert!(rig.bind(triangle(), vec![w; 3]).is_err());
    }
    let w = Weights::rigid(0);
    assert!(rig.bind(triangle(), vec![w; 2]).is_err());
    let mut bad = triangle();
    bad.indices[1] = 7;
    assert!(rig.bind(bad, vec![w; 3]).is_err());
    let mut bad = triangle();
    bad.verts[0].n = ZERO;
    assert!(rig.bind(bad, vec![w; 3]).is_err());
    let mut bad = triangle();
    bad.verts[1].p.x = f32::NAN;
    assert!(rig.bind(bad, vec![w; 3]).is_err());
}
