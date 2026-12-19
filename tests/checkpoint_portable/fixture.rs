use schwartz::{
    checkpoint,
    constraints::{Anchor, Cloth, ClothConfig, Drive, JointDesc, VehicleConfig},
    math::*,
    partition::{cook, Asset, Cell, Stream},
    player::Input,
    runtime::Game,
    scene::{kind::*, Actor, Camera, Scene, Surface, DYNAMIC},
    terrain::STAGE,
};

fn sources() -> (Scene, Stream) {
    let mut s = Scene::blank(STAGE, 12);
    s.camera = Camera::new(v(7., 2.2, 0.), v(7., 2.2, -1.), 65.);
    s.spawn(Actor {
        body: DYNAMIC,
        mass: 1200.,
        size: v(1.7, 0.28, 3.8),
        ..Actor::new(BOX, Y * 0.65)
    })
    .unwrap();
    s.spawn(Actor {
        body: DYNAMIC,
        ..Actor::new(CRATE, v(4., 2., -1.))
    })
    .unwrap();
    let mut c = [Cell::new(0, 0), Cell::new(24, 0)];
    for a in &mut c {
        let p = v(a.x as f32 * 32. + 9., 0., 0.);
        let item = Actor::new(BOX, p);
        a.push(item).unwrap();
        a.proxy(Actor { id: 1, ..item }).unwrap();
    }
    let bytes = cook(32., &c).unwrap();
    let w = Stream::new(Asset::from_bytes(bytes).unwrap());
    (s, w)
}
// An empty input builds and advances a new session. A nonempty input
// restores onto freshly cooked, equivalent assets without a simulation tick.
pub fn bytes(input: &[u8]) -> Vec<u8> {
    let (s, mut w) = sources();
    let user = [0, 12, 249, 34, 73, 125];
    let g = if input.is_empty() {
        let mut g = Game::new(&s, &[], false);
        w.update(g.camera().pos);
        w.set_hidden(1, 1, true).unwrap();
        w.set_material(
            0,
            1,
            Surface {
                color: X,
                ..Surface::default()
            },
        )
        .unwrap();
        w.update(g.camera().pos);
        g.sync_partition(&w);
        let vehicle = g.physics.add_vehicle(1, VehicleConfig::default()).unwrap();
        g.physics
            .constraints
            .vehicles
            .get_mut(vehicle)
            .unwrap()
            .set_input(Drive {
                throttle: 0.72,
                steer: 0.32,
                brake: 0.,
            })
            .unwrap();
        g.physics
            .add_joint(JointDesc::hinge(
                Anchor::new(2, Y),
                Anchor::world(v(4., 3., -1.)),
                Z,
            ))
            .unwrap();
        let cloth = g
            .physics
            .add_cloth(
                Cloth::grid(
                    v(4., 3., -1.),
                    X * 0.095,
                    -Y * 0.105,
                    9,
                    7,
                    ClothConfig::default(),
                )
                .unwrap(),
            )
            .unwrap();
        g.physics.pin_cloth(cloth, 0, Anchor::new(2, Y)).unwrap();
        g.physics
            .pin_cloth(cloth, 8, Anchor::world(v(4.76, 3., -1.)))
            .unwrap();
        for i in 0..133 {
            g.tick(
                &s,
                1. / 60.,
                Input {
                    yaw: 0.35,
                    forward: 0.13,
                    jump: i == 41,
                    throw_ball: i % 30 == 5,
                    ..Default::default()
                },
            );
        }
        g
    } else {
        let recovered = checkpoint::restore(&s, &[], Some(&mut w), input).unwrap();
        assert_eq!(recovered.user, user);
        assert_eq!(recovered.game.state.thrown, 5);
        assert_eq!(w.get_override(1, 1).unwrap().hidden, Some(true));
        assert_eq!(recovered.game.physics.constraints.joints.len(), 1);
        assert_eq!(recovered.game.physics.constraints.vehicles.len(), 1);
        assert_eq!(recovered.game.physics.constraints.cloths.len(), 1);
        recovered.game
    };
    checkpoint::save(&s, &g, Some(&w), &user).unwrap()
}
#[cfg(target_arch = "wasm32")]
mod host {
    use super::bytes;
    use std::cell::RefCell;
    thread_local! {
        static BUFFER: RefCell<Vec<u8>> = RefCell::new(vec![0; 65536]);
    }
    #[no_mangle]
    pub extern "C" fn buffer() -> *mut u8 {
        BUFFER.with_borrow_mut(|b| b.as_mut_ptr())
    }
    #[no_mangle]
    pub extern "C" fn fixture(size: usize) -> usize {
        BUFFER.with_borrow_mut(|b| {
            if size > b.len() {
                return 0;
            }
            let data = bytes(&b[..size]);
            if data.len() > b.len() {
                return 0;
            }
            b[..data.len()].copy_from_slice(&data);
            data.len()
        })
    }
}
