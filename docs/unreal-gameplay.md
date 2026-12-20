# Play a saved Level Blueprint in a browser

When you import a trusted Unreal source project, Schwartz can run a set of events from each saved map. For example, a trigger can release a stationary prop, a key can fire an impulse and a second key can load another map. The [editor reader](../examples/agent/fracture_bridge/README.md) converts supported nodes to data. A small browser interpreter runs those instructions and dispatches physics actions to the Rust and WebAssembly solver.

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
3. Agents can read `conversion/report.json`. Inspect `maps[].stats.gameplay_rules`, `gameplay_actions`, `gameplay_variables`, `travel` and `routes`. The per-level reports include the validated `gameplay` list. A successful map conversion says the player built, without guaranteeing that every game system transferred.

The Linux shortcut enables `--physics-bridges` and `--all-maps`. When running the CLI directly, enable both to extract these rules and build the launcher. If you supply a prebuilt `SCHWARTZ_FRACTURE_PLUGIN`, rebuild it with the current gameplay reader. Offline `scene.json` imports reuse the extracted data without needing Unreal.

## Supported graphs

| Source | Behavior in the player |
| --- | --- |
| Event BeginPlay | Runs after physics profiles and the controller are installed, once per play session. |
| Keyboard pressed or released | Supports unmodified letters, digits, arrows, Enter, Backspace and Space. Bound level keys take precedence over demo shortcuts. Holding a key does not repeat the press. |
| OnActorBeginOverlap and OnActorEndOverlap | Placed TriggerBox or TriggerSphere emits changes for [eligible bodies and the walking player](chaos-channels.md). For one actor with multiple mesh components, the first entry and last exit fire the handlers. Physics telemetry still counts each component. |
| Get and Set | Reads and writes nonreplicated level members of type Boolean, Integer (32-bit), real number or String. Play starts with the saved class defaults. |
| Branch | Evaluates a Boolean condition when execution reaches the node. Only the chosen output runs. |
| Sequence | Starts connected outputs in order. A waiting output lets later outputs start immediately. |
| Delay | Waits for 0–3,600 seconds of simulation time. A duration of zero yields until the next update. A second call to the same pending node is ignored. Exit play cancels outstanding waits. |
| PrintString | Displays literal plain text. Formatting and duration use the player's defaults. |
| FireImpulse | Fires the bound [radial field](chaos-fields.md) with its imported parameters and object filters. |
| AddImpulse | Targets a specific placed mesh component. Unreal centimetres and Z-up become metres and Y-up. Velocity Change uses the current cooked mass. No bone targeting. |
| SetSimulatePhysics | Freezes an unconstrained movable prop in place, keeping collision enabled, or resumes it from rest. A movable object that begins with simulation off can use a measured mass or a reported 1 kg fallback. Static meshes with static mobility, joints, vehicle chassis and attached bodies cannot toggle. |
| OpenLevel by name | Uses a literal `/Game/Maps/Package` or a unique short name with default options. The launcher resolves it to a converted file, creates a fresh instance and clears previous level state. A standalone single-map player cannot travel. |

Conditions and assignments can use literals, member reads, Boolean logic, equality, numeric comparisons, addition, subtraction and multiplication. The reader recognises specific built-in functions. It requires literal delays, messages, impulse parameters, simulation switches and map names. Targets must resolve to known level objects. If either arm of a branch has an unsupported call or a missing target, the importer skips the event chain and reports the reason.

The persistent Level Blueprint can have up to 256 variables, 512 event rules and 4,096 actions. Each event allows 64 actions across all its outputs, 256 expression nodes and 16 levels of nesting. Overlap changes are queued at physics ticks and delivered in order after each frame. JavaScript numbers hold real values. Integer arithmetic wraps at 32 bits. A non-finite arithmetic result stops that path and increments `gameplayErrors`.

Custom game C++, actor graphs, Enhanced Input mapping contexts, custom functions, macros, loops, repeating timers, animation graphs, widgets, networking, streamed sublevels and save-game continuity require more work. This workflow needs source maps or an existing Schwartz export. It cannot run a packaged Unreal executable or a cooked archive.

## Test variables and control flow

[Try Flow Lab in your browser](https://happycatkitten.github.io/Schwartz/#demo/physics-flow). Watch the pending delay finish, then press **K** or tap **Press K**. The counter increases and the switch changes between true and false. The public scene keeps the saved Blueprint instructions and uses original Schwartz geometry.

In any converted level with variables, add `?play=1&variables=1` to the single-map player URL to inspect current values. For levels with one bound key, the panel includes a button that sends one press and release.

The [FlowLab generator](../examples/agent/blueprint_flow_fixture.py) creates a map in Unreal Editor, compiles its Level Blueprint, saves it and checks the graph after loading the map again. With `UE_EDITOR` set and the toolkit installed, choose fresh directories and run these commands from the repository root.

```sh
python3 examples/agent/blueprint_flow_fixture.py ../FlowLab
./schwartz unreal convert ../FlowLab/FlowLab.uproject --physics-bridges --out ../FlowWeb --size 64
./schwartz --project ../FlowWeb playtest \
  --steps "$PWD/examples/agent/blueprint_flow_playtest.json" --out checks/flow --json
```

Open `../FlowWeb/dist/index.html` and click **Play**. The first Sequence output waits one second before printing **Later**. The second prints **Ready** immediately. Press **K** twice to see **On** and **Off**. The [automated test](../examples/agent/blueprint_flow_playtest.json) checks both branch outputs and the values of `variable.PressCount`, `variable.bArmed` and `pendingDelays`. Press **Esc** and play again to reset both variables. The UE 5.9 example passed 25 assertions over 69 frames in the browser.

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
