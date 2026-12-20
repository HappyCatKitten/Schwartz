# Buoyancy and boat controls

Enable `buoyancy` in Cargo, a game manifest or `build.py --modules`. This also
selects `swell`, `ocean` and `water`. The hull solver runs on the CPU. It shares
the two wave trains with the renderer without reading pixels back from the GPU.

## Drive a boat

The caller supplies the scene, boat mesh and collision handling. Here
`row` is the boat's entry in `engine.actors`. The imported model has its
bow on local +Z, so `boat.rotation` includes the 90° Y bind rotation.

```js
const boat = engine.createBoat({position: [-16.2, 4, 23.8], seaLevel: 4, heading: 0})
let seconds = 0

function frame(dt, keys, row) {
    dt = Math.min(dt, .1)
    seconds += dt
    engine.setSwell({time: seconds, intensity: .6})
    const throttle = Number(keys.has("KeyW")) - Number(keys.has("KeyS"))
    const steer = Number(keys.has("KeyD")) - Number(keys.has("KeyA"))
    boat.step(dt, seconds, throttle, steer)
    row.splice(3, 6, ...boat.position, ...boat.rotation)
    engine.updateActors()
    engine.draw(dt)
}
```

Each step advances 0 to 1 second in fixed 120 Hz increments and carries the
fractional tick forward. Pass the end-of-frame wave time or use `-1` to sample
the current renderer clock. Both control axes accept −1 to +1. A null swell
uses flat water for physics. Set `engine.setSwell({amplitude: 0})` for visibly
flat swell too. The water material can still add fine ripples.

- `position` is the pivot in metres. `velocity` is the centre-of-mass velocity
  in world metres per second. `seaLevel` is the still surface height.
- `heading` turns from +X towards +Z. Positive `pitch` lifts the bow. Positive
  `roll` lowers starboard. Angles are radians and `yawRate`, `pitchRate` and
  `rollRate` are body rates in radians per second.
- These fields are mutable and accepted at creation. Apply collision
  corrections directly and call `boat.step(0, seconds)` to refresh derived
  `rotation` (degrees), `forward`, `starboard`, `up` and signed `speed` (m/s).
  `boat.reset()` restores the original pose, velocities, water level and tick phase.
  Multiple boats can share one engine and take one Wasm call per step each.
- Rust games use `buoyancy::{Boat, Hull, Drive}`. Pass a hull, an optional
  `&Swell`, the time step and controls to `Boat::step`. Rust uses SI units
  throughout. `Boat::world_point` transforms local attachments for effects.

## Reusing the extracted parameters

The preset uses actor and component measurements from the OceanResearch
fishing boat. Its six support points and propeller are in hull-local metres,
ordered forward, up, starboard. The SDK accepts 1–16 support points. The
centre of mass includes the configured offset. Inertia uses the static
mesh's Y, Z, X axes converted to kg m².

```js
const hull = {
    mass: 29707.23828125, centerOfMass: [-.5882094, 2.797956, .00001963],
    inertia: [428554.16, 467493.7, 678288.6], propeller: [-5.5, 0, 0],
    points: [[1.7,-.1,-1.8], [1.7,-.1,1.8], [-1.8,-.1,-1.8],
             [-1.8,-.1,1.8], [-6.5,.4,1.8], [-6.5,.4,-1.8]],
    engineForce: 20000000, maxForwardSpeed: 1200, maxReverseSpeed: 400,
    steeringTorque: 6, minSteeringSpeed: 50, fullSteeringSpeed: 600, yawDragStrength: 2,
    buoyancyStrength: 500000, buoyancyDamping: 250000, floatHeightOffset: 0,
    waterDrag: 3, uprightStrength: 5, uprightDamping: 2,
    linearDamping: .1, angularDamping: 4
}
```

Pass any subset to `engine.createBoat(hull)`. The SDK accepts the Blueprint
scalars directly. Engine force uses kg cm/s², the four speed settings use cm/s,
and float height offset uses cm. Wet support stiffness and damping are totals
over all points. Only submerged points apply their share. Damping uses the
world vertical velocity at each point. Horizontal drag uses the last point's
water velocity. The solver applies thrust at the propeller, steers around the
local up axis with a speed-dependent response and reverses steering astern.

This is an independent rigid-body approximation. It omits contact solving,
gyroscopic precession and high-frequency surface detail. A calm
12-second run at rest settles at pivot Y ≈ 3.32 m on the 4 m sea. The 12 m/s
forward and 4 m/s reverse settings gate thrust. At the measured mass and
drag, full forward throttle reaches about 2.16 m/s on still water.

## Draw a wake

Call `engine.setWake({origin, heading, speed, halfWidth, trail})` before drawing.
Use the centre of the stern in world XZ metres for `origin`, heading in radians,
absolute speed in m/s and half the port-to-starboard emitter separation in
metres. Supply four XZ positions in `trail`, newest first. The OceanResearch
player samples the stern two, four, six and eight seconds ago, repeating its
first position while the history fills. A turn leaves foam along the actual
path. This is a shading effect, with no change to the hull forces. Clear it
with `engine.setWake(null)` when the boat leaves the scene.

## Reproduce the checks

```sh
cargo test --locked --lib --features buoyancy buoyancy
python3 build.py --modules webgpu,buoyancy --sdk /tmp/boat.mjs --out /tmp/boat.html --report /tmp/boat.json
node tools/audit.mjs /tmp/boat
```

Rust checks marker locations, trim, thrust gates, steering direction, storm
response and repeatability across frame rates from 24 to 240 Hz. The SDK
audit checks independent boats, renderer time, pose edits and reset, Wasm
memory growth, invalid inputs and disposal.
