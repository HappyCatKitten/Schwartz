# Coupled joints, vehicles and cloth

Enable `constraints` for a Rust simulation on native or WebAssembly. This pulls in `physics` and `scene`. Add `terrain` for a heightfield or `geometry` to write the cloth into a mesh. A bare simulation can use the built-in horizontal stage or empty space.

```toml
[dependencies]
schwartz = { path = "../Schwartz", default-features = false, features = ["constraints"] }
```

All three systems run inside `Physics::step` at 90 Hz. Apply controls before each fixed tick and sample the result afterwards. Use metres, kilograms and seconds, with positive gravity pulling along −Y. Angles in this module use radians. The existing `Quat::euler` helper accepts degrees.

## Run a small simulation

This example drives a chassis, suspends a load from a breakable cable and pins the corners of a sheet. The rods, tyre patches and contact manifolds share a sequential impulse solver. Cloth follows the resulting transforms.

```rust
use schwartz::{
    constraints::{Anchor, Cloth, ClothConfig, Drive, JointDesc, VehicleConfig},
    math::{v, Quat, X, Y, Z, ZERO},
    physics::{Body, Physics, Shape},
    terrain::{Ground, STAGE},
};

fn main() -> Result<(), String> {
    let mut world = Physics::new();
    let floor = Ground::new(STAGE, 0);
    let chassis = world.add(Body::new(
        1, Y * 0.6, Quat::IDENTITY, Shape::Box(v(0.92, 0.28, 2.1)), 1200.,
    ));
    let car = world.add_vehicle(chassis, VehicleConfig::default())?;
    let load = world.add(Body::new(
        2, v(5., 1., 0.), Quat::IDENTITY, Shape::Sphere(0.25), 3.,
    ));
    let cable = world.add_joint(JointDesc::rope(
        Anchor::new(load, ZERO), Anchor::world(v(5., 3., 0.)), 2.,
    ).breakable(3.))?;

    let corner = v(-4., 2., 0.);
    let cloth = world.add_cloth(Cloth::grid(
        corner, X * 0.1, Z * 0.1, 11, 9, ClothConfig::default(),
    )?)?;
    world.pin_cloth(cloth, 0, Anchor::world(corner))?;
    world.pin_cloth(cloth, 10, Anchor::world(corner + X))?;

    for tick in 0..270 {
        if tick == 90 {
            world.bodies[load].impulse(-Y * 7., ZERO);
        }
        let brake = tick >= 135;
        world.constraints.vehicles.get_mut(car).unwrap().set_input(Drive {
            throttle: if brake { 0. } else { 0.6 },
            brake: if brake { 1. } else { 0. },
            steer: 0.1,
        })?;
        world.step(&floor, 9.81);
        for event in &world.constraints.breaks {
            println!("Joint {} separated at {:?}", event.joint, event.point);
        }
    }

    assert!(world.constraints.joints.get(cable).unwrap().broken());
    let vehicle = world.constraints.vehicles.get(car).unwrap();
    let sheet = world.constraints.cloths.get(cloth).unwrap();
    println!("{:.2} m/s, {} cloth vertices", vehicle.speed(), sheet.positions().len());
    Ok(())
}
```

A render frame may contain zero, one or several ticks. Accumulate elapsed seconds and subtract `physics::STEP` per tick. The gameplay runtime already does this. Read break events after **each** step because the next step replaces the list. If the scene already runs through the gameplay runtime, attach to its `physics` field and let that runtime own the clock.

## Bodies, handles and queries

Keep each index returned by `Physics::add`. `Anchor::new(body, local)` rotates the local offset with that body. `Anchor::world(point)` fixes an absolute point using solver body zero. Anchors accept persistent bodies. Streamed scenery may be unloaded or moved to another slot, so use a fixed world point to pin something to a remote building.

Joints, vehicles and cloth grids each have a separate pool of nonzero `u32` handles. Use `get`, `get_mut`, `iter` or `remove` on `world.constraints.joints`, `.vehicles` or `.cloths`. Removal preserves every other handle. Creation validates the inputs before adding an entry. Construct new constraints when replacing the underlying physics world.

`world.cast_ray(&floor, origin, direction, length, Some(chassis))` ignores the specified body. Pass `None` to include all bodies or `Some(0)` to omit the ground. The query normalizes the direction, searches the existing broad phase and returns the nearest enabled sphere, oriented box or terrain hit. `RayHit` includes the body index, point, outward normal and distance, including either endpoint. A starting point inside counts at distance zero. Terrain hits use body zero. A streamed index is valid only until the next partition update or persistent body addition.

The stage intersection is analytic. A sculpted heightfield uses up to 4,096 horizontal samples with a refined first crossing. Prefer short rays such as suspension and foot probes. Long nearly tangent rays can miss narrow features. This query uses physics proxies and height samples. It does not intersect render triangles.

## Joint behaviour

| Constructor | Degrees of freedom |
| --- | --- |
| `JointDesc::distance(a, b, length)` | Holds a fixed separation and allows rotation. |
| `JointDesc::rope(a, b, length)` | Applies tension only at or beyond the specified length. |
| `JointDesc::ball(a, b)` | Brings two anchor points together and allows rotation. |
| `JointDesc::hinge(a, b, axis)` | Aligns local hinge axes and permits twist around the initial world axis. |
| `JointDesc::weld(a, b)` | Aligns the anchors and preserves initial relative orientation. |

Use `breakable(limit)` for the net linear impulse in N·s or `breakable_torque(limit)` for the net angular impulse in N·m·s. Both default to positive infinity. For example, a 3 kg stationary vertical load at 9.81 m/s² needs about 0.327 N·s per tick. A sudden collision can require much more. Start with aligned anchors to avoid an unintended impact on the first step.

The solver factors each joint's effective mass once per tick, then corrects velocity in the constrained directions during ten passes alongside contacts. If a correction would exceed the allowed reaction, the solver limits the transmitted impulse, separates the joint and records one `BreakEvent`. The joint retains `impulse()`, `angular_impulse()` and `broken()` until `repair()` or removal. Use `set_limits(linear, angular)` to update thresholds and realign the parts before repair. Angular limits measure the direct rotation constraint on a hinge or weld.

The base engine integrates positions before the velocity solve. A small transient stretch is expected. Long chains and very different masses can amplify it. Linked shapes still collide, so leave a small clearance around pivots. A disabled endpoint suspends its joint. Active linked bodies and chassis stay awake.

## Suspension and driving

The default configuration fits the 1,200 kg chassis in the example. Box dimensions are **half extents**. Local −Z points forward. The four mounts use ±half the track on X, `mount_y` on Y and ±half the wheelbase on Z. Each wheel casts down the chassis axis and can support the vehicle on fixed or dynamic shapes, terrain and streamed surfaces.

| Parameter | Default | Meaning |
| --- | ---: | --- |
| `track`, `wheelbase`, `mount_y` | 1.55, 2.68, 0 m | Mount spacing and local height |
| `radius`, `rest_length` | 0.33, 0.35 m | Tyre radius and unloaded strut length |
| `stiffness`, `damping` | 36,000 N/m, 3,700 N·s/m | Per-wheel spring and viscous damper |
| `grip` | 1.15 | Shared friction circle scaled by surface friction |
| `drive_force`, `brake_force` | 9,500, 16,500 N | Combined force budgets across four tyres |
| `max_speed`, `max_steer` | 34 m/s, 0.48 rad | Engine taper endpoint and centre steering angle |

At rest on level ground the expected compression is `mass * gravity / (4 * stiffness)`. With the defaults this gives 0.08175 m and 2,943 N per wheel. Set adequate travel and leave space under the belly. For example, the default chassis settles near Y = 0.59825 m. The existing rigid body speed cap also depends on the thinnest half extent.

Call `set_input(Drive { throttle, brake, steer })`. Negative throttle selects reverse. Positive steering turns right. Throttle and steering accept −1 through 1, brake accepts 0 through 1. Braking reduces requested drive force and targets zero relative speed. Ackermann steering angles differ on the inner and outer wheels. Each contact applies an equal and opposite impulse to a dynamic support.

`speed()` is signed chassis speed in m/s. `wheels()` returns front left, front right, rear left and rear right. A `Wheel` holds its world-space centre and orientation, contact, compression in metres, load in newtons, steering and rolling angles and spin in rad/s. Wheel meshes should use X as the axle. The wheel spin follows surface speed. There is no independent wheel inertia, gear train, compliant tyre carcass or swept wheel volume. At a sharp kerb the ray can lose contact until the mount passes the edge. The chassis still uses its ordinary shape for impacts.

## Cloth

`Cloth::grid(origin, column_step, row_step, columns, rows, config)` creates a rectangular mesh. Vertex `i = row * columns + column` follows the two step vectors. Triangle winding faces `column_step.cross(row_step)`. Both dimensions start at two vertices and each grid is capped at 16,384 vertices. Use `pin_cloth` to fix a vertex in world space or on a moving body, and `unpin_cloth` to release it. Pins attached to a disabled body hold their last position.

The extended position-based solver uses horizontal and vertical stretch links, diagonal shear links and second-neighbour bending links. `stretch`, `shear` and `bend` are compliances in m/N, with zero asking for rigid links. `point_mass` uses kg, `radius` uses m and `damping` uses inverse seconds. Default settings use 0.02 kg per vertex, 0.025 m collision radius, two substeps and five iterations per substep. Adjust `substeps` between 1 and 8 and `iterations` between 1 and 16. More substeps help fast motion. More iterations help long taut spans.

Use `set_wind(acceleration)` for uniform extra acceleration in m/s² and `impulse(vertex, impulse)` for a kick to a free vertex in N·s. Inspect `positions()`, `velocities()`, `normals()`, `indices()` and `anchors()`. `contacts()` reports free particles touching surfaces on the final substep. `max_strain()` measures the largest absolute fractional length change of an edge link. With the optional `geometry` feature, `write_mesh(&mut mesh, finish)` reuses a mesh buffer and outputs world-space vertices and grid UVs.

Collision is one-way. Particle spheres project out of terrain and rigid bodies and slide according to friction. Fast particle centres also sweep against sphere and box proxies to catch narrow obstacles. The solver has no cloth self-collision, triangle contact, tearing or feedback forces on the rigid objects. Use enough particles to resolve the smallest object under the fabric. Keep the simulation near the origin because at large world coordinates a single substep of gravity can be smaller than floating-point position precision.

## Validation and cost

Run from the Schwartz directory.

```sh
cargo test --lib --features constraints,terrain,partition constraints::
cargo test --release --lib --features constraints measure_constraints_cost -- --ignored --nocapture
```

The [tests](../src/constraints/tests.rs) check collision-driven fracture, torque, conservation of momentum, a 1,800-tick pendulum, analytical vehicle sag, steering, braking, moving and disappearing platforms, draping a sheet over a sphere and crossing a thin angled panel. The same 180 fixed ticks grouped into 24, 30, 60, 90 or 144 Hz display frames produced identical final body, wheel and cloth states in one build.

A sample single-threaded release run on an AMD Ryzen 7 PRO 6850U measured a complete physics step on the flat stage. Each workload used a separate world with 90 warm-up ticks followed by 360 timed ticks. Cloth grids used two corner pins and a uniform wind. These are isolated CPU workloads. Rendering, transfers, browser overhead and other gameplay systems are outside the measurement.

| Workload | Median per tick | 95th percentile |
| --- | ---: | ---: |
| One accelerating, steering vehicle | 2.74 µs | 2.86 µs |
| 64 pendulums | 27.1 µs | 44.7 µs |
| 8 × 8 cloth | 27.1 µs | 27.7 µs |
| 16 × 16 cloth | 138 µs | 150 µs |
| 32 × 32 cloth | 612 µs | 648 µs |
| 64 × 64 cloth | 2.43 ms | 2.98 ms |

A 90 Hz tick spans about 11.11 ms. Budget for multiple ticks after a slow frame. Each car adds four spatial queries per tick. Cloth work grows with the number of links times substeps and iterations, plus particles times nearby candidate bodies. Start with small grids and remove distant simulations when their state is no longer needed.
## Browser, worker and Node

```sh
python3 build.py --compact --modules constraints --sdk-only --sdk dist/suspension.mjs
node tests/constraints.mjs dist/suspension.mjs
```

```js
import { PhysicsWorld } from "./suspension.mjs";
const w = await PhysicsWorld.create();
const chassis = w.addBox({halfExtents:[.92,.28,2.1], position:[0,.60,0], mass:1200});
const car = w.addVehicle(chassis);
w.drive(car, {throttle:.6, steer:.1});
w.step(90);
console.log(w.vehicle(car).speed, w.body(chassis).position);
w.dispose();
```

With a graphical SDK, explicitly request `renderer,constraints` and use `new PhysicsWorld(engine.api)`. Each world runs independently from the displayed scene. Transfer simulated poses to the actors in your game loop. Input fields use the Rust names in camel case. For examples of all methods and failure cases see the [SDK tests](../tests/constraints.mjs).

* `castRay(origin,direction,limit,ignore)` returns a hit or null. Body zero is the floor. Omitting `ignore` includes the floor.
* `addJoint({kind,a,b,length,axis,breakImpulse,breakAngularImpulse})` accepts ball, distance, rope, hinge and weld. Anchors are `{body,local}`. Omitting body makes the anchor a world point. Read `joint(id)` or call `repairJoint(id)`. The SDK accumulates the break events of all requested ticks in `step(ticks).breaks`, with one-based absolute tick numbers.
* `addVehicle(body, options)` returns a handle. Use `drive(id, {throttle,brake,steer})` to replace the held controls. Read `vehicle(id)` for speed and all four wheel transforms, contacts and loads.
* `addCloth({origin,columnStep,rowStep,columns,rows,...settings})` returns a handle. Use `pinCloth(id,index,anchor)`, `unpinCloth(id,index)`, `setClothWind(id,acceleration)` and `impulseCloth(id,index,impulse)`. The result of `cloth(id)` includes owned typed arrays for positions, velocities, normals and indices. Large grids cross the Wasm bridge in pages of 1,024 points.
* `removeJoint`, `removeVehicle` and `removeCloth` accept a handle from that pool and return a boolean. World limits are 512 bodies, 1,024 joints, one vehicle per dynamic chassis and 65,536 cloth points, with at most 16,384 points per grid. Version 1 snapshots contain only rigid bodies. Snapshot and fork report an error while any constraint is attached. Clear and restore replace the whole world, so old handles must be discarded.
