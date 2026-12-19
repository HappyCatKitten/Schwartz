# Navigation and route following

`navigation` adds a directed waypoint graph, reusable A* search and moving-disc collision prediction to the math-only library. The pathfinder has no dependency on rendering, a physics world or a particular level layout.

## Route around a closure

```rust
use schwartz::{math::v, navigation::{Graph, Search}};

let mut graph = Graph::new();
let a = graph.add_node(v(0., 0., 0.)).unwrap();
let b = graph.add_node(v(4., 0., 0.)).unwrap();
let c = graph.add_node(v(1., 0., 2.)).unwrap();
let express = graph.connect(a, b, 4.).unwrap();
graph.connect(a, c, 2.5).unwrap();
graph.connect(c, b, 3.5).unwrap();

let mut search = Search::new();
let mut path = Vec::new();
assert_eq!(search.find(&graph, a, b, &mut path), Some(4.));
graph.set_blocked(express, true);
assert_eq!(search.find(&graph, a, b, &mut path), Some(6.));
assert_eq!(path, [a, c, b]);
```

Each `connect` adds one direction. Use stable graph-local IDs to change an edge's cost, close and reopen links, or close a waypoint with `set_node_blocked`. `Graph::revision` changes when the graph changes. Replan cached paths after a relevant edit. `Search::find_with` takes a per-agent penalty function for temporary restrictions. Return `None` to reject an edge, or a finite nonnegative delay in the same units as its cost. A search either writes the complete list of nodes, including both endpoints, or clears the output and returns `None`.

The heuristic uses Euclidean distance scaled by a lower bound on edge cost per metre. Fast links remain valid even if their cost is far smaller than their length. Decreasing a cost updates the bound immediately. Increasing it may leave a more conservative estimate that visits extra nodes. Each search workspace reuses its heap and node stamps. Share a read-only graph across agents and give simultaneous queries separate workspaces. `nearest` linearly scans open nodes for occasional snapping.

`Obstacle::contact_time` predicts the first contact of two discs with constant velocities on the XZ plane, including an initial overlap or tangent hit. `first_contact` selects the earliest hit from a slice. Keep obstacles separated by level for bridges or raised walkways. This module does not build a navigation mesh from arbitrary triangle soup.

## Move a character

A `Follower` keeps its own path and uses a shared `Search` when it needs a new one. Create it with `Follower::new(&graph, start, goal)`, then call `advance(&graph, &mut search, speed * dt)` each simulation step. Read `position()` and use `set_goal` to retarget. Always pass the original graph. On the first step, after changing the goal or when the graph revision changes, the follower plans from the last waypoint it reached.

Distances are in world units. Edge cost can include delays or preferences. The character follows each 3D segment at the requested speed, even when a step crosses several short segments. When the best outgoing edge changes midway, the character retraces the distance it already travelled before taking the detour. A character with no remaining route waits at its last waypoint. Opening a route restarts motion. A zero-distance step refreshes the plan. Use this behaviour on paths where retreat is safe. A one-way traffic controller should make decisions at junctions.

## JavaScript and WebAssembly

```sh
python3 build.py --sdk-only --modules navigation --compact --sdk dist/navigation.mjs
node tests/navigation.mjs dist/navigation.mjs
```

```js
import { Navigation } from "./dist/navigation.mjs"
const graph = await Navigation.create()
const a = graph.addNode([0,0,0])
const b = graph.addNode([3,0,0])
const c = graph.addNode([0,0,2])
const bridge = graph.connect(a,b,3)
graph.connect(a,c,2)
graph.connect(c,b,4)
const person = graph.spawn(a,b)
graph.advance(person,1)
graph.setBlocked(bridge,true)
console.log(graph.find(a,b))            // cost 6, path [0,2,1]
console.log(graph.advance(person,2))    // position [0,0,1], status "moving"
graph.remove(person)
graph.dispose()
```

With `--modules renderer,navigation` use `new Navigation(engine.api)`. Graphs have independent node, edge and follower IDs. Each Wasm instance supports 64 live graphs. Each graph allows 262,144 waypoints, 1,048,576 edges and 1,024 concurrent followers, subject to available memory. Use `setNodeBlocked(id, bool)`, `setBlocked(id, bool)` and `setCost(link, cost)` for edits. `nearest(point, radius)` returns an open waypoint or `null`. `find` returns a copy of the path and cost, or `null`. `advance` reports `moving`, `waiting` or `arrived`. `setGoal(agent, node)` changes the destination.

The [Rust tests](../src/navigation/tests.rs) compare A* against an all-pairs shortest-path reference and cover directed links, per-agent permissions, collision prediction, closures and rerouting. The [Wasm tests](../tests/navigation.mjs) also force memory growth with a 20,001-node chain shared by two SDK graphs. Path waypoints and walkable connections come from the game. There is no automatic conversion from a visible mesh to a navigation mesh.
