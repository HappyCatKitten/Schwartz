# Play a saved Level Blueprint in a browser

When you import a trusted Unreal source project, Schwartz can run a set of events from each saved map. For example, a trigger can release a stationary prop, a key can fire an impulse and a second key can load another map. The [editor reader](../examples/agent/fracture_bridge/README.md) extracts literal actions. The player dispatches those actions to the Schwartz Rust and WebAssembly solver.

![CollisionLab in the Schwartz browser player. A radial impulse has launched the blue sphere back into the trigger. The event messages appear at upper left.](media/unreal-gameplay.png)

[Try the browser demo](https://happycatkitten.github.io/Schwartz/#demo/physics-blueprint). The public version uses the saved events, poses, physics and destinations with new Schwartz geometry and lighting. Press **E** to launch, hold **K** to freeze and press **N** to change levels.

## Import your project

Follow the [toolkit setup](agent-toolkit.md#install). Set `UE_EDITOR` to a compatible UnrealEditor-Cmd executable. Opening an Unreal project can load project code and plugins. Only use sources you trust.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./import-unreal.sh /projects/MyGame/MyGame.uproject --out MyGameWeb --open
```

1. Open `MyGameWeb/dist/index.html`. The project launcher starts the game map and displays the level's bound keys during play. Use **Esc** to stop and **Play** to restart.
2. Open `MyGameWeb/conversion/index.html`. Each map's detailed report lists the converted events and ordered actions. Review dropped branches, missing components and unresolved travel destinations.
3. Agents can read `conversion/report.json`. Inspect `maps[].stats.gameplay_rules`, `gameplay_actions`, `travel` and `routes`. The per-level reports include the validated `gameplay` list. A successful map conversion says the player built, without guaranteeing that every game system transferred.

The Linux shortcut enables `--physics-bridges` and `--all-maps`. When running the CLI directly, enable both to extract these rules and build the launcher. If you supply a prebuilt `SCHWARTZ_FRACTURE_PLUGIN`, rebuild it with the current gameplay reader. Offline `scene.json` imports reuse the extracted data without needing Unreal.

## Supported graphs

| Source | Behavior in the player |
| --- | --- |
| Event BeginPlay | Runs after physics profiles and the controller are installed, once per play session. |
| Keyboard pressed or released | Supports unmodified letters, digits, arrows, Enter, Backspace and Space. Bound level keys take precedence over demo shortcuts. Holding a key does not repeat the press. |
| OnActorBeginOverlap and OnActorEndOverlap | Placed TriggerBox or TriggerSphere emits changes for [eligible bodies and the walking player](chaos-channels.md). For one actor with multiple mesh components, the first entry and last exit fire the handlers. Physics telemetry still counts each component. |
| PrintString | Displays plain text. Formatting and duration use the player's defaults. |
| FireImpulse | Fires the bound [radial field](chaos-fields.md) with its imported parameters and object filters. |
| AddImpulse | Targets a specific placed mesh component. Unreal centimetres and Z-up become metres and Y-up. Velocity Change uses the current cooked mass. No bone targeting. |
| SetSimulatePhysics | Freezes an unconstrained movable prop in place, keeping collision enabled, or resumes it from rest. A movable object that begins with simulation off can use a measured mass or a reported 1 kg fallback. Static meshes with static mobility, joints, vehicle chassis and attached bodies cannot toggle. |
| OpenLevel by name | Uses a literal `/Game/Maps/Package` or a unique short name with default options. The launcher resolves it to a converted file, creates a fresh instance and clears previous level state. A standalone single-map player cannot travel. |

The reader follows straight execution wires in the persistent Level Blueprint. Each chain needs literal inputs and resolvable local targets. If a node or argument is unsupported, the reader skips that chain instead of running a partial sequence. Each level supports up to 512 rules, 64 actions per chain and 4,096 actions in total. Overlap changes are queued at physics ticks and delivered in order after the browser draws each frame.

Custom game C++, actor graphs, Enhanced Input mapping contexts, dynamic values, branches, timers, animation graphs, widgets, networking, streamed sublevels and save-game continuity require more work. This workflow needs source maps or an existing Schwartz export. It cannot run a packaged Unreal executable or a cooked archive.

## Reproduce the two-map test

These commands create a fresh UE 5.9 project and save its graph through the editor. Run them from the Schwartz checkout with the toolkit's browser dependencies installed. Use fresh directories.

```sh
python3 examples/agent/chaos_fixture.py --gameplay ../CollisionLab
./import-unreal.sh ../CollisionLab/CollisionLab.uproject --out ../BlueprintLab --size 64 --json
./schwartz --project ../BlueprintLab/levels/level-0001 playtest \
  --steps "$PWD/examples/agent/chaos_gameplay_playtest.json" --out checks/inputs --json
node examples/agent/gameplay_playtest.cjs ../BlueprintLab
```

In CollisionLab, watch the blue sphere fall through the trigger. Press **E** when it settles to launch it back through the box. Hold **K** to freeze the sphere, release to resume and press **I** to give it an upward impulse. **N** opens NextLab.

The two-map UE 5.9 fixture converted eight event chains with nine actions. The player passed 33 assertions over 137 frames. The release test opened NextLab through the imported N key, then returned to CollisionLab through the map selector.

The [fixed-step test](../examples/agent/chaos_gameplay_playtest.json) uses `pressKey` and `releaseKey` with browser codes such as `KeyK`. It checks ordered events, body motion, `body.DropSphere.simulating` and the requested `nextLevel` without unloading the test harness. The [release test](../examples/agent/gameplay_playtest.cjs) uses real keyboard input and verifies that the second map actually starts. For a first-person map, see the [walking and trigger test](chaos-character.md).
