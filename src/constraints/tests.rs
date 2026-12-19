use super::*;
use crate::{physics::STATIC, terrain::STAGE};

fn shape(p: V3, shape: Shape, mass: f32) -> Body {
    Body::new(
        if mass == 0. { STATIC } else { 1 },
        p,
        Quat::IDENTITY,
        shape,
        mass,
    )
}

fn ball(p: V3) -> Body {
    shape(p, Shape::Sphere(0.1), 1.)
}
fn plane() -> Ground {
    Ground::new(STAGE, 0)
}
fn empty() -> Ground {
    Ground::new(VOID, 0)
}

fn step(w: &mut Physics, g: &Ground, ticks: usize) {
    for _ in 0..ticks {
        w.step(g, 9.81);
    }
}

#[test]
fn cast_segment_selects_first_enabled_hit_including_endpoints() {
    let mut w = Physics::new();
    let g = plane();
    let slope = Quat::axis(Z, 0.25);
    let box_id = w.add(Body::new(STATIC, Y, slope, Shape::Box(v(2., 0.25, 1.)), 0.));
    let sphere = w.add(shape(Y * 3., Shape::Sphere(0.5), 1.));
    let origin = Y * 4.;
    let hit = w.cast_ray(&g, origin, -Y * 4., 0.5, None).unwrap();
    assert_eq!(hit.body, sphere);
    assert_eq!(hit.normal, Y);
    assert_eq!(hit.point, Y * 3.5);
    assert!(w.cast_ray(&g, origin, -Y, 0.499, None).is_none());
    let inclined = w.cast_ray(&g, origin, -Y, 4., Some(sphere)).unwrap();
    assert_eq!(inclined.body, box_id);
    assert!(inclined.normal.dot(slope.rotate(Y)) > 0.99999);
    assert!(((inclined.point - Y).dot(inclined.normal) - 0.25).abs() < 2e-6);
    w.bodies[sphere].enabled = false;
    assert_eq!(w.cast_ray(&g, origin, -Y, 20., None), Some(inclined));
    assert_eq!(
        w.cast_ray(&g, origin, -Y, 4., Some(box_id)).unwrap().body,
        0
    );
    assert!(w.cast_ray(&empty(), origin, -Y, 4., Some(box_id)).is_none());
    assert_eq!(w.cast_ray(&g, Y, X, 0., None).unwrap().distance, 0.);
    assert!(w.cast_ray(&g, origin, ZERO, 4., None).is_none());
    assert!(w.cast_ray(&g, origin, -Y, f32::INFINITY, None).is_none());
    assert!(w.cast_ray(&g, origin, X * f32::NAN, 1., None).is_none());
}

#[test]
fn sphere_tangent_box_parallel_and_shared_surface_order() {
    let g = empty();
    let mut w = Physics::new();
    let ball = w.add(shape(ZERO, Shape::Sphere(1.), 0.));
    let block = w.add(shape(ZERO, Shape::Box(ONE), 0.));
    assert_eq!(
        w.cast_ray(&g, X + Y * 2., -Y, 3., Some(block))
            .unwrap()
            .normal,
        X
    );
    assert!(w.cast_ray(&g, X * 1.001 + Y * 2., -Y, 3., None).is_none());
    assert_eq!(w.cast_ray(&g, X * 2., -X, 1., None).unwrap().body, ball);
    assert_eq!(w.cast_ray(&g, ZERO, Y, 1., None).unwrap().normal, -Y);
    assert!(w.cast_ray(&g, X * 2., X, 5., None).is_none());
}

#[test]
fn pendulum_and_slack_rope_respect_their_different_limits() {
    let g = empty();
    let mut w = Physics::new();
    let bob = w.add(ball(X));
    let axis = Anchor::world(ZERO);
    let anchor = Anchor::new(bob, ZERO);
    let rope = w.add_joint(JointDesc::rope(anchor, axis, 2.)).unwrap();
    step(&mut w, &g, 12);
    assert_eq!(w.constraints.joints.get(rope).unwrap().impulse(), 0.);
    assert_eq!(w.bodies[bob].p.x, 1.);
    assert!(w.bodies[bob].p.y < 0.);
    let mut taut = false;
    for _ in 0..450 {
        w.step(&g, 9.81);
        taut |= w.constraints.joints.get(rope).unwrap().impulse() > 0.01;
        assert!(w.bodies[bob].p.len() < 2.08);
    }
    assert!(taut);
    assert!(w.constraints.joints.remove(rope).is_some());
    w.bodies[bob] = ball(X);
    let rod = w.add_joint(JointDesc::distance(axis, anchor, 1.)).unwrap();
    assert!(rod > rope && w.constraints.joints.get(rope).is_none());
    let mut moved = false;
    for _ in 0..1800 {
        w.step(&g, 9.81);
        moved |= w.bodies[bob].p.x < -0.75;
        assert!((w.bodies[bob].p.len() - 1.).abs() < 0.011);
    }
    assert!(moved);
}

#[test]
fn rod_transfers_impulses_between_two_masses_and_preserves_momentum() {
    let mut w = Physics::new();
    let a = w.add(ball(-X));
    let b = w.add(shape(X, Shape::Sphere(0.2), 3.));
    w.bodies[a].velocity = -X * 4.;
    w.bodies[b].sleep = 50;
    w.add_joint(JointDesc::distance(
        Anchor::new(a, ZERO),
        Anchor::new(b, ZERO),
        2.,
    ))
    .unwrap();
    let g = empty();
    for _ in 0..90 {
        w.step(&g, 0.);
    }
    let final_mass_velocity = w.bodies[a].velocity + 3. * w.bodies[b].velocity;
    assert!((final_mass_velocity + X * (4. * 0.9996f32.powi(90))).len() < 1e-4);
    assert!(((w.bodies[b].p - w.bodies[a].p).len() - 2.).abs() < 1e-5);
    assert!(w.bodies[b].velocity.x < -0.9);
}

#[test]
fn angular_rows_lock_only_forbidden_axes_and_keep_weld_reference_orientation() {
    let mut w = Physics::new();
    let g = empty();
    let id = w.add(shape(X * 0.75, Shape::Box(v(0.74, 0.8, 0.08)), 15.));
    let local = Anchor::new(id, -X * 0.75);
    let joint = w
        .add_joint(JointDesc::hinge(local, Anchor::world(ZERO), Y))
        .unwrap();
    w.bodies[id].spin = v(2., -4., 1.);
    for _ in 0..135 {
        w.step(&g, 9.81);
    }
    assert!(local.position(&w).unwrap().len() < 0.01);
    assert!(w.bodies[id].axes[1].dot(Y) > 0.9999);
    assert!(w.bodies[id].axes[0].dot(X) < 0.6);
    assert!(w.bodies[id].spin.y.abs() > 0.2);
    w.constraints.joints.remove(joint).unwrap();
    let old = w.bodies[id].q;
    let pivot = Anchor::world(w.bodies[id].p);
    w.add_joint(JointDesc::weld(Anchor::new(id, ZERO), pivot))
        .unwrap();
    w.bodies[id].spin = v(3., 7., -4.);
    step(&mut w, &g, 180);
    let delta = w.bodies[id].q * old.conjugate();
    assert!(delta.xyz.len() < 1e-5);
    assert!((w.bodies[id].p - pivot.local).len() < 0.006);
}

#[test]
fn fracture_is_vector_limited_preserves_excess_momentum_and_fires_once() {
    let mut w = Physics::new();
    let g = empty();
    let id = w.add(ball(ZERO));
    let joint = w
        .add_joint(JointDesc::ball(Anchor::new(id, ZERO), Anchor::world(ZERO)).breakable(2.))
        .unwrap();
    let direction = v(1., -2., 3.).norm();
    w.bodies[id].velocity = direction * 8.;
    w.step(&g, 0.);
    let [event] = w.constraints.breaks[..] else {
        panic!("expected exactly one fracture")
    };
    assert_eq!(event.joint, joint);
    assert!((event.impulse - 2.).abs() < 1e-5);
    assert!((w.bodies[id].velocity - direction * (8. * 0.9996 - 2.)).len() < 1e-5);
    w.step(&g, 0.);
    assert!(w.constraints.breaks.is_empty());
    let joint = w.constraints.joints.get_mut(joint).unwrap();
    assert!(joint.broken());
    joint.set_limits(20., f32::INFINITY).unwrap();
    joint.repair();
    for _ in 0..90 {
        w.step(&g, 0.);
    }
    assert!(w.bodies[id].p.len() < 1e-5);
    assert!(w.constraints.breaks.is_empty());
}

#[test]
fn torque_failure_and_disabled_body_do_not_leave_stale_rows() {
    let g = empty();
    let mut w = Physics::new();
    let id = w.add(shape(ZERO, Shape::Sphere(0.5), 10.));
    let joint = w
        .add_joint(JointDesc::weld(Anchor::new(id, ZERO), Anchor::world(ZERO)).breakable_torque(2.))
        .unwrap();
    w.step(&g, 0.);
    w.bodies[id].spin = Z * 5.;
    w.bodies[id].enabled = false;
    w.step(&g, 0.);
    assert_eq!(w.bodies[id].spin, Z * 5.);
    assert!(w.constraints.breaks.is_empty());
    w.bodies[id].enabled = true;
    w.step(&g, 0.);
    let event = w.constraints.breaks[0];
    assert_eq!(event.joint, joint);
    assert!((event.angular_impulse - 2.).abs() < 1e-4);
    assert_eq!(event.impulse, 0.);
    assert!(w.bodies[id].spin.z > 2.);
    assert!(w.constraints.joints.get(joint).unwrap().broken());
}

#[test]
fn real_collision_can_break_a_pin_inside_the_shared_contact_solver() {
    let mut w = Physics::new();
    let g = empty();
    let weight = w.add(shape(ZERO, Shape::Box(ONE * 0.3), 3.));
    let shot = w.add(ball(-X));
    w.bodies[shot].velocity = X * 10.;
    let pin = w
        .add_joint(JointDesc::ball(Anchor::new(weight, ZERO), Anchor::world(ZERO)).breakable(1.))
        .unwrap();
    for _ in 0..30 {
        w.step(&g, 0.);
        if let Some(hit) = w.constraints.breaks.first() {
            assert_eq!(hit.joint, pin);
            assert!(w.contact_count() > 0 && w.strongest_impact > 8.);
            assert!(w.bodies[weight].velocity.x > 0.2);
            return;
        }
    }
    panic!("expected impact to break joint");
}

fn car(y: f32) -> (Physics, usize, u32) {
    let mut w = Physics::new();
    let b = w.add(shape(Y * y, Shape::Box(v(0.92, 0.28, 2.1)), 1200.));
    let c = w.add_vehicle(b, VehicleConfig::default()).unwrap();
    (w, b, c)
}

fn drive(w: &mut Physics, c: u32, throttle: f32, brake: f32, steer: f32) {
    w.constraints
        .vehicles
        .get_mut(c)
        .unwrap()
        .set_input(Drive {
            throttle,
            brake,
            steer,
        })
        .unwrap();
}

#[test]
fn four_springs_support_weight_and_converge_to_analytical_sag() {
    let (mut w, b, c) = car(1.5);
    step(&mut w, &plane(), 360);
    let car = w.constraints.vehicles.get(c).unwrap();
    let config = car.config();
    let load = 1200. * 9.81 * 0.25;
    let compression = load / config.stiffness;
    assert!((w.bodies[b].p.y - (config.rest_length + config.radius - compression)).abs() < 0.0005);
    for wheel in car.wheels() {
        assert!((wheel.load - load).abs() < 1.);
        assert!((wheel.compression - compression).abs() < 0.0001);
        assert!(wheel.contact.is_some_and(|hit| hit.body == 0));
        assert!((wheel.center.y - config.radius).abs() < 0.0001);
    }
}

#[test]
fn throttle_brake_and_reverse_depend_on_contact_and_available_grip() {
    let (mut w, b, c) = car(0.6);
    let floor = plane();
    drive(&mut w, c, 1., 0., 0.);
    for _ in 0..30 {
        w.step(&empty(), 0.);
    }
    assert_eq!(w.bodies[b].velocity, ZERO);
    assert!(w
        .constraints
        .vehicles
        .get(c)
        .unwrap()
        .wheels()
        .iter()
        .all(|wheel| wheel.contact.is_none() && wheel.load == 0.));
    step(&mut w, &floor, 260);
    let car = w.constraints.vehicles.get(c).unwrap();
    assert!(car.speed() > 19. && w.bodies[b].p.z < -28.);
    assert!(car.wheels()[0].spin > 55.);
    assert!(car.wheels()[0].load < car.wheels()[2].load);
    let before = w.bodies[b].p.z;
    drive(&mut w, c, 0., 1., 0.);
    step(&mut w, &floor, 360);
    assert!(w.constraints.vehicles.get(c).unwrap().speed().abs() < 0.01);
    assert!(before - w.bodies[b].p.z < 24.);
    drive(&mut w, c, -0.75, 0., 0.);
    step(&mut w, &floor, 120);
    assert!(w.constraints.vehicles.get(c).unwrap().speed() < -6.);
    assert!(w.constraints.vehicles.get(c).unwrap().wheels()[2].spin < -15.);
}

#[test]
fn steering_turns_chassis_with_ackermann_angles_and_tracks_a_moving_platform() {
    let (mut w, b, c) = car(0.6);
    drive(&mut w, c, 0.6, 0., 0.4);
    step(&mut w, &plane(), 180);
    let wheels = w.constraints.vehicles.get(c).unwrap().wheels();
    assert!(wheels[1].steer > wheels[0].steer && wheels[0].steer > 0.);
    assert_eq!(wheels[2].steer, 0.);
    assert!(w.bodies[b].p.x > 2. && w.bodies[b].p.z < -5.);
    assert!(w.bodies[b].axes[1].y > 0.98);
    let (mut w, b, c) = car(0.6);
    let platform = w.add(shape(-Y * 0.5, Shape::Box(v(12., 0.5, 12.)), 0.));
    w.bodies[platform].velocity = X * 2.;
    step(&mut w, &empty(), 100);
    assert!(w
        .constraints
        .vehicles
        .get(c)
        .unwrap()
        .wheels()
        .iter()
        .all(|wheel| wheel.contact.unwrap().body == platform));
    assert!((w.bodies[b].velocity.x - 2.).abs() < 0.1);
}

#[test]
fn suspension_actions_are_equal_and_opposite_on_dynamic_surfaces() {
    let (mut w, b, c) = car(0.55);
    let platform = w.add(shape(-Y * 0.5, Shape::Box(v(10., 0.5, 10.)), 4000.));
    drive(&mut w, c, 1., 0., 0.);
    w.step(&empty(), 0.);
    let reaction = w.bodies[platform].velocity;
    assert!(reaction.y < -0.01 && reaction.z > 0.);
    let momentum = w.bodies[b].velocity * 1200. + reaction * 4000.;
    assert!(momentum.len() < 0.001, "{momentum:?}");
}
fn cloth(p: V3, n: usize) -> Cloth {
    Cloth::grid(p, X * 0.1, Z * 0.1, n, n, ClothConfig::default()).unwrap()
}

#[test]
fn cloth_pin_tracks_rotating_body_then_releases_and_settles() {
    let mut w = Physics::new();
    let mut mast = shape(v(-0.2, 2., 0.), Shape::Sphere(0.03), 0.);
    // Use a scene body for a kinematic shape that can move between steps.
    mast.actor = 4;
    let pole = w.add(mast);
    let id = w.add_cloth(cloth(Y * 2., 7)).unwrap();
    let pin = Anchor::new(pole, X * 0.2);
    w.pin_cloth(id, 0, pin).unwrap();
    w.pin_cloth(id, 6, Anchor::world(v(0.6, 2., 0.))).unwrap();
    let floor = plane();
    for i in 0..180 {
        let b = &mut w.bodies[pole];
        b.q = Quat::axis(Y, (i as f32 * 0.02).sin() * 0.25);
        b.bounds();
        w.step(&floor, 9.81);
        let fabric = w.constraints.cloths.get(id).unwrap();
        assert_eq!(fabric.positions()[0], pin.position(&w).unwrap());
        assert_eq!(fabric.positions()[6], v(0.6, 2., 0.));
        assert!(fabric.max_strain() < 0.2);
    }
    let fabric = w.constraints.cloths.get(id).unwrap();
    assert!(fabric.positions()[45].y < 1.6);
    assert_eq!(fabric.indices().len(), 6 * 6 * 6);
    assert!(fabric.normals().iter().all(|n| (n.len() - 1.).abs() < 1e-4));
    let before = fabric.positions()[0];
    w.bodies[pole].enabled = false;
    w.bodies[pole].p = Y * 20.;
    step(&mut w, &floor, 10);
    assert_eq!(w.constraints.cloths.get(id).unwrap().positions()[0], before);
    w.unpin_cloth(id, 0).unwrap();
    w.unpin_cloth(id, 6).unwrap();
    step(&mut w, &floor, 360);
    let fabric = w.constraints.cloths.get(id).unwrap();
    assert!(fabric
        .positions()
        .iter()
        .all(|p| p.y >= fabric.config().radius - 1e-5));
    assert!(fabric.contacts() >= 7);
    assert!(fabric.positions()[0].y < 0.7);
}

#[test]
fn falling_sheet_drapes_over_sphere_and_floor_without_displacing_collider() {
    let mut w = Physics::new();
    let center = Y * 0.35;
    let sphere = w.add(shape(center, Shape::Sphere(0.33), 0.));
    let id = w.add_cloth(cloth(v(-0.7, 1.3, -0.7), 15)).unwrap();
    let g = plane();
    step(&mut w, &g, 270);
    let fabric = w.constraints.cloths.get(id).unwrap();
    assert!(fabric.contacts() > 20);
    assert!(fabric
        .positions()
        .iter()
        .all(|p| (*p - center).len() >= 0.3549 && p.y >= 0.0249));
    assert!(fabric.positions()[112].y > 0.67);
    assert!(fabric.positions()[0].y < 0.2);
    assert!(fabric.max_strain() < 0.18);
    assert_eq!(w.bodies[sphere].p, center);
}

#[test]
fn swept_cloth_particles_catch_a_thin_angled_panel() {
    let mut w = Physics::new();
    let q = Quat::axis(X, 0.2);
    w.add(Body::new(STATIC, ZERO, q, Shape::Box(v(1., 0.002, 1.)), 0.));
    let mut fabric = cloth(v(-0.1, 0.18, -0.1), 3);
    for i in 0..9 {
        fabric.impulse(i, -Y * 1.6).unwrap();
    }
    let id = w.add_cloth(fabric).unwrap();
    w.step(&empty(), 0.);
    let fabric = w.constraints.cloths.get(id).unwrap();
    for p in fabric.positions() {
        assert!(q.conjugate().rotate(*p).y >= 0.0269);
    }
}

#[test]
fn cloth_substep_count_preserves_uniform_acceleration_and_limits_stretch() {
    for substeps in [1, 2, 4, 8] {
        let mut w = Physics::new();
        let config = ClothConfig {
            damping: 0.,
            substeps,
            ..ClothConfig::default()
        };
        let mut fabric = Cloth::grid(Y * 2., X * 0.12, Z * 0.12, 3, 3, config).unwrap();
        fabric.set_wind(X * 2.).unwrap();
        let id = w.add_cloth(fabric).unwrap();
        let ticks = 36;
        step(&mut w, &empty(), ticks);
        let t = ticks as f32 * STEP;
        let predicted = Y * 2. + (X * 2. - Y * 9.81) * (0.5 * t * (t + STEP / substeps as f32));
        let fabric = w.constraints.cloths.get(id).unwrap();
        assert!(
            (fabric.positions()[0] - predicted).len() < 0.003,
            "{substeps} {:?}",
            fabric.positions()[0]
        );
        assert!(fabric.max_strain() < 0.002);
    }
}

#[test]
fn invalid_options_leave_live_state_intact() {
    let (mut w, b, c) = car(0.6);
    let origin = Anchor::world(ZERO);
    let here = Anchor::new(b, ZERO);
    assert!(w
        .add_joint(JointDesc::ball(origin, Anchor::world(X)))
        .is_err());
    assert!(w.add_joint(JointDesc::weld(here, here)).is_err());
    assert!(w.add_joint(JointDesc::hinge(here, origin, ZERO)).is_err());
    assert!(w
        .add_joint(JointDesc::distance(here, origin, f32::NAN))
        .is_err());
    assert!(w.add_joint(JointDesc::rope(here, origin, -1.)).is_err());
    assert!(w
        .add_joint(JointDesc::ball(here, origin).breakable(0.))
        .is_err());
    assert!(w
        .add_joint(JointDesc::ball(here, origin).breakable_torque(f32::NAN))
        .is_err());
    assert!(w.constraints.joints.is_empty());
    assert!(w.add_vehicle(b, VehicleConfig::default()).is_err());
    assert!(w.add_vehicle(0, VehicleConfig::default()).is_err());
    let car = w.constraints.vehicles.get_mut(c).unwrap();
    assert!(car
        .set_input(Drive {
            brake: 2.,
            ..Drive::default()
        })
        .is_err());
    assert_eq!(car.input(), Drive::default());
    let invalid = VehicleConfig {
        stiffness: f32::NAN,
        ..VehicleConfig::default()
    };
    assert!(invalid.validate().is_err());
    let config = ClothConfig::default();
    assert!(Cloth::grid(ZERO, X, X, 2, 2, config).is_err());
    assert!(Cloth::grid(ZERO, X, Y, usize::MAX, usize::MAX, config).is_err());
    assert!(Cloth::grid(ZERO, X, Y, 1, 1, config).is_err());
    assert!(Cloth::grid(
        ZERO,
        X,
        Y,
        2,
        2,
        ClothConfig {
            substeps: 0,
            ..config
        }
    )
    .is_err());
    let id = w.add_cloth(cloth(Y, 2)).unwrap();
    w.pin_cloth(id, 1, origin).unwrap();
    assert!(w.pin_cloth(id, 1, Anchor::new(9999, ZERO)).is_err());
    assert!(w.unpin_cloth(id, 4).is_err());
    let fabric = w.constraints.cloths.get_mut(id).unwrap();
    assert!(fabric.impulse(1, X).is_err());
    assert!(fabric.impulse(0, X * f32::NAN).is_err());
    assert!(fabric.set_wind(X * f32::NAN).is_err());
    assert_eq!(fabric.anchors()[1], Some(origin));
    assert_eq!(fabric.velocities()[0], ZERO);
    assert!(w.constraints.cloths.remove(id).is_some());
    assert!(w.constraints.cloths.get(id).is_none());
    assert_ne!(w.add_cloth(cloth(Y, 2)).unwrap(), id);
}

#[test]
fn identical_fixed_ticks_replay_at_different_display_rates() {
    fn replay(hz: u32) -> (Body, [Wheel; 4], Vec<V3>) {
        let (mut w, b, c) = car(0.9);
        let fabric = w.add_cloth(cloth(v(8., 1., 0.), 4)).unwrap();
        w.pin_cloth(fabric, 0, Anchor::world(v(8., 1., 0.)))
            .unwrap();
        let mut elapsed = 0;
        let mut tick = 0;
        let floor = plane();
        for _ in 0..hz * 2 {
            elapsed += 90;
            while elapsed >= hz {
                elapsed -= hz;
                if tick == 10 {
                    drive(&mut w, c, 0.8, 0., 0.15);
                }
                if tick == 120 {
                    drive(&mut w, c, 0., 1., 0.);
                }
                w.step(&floor, 9.81);
                tick += 1;
            }
        }
        assert_eq!(tick, 180);
        (
            w.bodies[b],
            *w.constraints.vehicles.get(c).unwrap().wheels(),
            w.constraints
                .cloths
                .get(fabric)
                .unwrap()
                .positions()
                .to_vec(),
        )
    }
    let reference = replay(90);
    for hz in [24, 30, 60, 144] {
        assert_eq!(reference, replay(hz));
    }
}

#[cfg(feature = "partition")]
#[test]
fn streamed_scenery_supports_tyres_without_becoming_a_persistent_anchor() {
    use crate::scene::{kind::BOX, Actor};
    let (mut w, b, c) = car(0.6);
    let mut actor = Actor::new(BOX, -Y * 0.5);
    actor.size = v(20., 1., 20.);
    w.set_partition(&[actor]);
    let index = w.partition_bodies().start;
    let transient = Anchor::new(index, ZERO);
    assert!(w
        .add_joint(JointDesc::ball(Anchor::new(b, ZERO), transient))
        .is_err());
    let fabric = w.add_cloth(cloth(Y * 2., 2)).unwrap();
    assert!(w.pin_cloth(fabric, 0, transient).is_err());
    let g = empty();
    step(&mut w, &g, 30);
    assert!(w
        .constraints
        .vehicles
        .get(c)
        .unwrap()
        .wheels()
        .iter()
        .all(|wheel| wheel.contact.unwrap().body == index));
    w.set_partition(&[]);
    step(&mut w, &g, 45);
    assert!(w
        .constraints
        .vehicles
        .get(c)
        .unwrap()
        .wheels()
        .iter()
        .all(|wheel| wheel.contact.is_none()));
    assert!(w.bodies[b].p.y < 0.);
}

#[cfg(feature = "terrain")]
#[test]
fn suspension_ray_samples_edited_terrain_even_at_short_travel() {
    use crate::terrain::Stroke;
    let mut g = plane();
    g.brush(Stroke {
        x: 0.,
        z: 0.,
        radius: 3.,
        amount: 0.4,
        ..Stroke::default()
    });
    let h = g.height(0.7, 0.);
    let hit = Physics::new()
        .cast_ray(&g, v(0.7, h + 0.03, 0.), -Y, 0.04, None)
        .unwrap();
    assert!((hit.distance - 0.03).abs() < 2e-6);
    assert!(hit.normal.dot(Y) > 0.9 && hit.normal.dot(X) > 0.01);
}

#[cfg(feature = "geometry")]
#[test]
fn cloth_mesh_reuses_vertex_and_index_buffers() {
    use crate::mesh::{Mesh, BASE};
    let mut mesh = Mesh::default();
    let fabric = cloth(Y, 4);
    fabric.write_mesh(&mut mesh, BASE);
    let previous = (mesh.verts.as_ptr(), mesh.indices.as_ptr());
    fabric.write_mesh(&mut mesh, BASE);
    assert_eq!(previous, (mesh.verts.as_ptr(), mesh.indices.as_ptr()));
    assert_eq!(mesh.verts.len(), 16);
    assert_eq!(mesh.verts[15].uv, [1., 1.]);
    assert_eq!(mesh.indices, fabric.indices());
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "release-mode cost probe, no hardware-specific pass threshold"]
fn measure_constraints_cost() {
    use std::{hint::black_box, time::Instant};
    fn measure(label: &str, mut w: Physics) {
        let g = plane();
        step(&mut w, &g, 90);
        let mut us = [0f64; 360];
        for cost in &mut us {
            let start = Instant::now();
            black_box(&mut w).step(&g, 9.81);
            *cost = start.elapsed().as_secs_f64() * 1e6;
        }
        us.sort_by(f64::total_cmp);
        println!("{label}: median {:.3} us, p95 {:.3} us", us[179], us[341]);
    }
    let (mut w, _, c) = car(0.6);
    drive(&mut w, c, 0.65, 0., 0.15);
    measure("one car", w);
    let mut w = Physics::new();
    for i in 0..64 {
        let p = v((i % 8) as f32 * 3., 1.8, (i / 8) as f32 * 3.);
        let b = w.add(ball(p));
        w.bodies[b].velocity = X * 2.;
        w.add_joint(JointDesc::distance(
            Anchor::new(b, ZERO),
            Anchor::world(p + Y),
            1.,
        ))
        .unwrap();
    }
    measure("64 pendulums", w);
    for n in [8, 16, 32, 64] {
        let mut w = Physics::new();
        let p = Y * (n as f32 * 0.1);
        let c = w.add_cloth(cloth(p, n)).unwrap();
        w.pin_cloth(c, 0, Anchor::world(p)).unwrap();
        w.pin_cloth(c, n - 1, Anchor::world(p + X * ((n - 1) as f32 * 0.1)))
            .unwrap();
        w.constraints
            .cloths
            .get_mut(c)
            .unwrap()
            .set_wind(Z * 1.5)
            .unwrap();
        measure(&format!("{n} × {n} cloth"), w);
    }
}
