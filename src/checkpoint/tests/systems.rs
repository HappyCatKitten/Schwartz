use super::*;
use crate::constraints::{Anchor, Cloth, ClothConfig, Drive, JointDesc, VehicleConfig};

fn arena(y: f32) -> Scene {
    let mut scene = Scene::blank(STAGE, 7);
    scene.camera = Camera::new(v(12., 2., 6.), Y, 68.);
    scene
        .spawn(Actor {
            body: DYNAMIC,
            mass: 1200.,
            size: v(1.7, 0.28, 3.8),
            ..Actor::new(BOX, Y * y)
        })
        .unwrap();
    for i in 0..6 {
        let p = v(8. + i as f32 * 2., 2., 0.);
        scene
            .spawn(Actor {
                body: DYNAMIC,
                size: v(0.3, 0.4, 0.3),
                ..Actor::new(BOX, p)
            })
            .unwrap();
    }
    scene
}

fn fabric() -> Cloth {
    Cloth::grid(
        v(8., 3., 0.),
        v(0.12, 0., 0.02),
        v(0.01, -0.13, 0.),
        7,
        9,
        ClothConfig::default(),
    )
    .unwrap()
}

fn setup(s: &Scene) -> Game {
    let mut g = Game::new(s, &[], false);
    let p = &mut g.physics;
    let c = VehicleConfig::default();
    let v1 = p.add_vehicle(1, c).unwrap();
    p.constraints.vehicles.remove(v1);
    let v2 = p.add_vehicle(1, c).unwrap();
    p.constraints
        .vehicles
        .get_mut(v2)
        .unwrap()
        .set_input(Drive {
            throttle: 0.72,
            steer: -0.31,
            brake: 0.,
        })
        .unwrap();
    let c1 = p.add_cloth(fabric()).unwrap();
    p.constraints.cloths.remove(c1);
    let c2 = p.add_cloth(fabric()).unwrap();
    p.pin_cloth(c2, 0, Anchor::new(2, Y)).unwrap();
    p.pin_cloth(c2, 6, Anchor::world(v(8.72, 3., 0.12)))
        .unwrap();
    p.constraints
        .cloths
        .get_mut(c2)
        .unwrap()
        .set_wind(X + Z * 3.)
        .unwrap();
    p.constraints
        .cloths
        .get_mut(c2)
        .unwrap()
        .impulse(14, Y * 0.001)
        .unwrap();
    let bodies = |i: usize| Anchor::new(i, Y * 0.42);
    let anchors = |i: usize| Anchor::world(v(8. + (i - 2) as f32 * 2., 2.42, 0.));
    let unused = p.add_joint(JointDesc::ball(bodies(2), anchors(2))).unwrap();
    p.constraints.joints.remove(unused);
    for desc in [
        JointDesc::hinge(bodies(2), anchors(2), Z),
        JointDesc::ball(bodies(3), anchors(3)),
        JointDesc::distance(bodies(4), anchors(4), 0.55),
        JointDesc::rope(bodies(5), anchors(5), 0.7),
        JointDesc::weld(bodies(6), anchors(6)).breakable_torque(2000.),
    ] {
        p.add_joint(desc).unwrap();
    }
    p.bodies[2].spin = Z * 1.6;
    p.bodies[3].velocity = X * 0.85;
    for _ in 0..90 {
        g.tick(s, STEP, Input::default());
    }
    let id = g
        .physics
        .add_joint(JointDesc::ball(bodies(7), anchors(7)).breakable(0.001))
        .unwrap();
    g.tick(s, STEP, Input::default());
    assert!(g.physics.constraints.joints.get(id).unwrap().broken());
    assert_eq!(g.physics.constraints.breaks.len(), 1);
    g
}

#[test]
fn dynamic_vehicle_fabric_rest_frames_and_broken_joint_continue_exactly() {
    let s = arena(0.65);
    let mut a = setup(&s);
    let bytes = save(&s, &a, None, b"payload").unwrap();
    assert_eq!(bytes[36], 1);
    let loaded = restore(&s, &[], None, &bytes).unwrap();
    assert_eq!(loaded.user, b"payload");
    let mut b = loaded.game;
    assert_eq!(bytes, save(&s, &b, None, &loaded.user).unwrap());
    assert_eq!(a.physics.constraints.breaks, b.physics.constraints.breaks);
    let axles = b.physics.constraints.vehicles.get(2).unwrap().wheels();
    assert!(axles
        .iter()
        .any(|w| w.contact.is_some() && w.compression > 0. && w.load > 0.));
    for i in 0..180 {
        for g in [&mut a, &mut b] {
            if i == 40 {
                g.physics.constraints.joints.get_mut(7).unwrap().repair();
                g.physics
                    .constraints
                    .vehicles
                    .get_mut(2)
                    .unwrap()
                    .set_input(Drive {
                        brake: 0.65,
                        throttle: 0.,
                        steer: 0.,
                    })
                    .unwrap();
                g.physics.unpin_cloth(2, 6).unwrap();
            }
            g.tick(&s, STEP, Input::default());
        }
        assert_eq!(a.physics.bodies, b.physics.bodies);
        let (x, y) = (&a.physics.constraints, &b.physics.constraints);
        assert_eq!(x.breaks, y.breaks);
        assert_eq!(
            x.vehicles.get(2).unwrap().wheels(),
            y.vehicles.get(2).unwrap().wheels()
        );
        let (cloth, copy) = (x.cloths.get(2).unwrap(), y.cloths.get(2).unwrap());
        assert_eq!(cloth.positions(), copy.positions());
        assert_eq!(cloth.velocities(), copy.velocities());
        assert_eq!(cloth.normals(), copy.normals());
        assert_eq!(cloth.anchors(), copy.anchors());
        assert_eq!(cloth.max_strain(), copy.max_strain());
    }
    assert_eq!(
        save(&s, &a, None, &[]).unwrap(),
        save(&s, &b, None, &[]).unwrap()
    );
    assert_eq!(b.physics.add_cloth(fabric()).unwrap(), 3);
    b.physics.constraints.vehicles.remove(2);
    assert_eq!(
        b.physics.add_vehicle(1, VehicleConfig::default()).unwrap(),
        3
    );
}

#[test]
fn removed_constraint_ids_are_not_recycled_after_load() {
    let s = scene();
    let mut g = Game::new(&s, &[], false);
    let joint = JointDesc::rope(Anchor::new(1, ZERO), Anchor::world(Y), 2.);
    let id = g.physics.add_joint(joint).unwrap();
    g.physics.constraints.joints.remove(id);
    let saved = save(&s, &g, None, &[]).unwrap();
    let mut fresh = restore(&s, &[], None, &saved).unwrap().game;
    assert!(fresh.physics.constraints.joints.get(id).is_none());
    assert_eq!(fresh.physics.add_joint(joint).unwrap(), id + 1);
}

#[test]
fn streamed_tyre_contact_is_resolved_by_surface_identity() {
    let s = arena(1.62);
    let mut g = Game::new(&s, &[], false);
    let mut src = stream(0.);
    src.update(g.camera().pos);
    g.sync_partition(&src);
    let id = g.physics.add_vehicle(1, VehicleConfig::default()).unwrap();
    for i in 0..120 {
        g.tick(
            &s,
            STEP,
            Input {
                throw_ball: i == 40,
                ..Default::default()
            },
        );
    }
    let old = g.physics.constraints.vehicles.get(id).unwrap().wheels()[0];
    assert!(g
        .physics
        .partition_bodies()
        .contains(&old.contact.unwrap().body));
    let bytes = save(&s, &g, Some(&src), &[]).unwrap();
    let mut dst = stream(0.);
    let copy = restore(&s, &[], Some(&mut dst), &bytes).unwrap().game;
    let new = copy.physics.constraints.vehicles.get(id).unwrap().wheels()[0];
    assert_eq!(new.compression, old.compression);
    assert_eq!(new.spin, old.spin);
    assert_eq!(new.load, old.load);
    assert_eq!(new.contact.unwrap().point, old.contact.unwrap().point);
    assert!(copy
        .physics
        .partition_bodies()
        .contains(&new.contact.unwrap().body));
    assert_ne!(new.contact.unwrap().body, old.contact.unwrap().body);
    assert_eq!(save(&s, &copy, Some(&dst), &[]).unwrap(), bytes);
}

#[test]
fn forged_constraint_counts_anchors_and_fabric_geometry_are_rejected() {
    let s = scene();
    let mut g = Game::new(&s, &[], false);
    let start = save(&s, &g, None, &[]).unwrap().len();
    g.physics
        .add_joint(JointDesc::ball(Anchor::new(1, ZERO), Anchor::world(Y)))
        .unwrap();
    let joint = save(&s, &g, None, &[]).unwrap();
    for (offset, n) in [
        (0, 0),
        (4, 4097),
        (8, 0),
        (8, u32::MAX),
        (12, 999),
        (28, 1),
        (44, 99),
        (48, (-2.0f32).to_bits()),
        (56, 3),
        (72, 0),
        (76, 0),
    ] {
        let mut bad = joint.clone();
        replace(&mut bad, start + offset, n);
        assert!(
            restore(&s, &[], None, &bad).is_err(),
            "accepted joint offset {offset}"
        );
    }
    let mut g = Game::new(&s, &[], false);
    let id = g.physics.add_cloth(fabric()).unwrap();
    g.physics.pin_cloth(id, 0, Anchor::world(Y)).unwrap();
    let cloth = save(&s, &g, None, &[]).unwrap();
    for (offset, n) in [
        (20, 65),
        (28, u32::MAX),
        (32, 1),
        (36, f32::INFINITY.to_bits()),
        (72, 0),
        (100, 0),
        (104, 100),
        (120, 65535),
        (124, f32::NAN.to_bits()),
        (148, 2),
        (152, u32::MAX),
    ] {
        let mut bad = cloth.clone();
        replace(&mut bad, start + offset, n);
        assert!(
            restore(&s, &[], None, &bad).is_err(),
            "accepted cloth offset {offset}"
        );
    }
    let mut g = Game::new(&s, &[], false);
    g.physics.add_vehicle(1, VehicleConfig::default()).unwrap();
    let car = save(&s, &g, None, &[]).unwrap();
    for (offset, n) in [
        (12, 513),
        (20, 0),
        (24, 0),
        (72, 4f32.to_bits()),
        (96, f32::NAN.to_bits()),
        (136, 3),
    ] {
        let mut bad = car.clone();
        replace(&mut bad, start + offset, n);
        assert!(
            restore(&s, &[], None, &bad).is_err(),
            "accepted vehicle offset {offset}"
        );
    }
}

#[test]
fn excessive_cloth_solver_budget_fails_on_save_and_load() {
    let s = scene();
    let mut g = Game::new(&s, &[], false);
    let start = save(&s, &g, None, &[]).unwrap().len();
    let make = |substeps, iterations| {
        Cloth::grid(
            Y,
            X * 0.1,
            Z * 0.1,
            80,
            80,
            ClothConfig {
                substeps,
                iterations,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let id = g.physics.add_cloth(make(8, 16)).unwrap();
    assert!(save(&s, &g, None, &[]).is_err());
    g.physics.constraints.cloths.remove(id);
    g.physics.add_cloth(make(2, 5)).unwrap();
    let mut bytes = save(&s, &g, None, &[]).unwrap();
    replace(&mut bytes, start + 100, 8);
    replace(&mut bytes, start + 104, 16);
    assert!(restore(&s, &[], None, &bytes).is_err());
}
