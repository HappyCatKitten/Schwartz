use super::*;
use crate::terrain::VOID;

fn close(a: V3, b: V3) {
    assert!((a - b).len() < 3e-5, "{a:?} versus {b:?}");
}

fn base() -> (Pose, Transform, [RagdollPart; 2]) {
    let pose = Skeleton::new([
        (
            None,
            Transform {
                rotation: Quat::axis(Y, 0.64),
                scale: ONE * 1.15,
                translation: X * 0.1,
            },
        ),
        (
            Some(0),
            Transform {
                rotation: Quat::axis(Z, 0.24),
                ..Transform::at(Y * 1.6)
            },
        ),
        (
            Some(1),
            Transform {
                rotation: Quat::axis(Y, -1.7),
                ..Transform::at(-Y * 0.15)
            },
        ),
        (
            Some(2),
            Transform {
                rotation: Quat::axis(X, -0.5),
                ..Transform::at(-Y * 0.35)
            },
        ),
    ])
    .unwrap()
    .pose();
    let model = Transform {
        translation: v(-3., 0.4, 1.3),
        rotation: Quat::axis(Y, -0.68),
        scale: ONE * 1.36,
    };
    let mut child = RagdollPart::new(3, -Y * 0.12, Shape::Box(v(0.06, 0.16, 0.05)), 1.6);
    child.rotation = Quat::axis(Y, 0.87);
    let mut root = RagdollPart::new(1, -Y * 0.13, Shape::Sphere(0.145), 3.);
    root.rotation = Quat::axis(Z, -0.3);
    (pose, model, [child, root])
}

#[test]
fn parent_relative_handoff_preserves_helpers_and_physical_offsets() {
    let (mut pose, model, parts) = base();
    let local = pose.locals().to_vec();
    let mut rag = Ragdoll::new(&pose, model, &parts).unwrap();
    assert!(rag.body(0).is_none());
    assert!(rag.body(2).is_none());
    assert!(rag.connection(1).is_none());
    assert!(rag.connection(3).is_some());
    let mut before = [ZERO; 4];
    for (j, p) in before.iter_mut().enumerate() {
        *p = model.matrix().transform(pose.joint_position(j).unwrap());
    }
    let velocity = v(-2., -1., 3.);
    rag.set_velocity(velocity).unwrap();
    let terrain = Ground::new(VOID, 0);
    for _ in 0..18 {
        rag.step(&terrain, 0.);
    }
    rag.write_pose(&mut pose, 0.).unwrap();
    assert_eq!(pose.locals(), local);
    rag.write_pose(&mut pose, 1.).unwrap();
    assert_eq!(pose.locals()[0], local[0]);
    assert_eq!(pose.locals()[2], local[2]);
    assert_eq!(pose.locals()[3].translation, local[3].translation);
    let body = &rag.physics().bodies[rag.body(1).unwrap()];
    let movement = body.p + body.q.rotate(rag.link(1).unwrap().pivot) - before[1];
    // Integrator damping causes slight decay.
    assert!((movement - velocity * (18. * STEP)).len() < 0.03);
    for (j, p) in before.iter().enumerate().skip(1) {
        close(
            model.matrix().transform(pose.joint_position(j).unwrap()),
            *p + movement,
        );
    }
    for part in parts {
        let b = &rag.physics().bodies[rag.body(part.joint).unwrap()];
        let joint = model.rotation * pose.joint_rotation(part.joint).unwrap() * part.rotation;
        close(joint.rotate(Z), b.q.rotate(Z));
    }
}

#[test]
fn angular_stops_resist_sustained_spin_away_from_reference() {
    let pose = Skeleton::new([(None, Transform::at(Y)), (Some(0), Transform::at(-Y * 0.6))])
        .unwrap()
        .pose();
    let ground = Ground::new(VOID, 0);
    for sign in [-1., 1.] {
        let part = RagdollPart::new(1, ZERO, Shape::Sphere(0.1), 1.);
        for (limit, cap) in [
            (
                part.hinge(X, -0.23, 0.39),
                if sign > 0. { 0.39 } else { 0.23 },
            ),
            (part.ball(0.36), 0.36),
            (part.fixed(), 0.),
        ] {
            let root = RagdollPart::new(0, ZERO, Shape::Sphere(0.16), 6.);
            let mut rag = Ragdoll::new(&pose, Transform::default(), &[root, limit]).unwrap();
            let a = rag.body(1).unwrap();
            let b = rag.body(0).unwrap();
            let mut peak = 0f32;
            for _ in 0..180 {
                rag.physics_mut().bodies[a].spin += X * (sign * 0.83);
                rag.step(&ground, 0.);
                let bodies = &rag.physics().bodies;
                let q = bodies[b].q.conjugate() * bodies[a].q;
                let angle = 2. * (q.xyz.x * q.w.signum()).atan2(q.w.abs());
                peak = peak.max(sign * angle);
            }
            assert!(
                (peak - cap).abs() < 0.025,
                "{sign} {:?} peak {peak} vs {cap}",
                limit.articulation
            );
        }
    }
}

#[test]
fn broken_joint_uses_independent_world_position_and_can_blend_out() {
    let (mut pose, model, parts) = base();
    let mut rag = Ragdoll::new(&pose, model, &parts).unwrap();
    let joint = rag.connection(3).unwrap();
    let body = rag.body(3).unwrap();
    rag.physics_mut()
        .constraints
        .joints
        .get_mut(joint)
        .unwrap()
        .set_limits(0.01, f32::INFINITY)
        .unwrap();
    rag.physics_mut().bodies[body].velocity = X * 2.;
    let ground = Ground::new(VOID, 0);
    for _ in 0..30 {
        rag.step(&ground, 0.);
    }
    assert!(rag
        .physics()
        .constraints
        .joints
        .get(joint)
        .unwrap()
        .broken());
    let part = &rag.physics().bodies[body];
    let expected = part.p + part.q.rotate(rag.link(3).unwrap().pivot);
    let bind = pose.locals()[3].translation;
    rag.write_pose(&mut pose, 1.).unwrap();
    close(
        model.matrix().transform(pose.joint_position(3).unwrap()),
        expected,
    );
    let target = pose.locals()[3].translation;
    assert!((bind - target).len() > 0.1);
    pose.reset();
    rag.write_pose(&mut pose, 0.5).unwrap();
    close(pose.locals()[3].translation, (bind + target) * 0.5);
}

#[test]
fn reject_invalid_skeletons_colliders_and_weights() {
    let (mut pose, model, [part, other]) = base();
    let rejects = |parts: &[RagdollPart]| Ragdoll::new(&pose, model, parts).is_err();
    assert!(rejects(&[]));
    assert!(rejects(&[part, part]));
    assert!(rejects(&[part.ball(3.2)]));
    assert!(rejects(&[part.hinge(ZERO, -1., 2.)]));
    assert!(rejects(&[part.hinge(X, -1., -0.1)]));
    assert!(rejects(&[RagdollPart { mass: 0., ..part }]));
    assert!(rejects(&[RagdollPart {
        shape: Shape::Sphere(-1.),
        ..part
    }]));
    assert!(rejects(&[RagdollPart { joint: 99, ..part }]));
    assert!(Ragdoll::new(
        &pose,
        Transform {
            scale: ONE + X,
            ..model
        },
        &[part]
    )
    .is_err());
    let mut rag = Ragdoll::new(&pose, model, &[part, other]).unwrap();
    assert!(rag.set_velocity(X * f32::INFINITY).is_err());
    assert!(rag.write_pose(&mut pose, 1.01).is_err());
    assert!(rag.write_pose(&mut base().0, 0.5).is_err());
    let forest = Skeleton::new([(None, Transform::at(Y)), (None, Transform::at(-Y))])
        .unwrap()
        .pose();
    assert!(Ragdoll::new(&forest, model, &[RagdollPart { joint: 0, ..part }, other]).is_err());
}

#[test]
fn breakable_weld_measures_angular_reaction_before_restoring_spin() {
    let (pose, model, [part, root]) = base();
    let mut rag = Ragdoll::new(&pose, model, &[root, part.fixed()]).unwrap();
    let joint = rag.connection(3).unwrap();
    let body = rag.body(3).unwrap();
    rag.physics_mut()
        .constraints
        .joints
        .get_mut(joint)
        .unwrap()
        .set_limits(f32::INFINITY, 0.001)
        .unwrap();
    rag.physics_mut().bodies[body].spin = X * 8.;
    rag.step(&Ground::new(VOID, 0), 0.);
    assert!(rag
        .physics()
        .constraints
        .joints
        .get(joint)
        .unwrap()
        .broken());
}
