# Import Unreal physics into Schwartz

[Convert a map](unreal-conversion.md) · [Set up the toolkit](agent-toolkit.md#install) · [Rust constraints](constraints.md)

The `chaos` feature translates a subset of authored Unreal physics settings for the Schwartz Rust solver. The browser runs WebAssembly locally. You need a compatible Unreal Editor to extract a source project. No editor is needed to convert an exported bundle or play the HTML.

## Convert and check a level

Set `UE_EDITOR` to the absolute path of UnrealEditor-Cmd. Use a project you trust because its plugins and native modules can run in the editor. From the engine root run the following.

```sh
./schwartz unreal convert /projects/Game/Game.uproject --out game-web --preview --open --json
```

Use [`--all-maps`](unreal-conversion.md#launch-a-project) to package a project with an independent player per map. Otherwise the converter uses the default map when available. Choose another with `--map /Game/Maps/Level`. The web build selects `chaos` automatically when it finds supported simulation data. An older `scene.json` without physics metadata remains a visual scene. Re-export its source project to pick up physics.

- Open `game-web/dist/index.html` and press **Play** to start the simulation. Click to throw a projectile. Exit and play again to reset the world.
- Open `game-web/conversion/index.html` to compare the original placements with the simulated frame at 1.5 seconds. The extra capture runs for moving bodies with `--preview`. It uses the scene camera.
- Read `conversion/report.json` for `stats.dynamic_bodies`, `stats.fixed_bodies`, `stats.joints` and `stats.approximate_colliders`. Each actor reports its physics settings when present. `chaos.joints` gives the exact joint names and endpoints. The preview supplies `physics.moved`, `physics.broken` and `physics.peakContacts`. A body can move and return to its start between samples. These counters help locate issues and do not establish parity with the Unreal solver.

## Reproduce the CollisionLab check

The [fixture generator](../examples/agent/chaos_fixture.py) creates a new Unreal project with a small map, uses the editor's installed primitive meshes and verifies the saved map by reopening it. Use fresh directories. This example was tested with Unreal Editor 5.9 on Linux.

```sh
python3 examples/agent/chaos_fixture.py collision-ue
./schwartz unreal convert collision-ue/CollisionLab.uproject --out collision-web --preview --json
./schwartz --project collision-web playtest \
  --steps "$PWD/examples/agent/chaos_playtest.json" --width 480 --height 270 --json
```

The [16 checks](../examples/agent/chaos_playtest.json) cover four moving bodies, floor contact, a hinge that holds, a weak weld that separates and an upward impulse on a sphere. The commands also work through `schwartz_unreal_convert` and `schwartz_playtest`. The [MCP workspace rules](unreal-conversion.md#separate-extraction-from-conversion) apply.

A playtest step advances at 60 input frames per second. The solver integrates at 90 Hz. Use `body.NAME.x`, `y`, `z`, `speed`, `enabled` or `sleeping` to check a collider's centre and motion. For a joint use `joint.NAME.broken`. On a limited joint inspect signed radians with `joint.NAME.twist`, `joint.NAME.swing2` or `joint.NAME.swing1`. For a [trigger](chaos-channels.md) use `overlap.Trigger/DropSphere`. Supply a linear impulse in newton-seconds at the start of a step.

```json
[
  {"frames": 90, "expect": {"body.DropSphere.y": {"min": 0.57, "max": 0.7}}},
  {"frames": 10, "impulse": ["DropSphere", 0, 20, 0],
   "expect": {"body.DropSphere.speed": {"min": 2.5}}}
]
```

## What the importer preserves

| Authoring | Result |
| --- | --- |
| Visible static mesh components with physics collision | A component with Simulate Physics enabled becomes dynamic. Other supported colliders stay fixed. Supported query-only shapes can still participate in traces and overlaps. Probe-only and disabled collision are excluded. Material splits share one body. |
| Local box, sphere or capsule | Local centre and dimensions are transformed into metres, including actor scale and mirrored placement. Spheres use the smallest absolute scale. Compound, rotated local boxes and complex shapes can fall back to mesh bounds. This can close doorways and other openings. |
| Physical properties | Mass overrides or available measured mass, material friction and restitution, linear and angular damping, gravity enable and world gravity. Missing dynamic mass gets a reported 1 kg fallback. |
| Physics Constraint components | Locked translation with fixed, ball or hinge rotation, optional world anchor, connected-body collision suppression and linear or angular break thresholds. Readable angular limits become twist stops and a swing cone. Missing limits generate a warning. A [slider](chaos-sliders.md) supports one free or limited translation axis with locked rotation. Other translating or unresolved joints are skipped with a warning. |
| [Skeletal Physics Assets](chaos-ragdoll.md) | A rig can become a segmented ragdoll with individual colliders, masses, exclusions and joint limits. |
| [Collision profiles](chaos-channels.md) | Resolved channel masks, filtered traces, ignored body pairs and trigger overlap queries. |
| Landscape | One supported rectangular grid supplies contacts for rigid bodies, suspension, cloth and ray queries. |
| Game integration | The same world handles thrown projectiles and contacts. Static light baking excludes moving imported parts. Active imported profiles do not support checkpoint saves. |

Edit the actor's `physics` object in `schwartz.json` and rebuild with `./schwartz --project game-web build --web`. Distances are in metres with Y up, mass in kilograms, gravity in m/s², velocities in m/s and angular velocities in radians/s. Collider centres and sizes are local. Joint anchors are world positions. Break limits are stored in newtons and newton-metres, then converted to impulse limits per fixed tick.

Limited ball joints store `frame_x` and `frame_y` as world directions at the starting pose. Their `angular_limits` are half angles in degrees, ordered as twist, swing 2 and swing 1. Zero locks an axis. A value of 180 leaves it free. The player exposes signed offsets from that pose through `engine.chaos.angles(name)` in radians. Soft limits and angular offsets need separate tuning.

Use `--landscapes --physics-bridges` for maps with terrain. The native reader can combine a complete rectangle of loaded Landscape collision tiles, even when edit layers cannot merge in a headless editor. The saved collision LOD supplies both the visible surface and contacts. Check for holes, missing proxies, material layers and edits made after the last collision update. A single grid of up to 1,000,000 samples is supported. Out-of-bounds terrain has no collision. The Python-only path can export one visible full-opacity edit layer from a complete regular grid.

[Twist velocity motors](chaos-motors.md) use the configured speed and damping with an optional torque or acceleration limit. [Trigger events](chaos-channels.md) record entry and exit during simulation. Drain the queue with `engine.chaos.drainOverlaps()`. Port the event handlers to your game separately.

## Import vehicle, fracture, radial force and cloth data

For trusted source projects, one command can build the optional native readers, open the selected map, convert it, run a short simulation and launch the browser player.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal convert MyGame/MyGame.uproject --out MyGameWeb --physics-bridges --preview --open --json
```

`--physics-bridges` uses the local Linux Unreal Build Tool on first use. The toolkit caches three editor plugins under `~/.cache/schwartz/ue`, keyed to the editor and bridge sources. It never writes plugins into the source project. Keep the flag on subsequent imports to reuse the builds. To supply prebuilt plugins instead, set `SCHWARTZ_FRACTURE_PLUGIN`, `SCHWARTZ_CLOTH_PLUGIN` or `SCHWARTZ_RAGDOLL_PLUGIN` to the absolute path of a trusted compiled plugin descriptor outside the source tree. No native Unreal modules ship in the web build.

| Imported system | How to check it | What changes |
| --- | --- | --- |
| [Walking characters](chaos-character.md) | Use **WASD** and **Space** at PlayerStart. | The controller uses imported dimensions, gravity scale, step and slope settings, walk speed and jump velocity. |
| [Level Blueprint events](unreal-gameplay.md) | Review the controls and actions in the conversion report. | Supported keyboard and overlap events can trigger impulses, toggle simulation, display messages or open another converted map. |
| [Chaos Vehicles](chaos-vehicles.md) | Press **Play**, use **W/S** to accelerate or reverse and **A/D** to steer. Check the four tyre contacts, brake with **Space**, reset with **R**. | The [startup adapter](unreal-startup.md) resolves a supported player vehicle from possession or GameMode defaults and gives it a follow camera. A box chassis, raycast wheels and simplified tyre and drivetrain models replace the original controller. |
| [Geometry Collections](fracture.md) | Press **I** to apply a test impact to a moving endpoint of the last breakable weld. Watch for broken bonds under `physics.broken` in the report. Compare the before and after frames. | The bridge reads authored pieces and anchors. Without it, the converter can use box proxies. Welds approximate fracture and the converter flags inferred connections. |
| [Radial Force components](chaos-fields.md) | **B** fires the first nonzero pulse in the player. Use `engine.chaos.fireField(name)` for a specific component. | Continuous forces run at 90 Hz while enabled at import. Pulses run only when triggered. World positions stay fixed. Constant and linear falloff, velocity change, owner exclusion, object channel filters and per-body ignore flags are supported. |
| Cloth | Inspect `chaos.cloth` in `schwartz.json`. `engine.chaos.clothPoint(name, index)` reads a world position. Press **G** to toggle test wind. Set `wind` in m/s² to change the starting load. | The bridge reads the LOD 0 simulation triangles of cloth components or clothing bound to skeletal meshes. Zero MaxDistance values become world pins. Each panel uses a two-sided fabric material, bending and stretching links, gravity and collision with rigid bodies. |

The [optional physics features](modules.md) are selected by the imported profile. A vehicle or radial force needs no native bridge. With an exported bundle, omit `--physics-bridges` and point the converter at `scene.json`. The [vehicle](../examples/agent/chaos_vehicle_playtest.json) and [launcher](../examples/agent/chaos_field_playtest.json) checks use the names from the corresponding fixtures.

```sh
./schwartz --project collision-web playtest --steps "$PWD/examples/agent/chaos_field_playtest.json" --json
```

Agent steps can supply `drive` as `[vehicle, throttle, steer, brake]` or `fireField` as a name. Test `vehicle.NAME.contacts`, signed `vehicle.NAME.speed` in m/s or `cloth.NAME.INDEX.y`. For wind, pass `clothWind` as `[panel, x, y, z]` in m/s². Each cloth panel accepts up to 16,384 particles and 32,768 triangles. The converter rejects collapsed and non-manifold triangles. Inspect the warnings if a panel is absent or has no pins.

**Compatibility limits.** Schwartz implements its own solver. Arbitrary Unreal plugins, general Blueprint graphs, C++ gameplay, live skeletal animation, moving cloth attachments, cloth self-collision, Field System graphs and position drives still need separate work. Positive painted cloth travel limits and original render fabrics do not transfer. The importer can read constructed components from actor Blueprints. Only [supported Level Blueprint events](unreal-gameplay.md) run in the player.

## Run the demos

[Open Physics Lab](https://happycatkitten.github.io/Schwartz/#physics) for ten interactive demos. [Flow Lab](https://happycatkitten.github.io/Schwartz/#demo/physics-flow) shows variables and a delay from a saved Unreal graph. [Blueprint Lab](https://happycatkitten.github.io/Schwartz/#demo/physics-blueprint) uses the imported CollisionLab event graph with new geometry. [Rooftop run](https://happycatkitten.github.io/Schwartz/#demo/physics-walk) is an original walking course. [Linear actuator](https://happycatkitten.github.io/Schwartz/#demo/physics-slider) uses measured joint settings and a Schwartz key binding. See the [rebuild and test commands](../examples/showcase/PHYSICS.md). [DriveLab](https://happycatkitten.github.io/Schwartz/physics/drive/index.html) loads the project default and lets you switch between the three driving maps. The release players contain compiled Schwartz code and cooked scene data. Conversion reports and source packages stay local.

## Make one offline Physics Lab

The [local gallery builder](../examples/agent/physics_lab.py) embeds the standalone players in one HTML file. Pass converted projects for the car, radial force, fracture and cloth tabs, then optionally add the [vehicle course](unreal-startup.md) and [ragdoll](chaos-ragdoll.md). Choose the course's level directory using the project report. This bundle contains assets from the source projects. Keep the example local unless you have permission to share the contents.

```sh
python3 examples/agent/physics_lab.py SportsCar ChaosLab ShardLab ClothLab \
  --course DriveLab/levels/level-0003 --ragdoll RagdollLab --out PhysicsLab.html
```

### Source references for maintainers

The import contracts were checked against an installed Unreal 5.9 source tree. The relevant files include `LandscapeCollision.cpp`, `LandscapeEditorSubsystem.cpp`, `ConstraintTypes.h`, `JointSolverConstraints.cpp`, `RadialForceComponent.cpp`, `BodyInstance.cpp`, `ChaosWheeledVehicleMovementComponent.cpp`, `ChaosVehicleWheel.h`, `ClothingAsset.cpp`, `ClothSimulationModel.h` and `Chaos/XPBDSpringConstraints.cpp`. The Rust integrator and WebAssembly interface live in this repository. The native adapters use the installed editor APIs at conversion time.
