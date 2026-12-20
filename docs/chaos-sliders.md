# Import a slider joint

Use a **Physics Constraint Component** for a lift, sliding door or carriage. Place its origin at the centre of travel and orient one local axis along the rail. In the Unreal editor, follow these steps.

1. Connect the two rigid bodies, or attach one simulated body to the world.
2. Lock **Twist**, **Swing 1** and **Swing 2**.
3. Lock two linear axes. Set the third to **Free** for an unbounded rail or **Limited** for two symmetric stops.
4. Save the map. Convert the trusted project with the [physics importer](chaos.md).

```sh
./schwartz unreal convert MyGame/MyGame.uproject --out MyGameWeb --preview --json
```

Look for `stats.sliders` and the overall `stats.joints` count. In the browser, press **Play**. A vertical carriage with gravity enabled should fall to the lower stop. Apply an impulse in the reverse direction to release it.

## Edit the converted joint

Each slider appears in `chaos.joints` in `schwartz.json`. This example holds the orientation of `Cart` and allows it to move vertically from 1.28 m to 2.72 m.

```json
{
  "name": "Rail",
  "kind": "slider",
  "a": null,
  "b": "Cart",
  "anchor": [0, 2, 0],
  "axis": [0, 1, 0],
  "travel": 0.72,
  "disable_collision": false
}
```

- `null` denotes the world at either endpoint. At least one named body must be dynamic.
- `axis` gives the world direction at creation. The guide rotates with the fixed endpoint, or with endpoint B for two moving bodies.
- `travel` is the distance from the reference pose to **each** stop in metres. Omit the field for a free rail. With Unreal's **Scale Linear Limits** enabled, the importer multiplies the limit by the smallest absolute component scale. A 60 cm limit at scale [1.2, 1.5, 2] becomes 0.72 m each way. A scaled limit below 0.1 cm locks the axis and yields a weld.
- The guide adds no friction along the rail. Body damping, gravity and contacts still apply. The joint supports the usual collision exclusion and break thresholds. Use `joint.Rail.broken` and `body.Cart.y` in a playtest.

Multiple moving linear axes, simultaneous free rotation and linear travel, powered linear drives and restitution at the stops are outside this adapter. Soft stops use hard stops with a warning. A soft limit with both stiffness and damping zero is free.

## Verify the solver

```sh
cargo test --lib --features chaos_sliders,checkpoint constraints::joint::slider
SCHWARTZ_TEST_BROWSER=1 python3 tests/toolkit_sliders.py
```

The [browser test](../tests/toolkit_sliders.py) exercises a gravity-driven lift and a separate free carriage. The Rust tests cover both world endpoint orders, inclined travel, opposing impulses, unequal masses, fracture and saving the joint's rest frame. The browser build selects the `chaos_sliders` feature when the cooked profile contains sliders.
