# Collision channels, traces and trigger volumes

A ball can block the floor, pass through a trigger and stay invisible to a
camera trace. Schwartz imports the resolved responses from the Unreal
component, including overrides on individual instances. The optional
`chaos_channels` module runs in the Rust physics world. The packager selects it
when a map includes filters, triggers or disabled body pairs.

## Try the ball drop

Run these commands from the repository root with a local Linux Unreal Editor
and fresh output folders. Use trusted projects with the editor commandlet.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
python3 examples/agent/chaos_fixture.py CollisionLab
./schwartz unreal convert CollisionLab/CollisionLab.uproject \
  --physics-bridges --out CollisionWeb --preview --json
./schwartz --project CollisionWeb playtest \
  --steps "$PWD/examples/agent/chaos_channels_playtest.json" --json
```

[CollisionLab](../examples/agent/chaos_fixture.py) contains a hidden, rotated
box trigger around the falling sphere's path. The
[playtest](../examples/agent/chaos_channels_playtest.json) checks the current
overlap, the number of entries and exits in each step, the dropped event
counter and the final height.

| Frame | Overlapping | Entries | Exits | Expected behaviour |
| --- | --- | --- | --- | --- |
| 1 | false | 0 | 0 | The sphere begins above the trigger. |
| 36 | true | 1 | 0 | The trigger applies no impulse. |
| 90 | false | 0 | 1 | The sphere rests 0.55–0.70 m above the floor. |

For a test without Unreal Editor, run
`SCHWARTZ_TEST_BROWSER=1 python3 tests/toolkit_chaos_channels.py -v`.
This builds a small synthetic manifest and exercises the same assertions in
the browser. The conversion report lists `channel_filters`, `trigger_volumes`
and `excluded_pairs` when channels are present.

## Inspect a running game

Open `CollisionWeb/dist/index.html`, press **Play**, and use the browser console.
Coordinates are in metres, with Y up. The last argument of `raycast` can
exclude one body.

```js
const physics = window.schwartz.engine.chaos
const down = (channel, ignore) =>
  physics.raycast(channel, [0, 5, -0.24], [0, -1, 0], 6, ignore)
physics.response("Trigger", "DropSphere")     // "overlap"
physics.overlapping("Trigger", "DropSphere")  // true only while intersecting
down(3)?.body                                 // "DropSphere" on Visibility
down(4)?.body                                 // "Floor" on Camera
down(3, "DropSphere")?.body                   // "Floor"
```

A trace returns the closest blocking hit with `body`, `index`, `point`,
`normal` and `distance`, or `null` on a miss. Unnamed surfaces have a null
body name.

## React to entries and exits

Call `drainOverlaps()` once after advancing the game and pass the batch to
your gameplay code. An entry and an exit between two draws both appear in
the batch. A second call without any new transitions returns an empty list.

```js
const { events, dropped } = physics.drainOverlaps()
for (const { type, trigger, body, tick } of events) {
  if (trigger !== "Trigger" || body !== "DropSphere") continue
  if (type === "BeginOverlap") console.log("Sphere entered on tick", tick)
  if (type === "EndOverlap") console.log("Sphere left on tick", tick)
}
if (dropped) console.warn("Lost transitions", dropped, "Inside now",
  physics.overlapping("Trigger", "DropSphere"))
```

The solver checks imported TriggerBox and TriggerSphere volumes against
eligible imported bodies at the end of each 90 Hz physics tick. A [walking character](chaos-character.md) also tests its contact spheres against volumes configured to overlap Pawn. Use the reserved name `$player` in `overlapping` and event assertions. The native event encodes the walking player with body slot zero. A body already
inside on the first tick emits one entry. Leaving or disabling that body
emits one exit. Remaining inside produces no repeats. An object crossing the
entire volume between solver ticks can still be missed. Volume-to-volume
pairs do not emit events.

Events are chronological. Within a tick they follow body slot, then trigger
slot, followed by player transitions. The queue retains the newest 1,024 transitions. `dropped` counts older
entries evicted since the previous drain. Starting a new play session clears
the queue and restarts the tick counter at 1. Native callers can use
`Physics::drain_overlaps()` to retrieve the drop count and an iterator of
`OverlapEvent` values containing body and trigger IDs.

The agent playtester reports totals per step. With [Level Blueprint overlap handlers](unreal-gameplay.md), it drains after every frame and accumulates the same counts. Assert the numeric fields
`beginOverlap.Trigger/DropSphere`, `endOverlap.Trigger/DropSphere` and
`droppedOverlaps` alongside the boolean `overlap.Trigger/DropSphere`.
Even if the sphere entered and left within a single step, both counts can
be 1 while the final boolean is false.

## What imports

* The editor reads object type, profile name, query and simulation flags,
  overlap event flags, and each channel response. With `--physics-bridges`,
  the editor module in [SchwartzFracture](../examples/agent/fracture_bridge)
  reads project-defined and hidden slots too. Unreal 5.9 exposes 64 slots
  through this reader. The Python-only path warns that it reads the channels
  visible to reflection. Missing responses resolve to Ignore.
* In `schwartz.json`, `chaos.channels.filters` maps body names to profiles.
  The integer `object` identifies the body type. The `block` and `overlap`
  arrays contain disjoint slot IDs. Slots 0–7 are WorldStatic, WorldDynamic,
  Pawn, Visibility, Camera, PhysicsBody, Vehicle and Destructible. Project
  slots keep their numeric IDs. Rebuild after editing this file.
* Two bodies receive contact impulses only when both enable simulation and
  block one another. Ignore takes precedence over Overlap, and Overlap over
  Block. Overlap checks also require queries and overlap events on both
  components. `chaos.channels.excluded` holds permanent body pairs. Disabling
  collisions on a joint additionally suppresses its pair while it stays intact.
* `chaos.channels.volumes` contains fixed, invisible TriggerBox and TriggerSphere
  actors. Box extents are half sizes. Sphere sizes are radii. Imported visible
  query-only meshes also participate in traces. Traces and overlaps use
  converted proxy shapes, so complex meshes can produce approximate hits.

General Blueprint graphs, arbitrary trigger components, per-triangle traces,
swept trigger detection and runtime changes to Unreal profiles
require separate implementation. The importer currently uses component-level
settings for skeletal proxies. The editor reader and the Rust implementation
are separate from Epic's Chaos runtime.
