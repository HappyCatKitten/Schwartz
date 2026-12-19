# Physics from JavaScript

Build a self-contained ES module for Node, a browser or a Web Worker. It includes the Rust solver, scene records, an analytic floor and the JavaScript interface. The embedded Wasm module needs no imports. There is no canvas, GPU, audio, network request or npm dependency.

Run from the Schwartz directory with Python 3.11+, Rust and Node 20+.

```sh
rustup target add wasm32-unknown-unknown
python3 build.py --sdk-only --modules physics --sdk sim.mjs
node tools/sim.test.mjs sim.mjs
```

Save this as `drop.mjs` next to `sim.mjs` and run `node drop.mjs`.

```js
import { PhysicsWorld } from "./sim.mjs";

const world = await PhysicsWorld.create({ gravity: 9.81, ground: true });
try {
    const ball = world.addSphere({ radius: 0.25, position: [0, 3, 0], mass: 2 });
    world.addBox({ halfExtents: [1, 0.1, 1], position: [0, 1, 0], mass: 0 });

    const start = world.snapshot();
    const hit = world.step(90);
    console.log(hit.contacts, hit.strongestImpact, world.body(ball).position);

    world.restore(start);
    world.applyImpulse(ball, [6, 0, 0]);
    world.step(90);
    console.log(world.body(ball).position);
} finally {
    world.dispose();
}
```

## Bodies and time

Coordinates are right-handed with +Y up. Distances are metres, masses are kilograms and angles use radians. Each `step()` advances exactly 1/90 second of simulation time. The caller chooses when to advance. Positive gravity pulls down. Set `ground: false` to remove the infinite floor at Y = 0.

`addSphere(options)` and `addBox(options)` return a one-based ID. Alternatively use `addBody({ shape: "box", ...options })`. Every field below is optional when adding a body.

| Field | Default | Meaning |
| --- | --- | --- |
| `radius` | 0.5 | Sphere radius |
| `halfExtents` | [0.5, 0.5, 0.5] | Half the box dimensions along its local axes |
| `position` | [0, 0, 0] | World-space centre |
| `rotation` | [0, 0, 0, 1] | Quaternion in XYZW order, normalized on input |
| `velocity`, `angularVelocity` | [0, 0, 0] | Metres per second and radians per second |
| `mass` | 1 | Zero makes a static body, which must start at rest |
| `friction`, `restitution` | 0.66, 0.18 | Friction coefficient and bounce |
| `enabled` | true | Whether to simulate the body and include it in queries |

| Operation | Result |
| --- | --- |
| `step(n = 1)` | Advances 1–900 ticks. Returns the new `tick`, elapsed `ticks`, total solver `contacts`, `lastContacts`, peak closing speed `strongestImpact` in m/s and its `impactPosition` or null. Resting contacts count each tick. |
| `body(id)` | Copies the current body fields, ID, shape and `sleepTicks`. Changes to the copy leave the simulation untouched. |
| `applyImpulse(id, j, offset)` | Applies a world-space impulse in N·s. The optional world-space offset from the centre adds torque. |
| `setVelocity(id, linear, angular)` | Sets velocity and spin, waking a dynamic body. Omitted angular velocity resets to zero. |
| `setEnabled(id, false)` | Suspends a body without changing its ID. Pass true to resume. |
| `querySphere(center, radius)` | Returns IDs of enabled spheres and oriented boxes touching or overlapping the sphere. The floor has no ID. |
| `snapshot()`, `restore(state)` | Copy or replace a world with a versioned, JSON-compatible record. A failed restore leaves the previous world intact. |
| `fork()` | Makes an independent copy in the same Wasm instance. Dispose each world separately. |
| `clear()`, `dispose()` | Clear resets the tick and IDs while keeping settings. Dispose permanently releases the world and can be called twice. |

Read `world.count`, `world.tick`, `world.gravity` and `world.ground` directly. Snapshots contain body state and settings. The solver rebuilds contact lists on the next step. For reproducible replays, keep the same engine build, body order and input sequence.

The adapter accepts 512 bodies per world and 64 active worlds per Wasm instance. Input vectors must be finite with components within ±1,000,000. Radii and half extents range from 0.005 to 10,000, dynamic masses from 0.001 to 1,000,000, gravity from −1,000 to 1,000, friction from 0 to 4, and restitution from 0 to 1. Invalid inputs throw.

## Share a renderer's Wasm instance

Explicitly include both modules when building a combined SDK. The second test argument also checks the renderer's transfer buffer stays intact.

```sh
python3 build.py --sdk-only --modules renderer,physics --sdk game.mjs
node tools/sim.test.mjs sim.mjs game.mjs
```

In a browser module with a canvas, pass the existing exports or a WebAssembly instance to the constructor. The physics world has its own bodies. Map them to visible actors explicitly.

```js
import { createEngine, PhysicsWorld } from "./game.mjs";

const engine = await createEngine(document.querySelector("canvas"));
const sim = new PhysicsWorld(engine.api);
const ball = sim.addSphere({ position: [0, 2, 0] });
const actor = engine.createActor(1, sim.body(ball).position);
engine.addActor(actor);

function drawTick() {
    sim.step();
    actor.splice(3, 3, ...sim.body(ball).position);
    engine.updateActors();
    engine.draw(1 / 90);
}
drawTick();
// Call sim.dispose() when the scene closes.
```

For direct Rust use, the [native and Wasm bowling example](../examples/headless/README.md) selects only `physics`. The SDK builder adds `physics_api` for the optional JavaScript bindings.
