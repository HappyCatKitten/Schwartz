# Run saved Level and Actor Blueprints in a browser

When you import a trusted Unreal source project, Schwartz can run supported events from the persistent Level Blueprint and placed Actor Blueprints. For example, a trigger can release a stationary prop, a key can fire an impulse and a second key can load another map. The [editor reader](../examples/agent/fracture_bridge/README.md) converts supported nodes to data. A small browser interpreter runs those instructions and dispatches physics actions to the Rust and WebAssembly solver.

![CollisionLab in the Schwartz browser player. A radial impulse has launched the blue sphere back into the trigger. The event messages appear at upper left.](media/unreal-gameplay.png)

[Try the browser demo](https://happycatkitten.github.io/Schwartz/#demo/physics-blueprint). The public version uses the saved events, poses, physics and destinations with new Schwartz geometry and lighting. Press **E** to launch, hold **K** to freeze and press **N** to change levels.

## Import your project

Follow the [toolkit setup](agent-toolkit.md#install). Set `UE_EDITOR` to a compatible UnrealEditor-Cmd executable. Opening an Unreal project can load project code and plugins. Only use sources you trust.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./import-unreal.sh /projects/MyGame/MyGame.uproject --out MyGameWeb --open
```

1. Open `MyGameWeb/dist/index.html`. The project launcher starts the game map and displays the level's bound keys during play. Use **Esc** to stop and **Play** to restart.
2. Open `MyGameWeb/conversion/index.html`. Each map's detailed report lists the converted events and ordered actions. Select **Actor Blueprints** and search by label, class or diagnostic. Check which event paths bound to real targets, then use **Inspect variables** to watch the values during play. Review dropped branches, missing components and unresolved travel destinations.
3. Agents can read `conversion/report.json`. Inspect `maps[].stats.gameplay_rules`, `gameplay_actions`, `gameplay_variables`, `travel` and `routes`. The project summary includes `actor_blueprints` when the editor found placed Blueprints. Each per-level report lists validated `gameplay` and a `gameplay_actors` inventory. For each instance, `events` counts inspected connected entry pins, `imported` counts chains the native reader understood, and `bound` counts those with valid runtime bindings. A zero event count can also mean the reader skipped the class before examining the graph. Check `unsupported` for details. A successful map conversion says the player built, without guaranteeing that every game system transferred.

The Linux shortcut enables `--physics-bridges` and `--all-maps`. When running the CLI directly, enable both to extract these rules and build the launcher. If you supply a prebuilt `SCHWARTZ_FRACTURE_PLUGIN`, rebuild it with the current gameplay reader. Offline `scene.json` imports reuse the extracted data without needing Unreal.

## Supported graphs

| Source | Behavior in the player |
| --- | --- |
| Event BeginPlay | Runs after physics profiles and the controller are installed, once per play session. |
| Keyboard pressed or released | Supports unmodified letters, digits, arrows, Enter, Backspace and Space. Bound level keys take precedence over demo shortcuts. Holding a key does not repeat the press. |
| OnActorBeginOverlap and OnActorEndOverlap | Placed TriggerBox or TriggerSphere emits changes for [eligible bodies and the walking player](chaos-channels.md). For one actor with multiple mesh components, the first entry and last exit fire the handlers. Physics telemetry still counts each component. |
| Component overlap events | A placed Blueprint may bind a fixed, query-only box or sphere by component name. Each eligible body can cause its own event. The actor’s own meshes are excluded. Actor-wide handlers require one unambiguous sensor. |
| Get and Set | Reads and writes Boolean, Integer (32-bit), real number or String members. Each instance starts with its saved values, including overrides. |
| Custom event and function calls | Expands a local call to a parameterless custom event or an impure, void Blueprint function on self. Skips recursive calls and calls with unsupported signatures or bodies. |
| Enhanced Input | The [walking adapter](chaos-character.md#enhanced-input) can translate keyboard movement and jump mappings that follow supported graph connections. |
| Branch | Evaluates a Boolean condition when execution reaches the node. Only the chosen output runs. |
| Sequence | Starts connected outputs in order. A waiting output lets later outputs start immediately. |
| Delay | Waits for 0–3,600 seconds of simulation time. A duration of zero yields until the next update. A second call to the same pending node is ignored. Exit play cancels outstanding waits. |
| PrintString | Displays literal plain text. Formatting and duration use the player's defaults. |
| FireImpulse | Fires the bound [radial field](chaos-fields.md) with its imported parameters and object filters. |
| AddImpulse | Targets a specific placed mesh component. Unreal centimetres and Z-up become metres and Y-up. Velocity Change uses the current cooked mass. No bone targeting. |
| SetSimulatePhysics | Freezes an unconstrained movable prop in place, keeping collision enabled, or resumes it from rest. A movable object that begins with simulation off can use a measured mass or a reported 1 kg fallback. Static meshes with static mobility, joints, vehicle chassis and attached bodies cannot toggle. |
| OpenLevel by name | Uses a literal `/Game/Maps/Package` or a unique short name with default options. The launcher resolves it to a converted file, creates a fresh instance and clears previous level state. A standalone single-map player cannot travel. |

Conditions and assignments can use literals, member reads, Boolean logic, equality, numeric comparisons, addition, subtraction and multiplication. The reader recognises specific built-in functions. It requires literal delays, messages, impulse parameters, simulation switches and map names. Targets must resolve to known level objects. If either arm of a branch has an unsupported call or a missing target, the importer skips the event chain and reports the reason.

Each graph can have up to 256 variables. A level can have 4,096 variables across all scopes, 512 event rules and 4,096 actions. Each event allows 64 actions across all its outputs, 256 expression nodes and 16 levels of nesting. Overlap changes are queued at physics ticks and delivered in order after each frame. JavaScript numbers hold real values. Integer arithmetic wraps at 32 bits. A non-finite arithmetic result stops that path and increments `gameplayErrors`.

The reader covers directly placed actors with native parent classes. Blueprint inheritance, dynamically spawned actors, arbitrary object references, parameterised functions, macros, loops, repeating timers, animation graphs, widgets, networking, streamed sublevels, custom C++ gameplay and save-game continuity require more work. This workflow needs source maps or an existing Schwartz export. It cannot run a packaged Unreal executable or a cooked archive.

## Play Pulse Lock

[Generate a small game in Unreal 5.9](../examples/agent/pulse_lock_fixture.py) and import the saved project using the same command as any other project. The two instances of `BP_Pulse` launch at different speeds. Five Level Blueprint events handle the instructions, gate entry and exit, scoring and restart. All seven event chains come from the saved map and its actors. The browser build uses the standard player.

![Pulse Lock in Schwartz. The cyan sphere has entered the gate and the player's first attempt scored Locked.](media/pulse-lock.png)

With the toolkit installed and `UE_EDITOR` set, run these commands from the repository root using fresh output directories.

```sh
python3 examples/agent/pulse_lock_fixture.py ../PulseLock
./import-unreal.sh ../PulseLock/PulseLock.uproject --out ../PulseWeb --size 64 --json
```

Open `../PulseWeb/dist/index.html`. Press **J** to launch both spheres, then **K** when the cyan sphere reaches the gate and **Lock now** appears. The first attempt decides the round. Press **R** to reload the map. To watch `InGate`, `Finished` and the two launch counters, choose **Inspect variables** in `../PulseWeb/conversion/index.html`.

The two [win](../examples/agent/pulse_lock_win_playtest.json) and [miss](../examples/agent/pulse_lock_miss_playtest.json) scripts check 59 conditions at fixed simulation frames. The [release test](../examples/agent/pulse_lock_release.cjs) uses Playwright to send real keys through the launcher and verify that both restarts load fresh levels. It runs with HTTP requests blocked.

```sh
for outcome in win miss; do
  ./schwartz --project ../PulseWeb/levels/level-0001 playtest \
    --steps "$PWD/examples/agent/pulse_lock_${outcome}_playtest.json" \
    --out "checks/$outcome" --json
done
node examples/agent/pulse_lock_release.cjs ../PulseWeb
```

## Test two instances of one Actor Blueprint

[ActorLab](../examples/agent/blueprint_actor_fixture.py) generates a real UE 5.9 project and reopens its saved map. It places two instances of `BP_Pulse` with different `bHeavy` values and masses. Press **J** to run each instance’s `Launch` event. Both counters increase, simulation starts and each sphere receives its own velocity. Restarting restores the two saved states.

![ActorLab running in the Schwartz browser player with a separate launch count and weight flag for each sphere](media/actor-lab.png)

Use fresh directories and set `UE_EDITOR` as shown above.

```sh
python3 examples/agent/blueprint_actor_fixture.py ../ActorLab
./import-unreal.sh ../ActorLab/ActorLab.uproject --out ../ActorWeb --size 64 --json
game=../ActorWeb/levels/level-0001
python3 examples/agent/blueprint_actor_playtest.py "$game" > ../actor-steps.json
./schwartz --project "$game" playtest --steps "$PWD/../actor-steps.json" --out checks/actors --json
```

Open `../ActorWeb/conversion/index.html` and choose **Inspect variables**. The inspector groups members by the saved object name. The [playtest generator](../examples/agent/blueprint_actor_playtest.py) resolves the actual object names from each physics target. It checks 30 conditions, including both launch counts and heights after 18 simulation frames. Running the generator with `--function` in another fresh directory replaces the custom event with a Blueprint function. Both versions passed the same browser test.

Both actors receive Player 0 input and explicitly leave J unconsumed. A higher-priority consuming actor can suppress lower-priority bindings. The importer skips ambiguous conflicting handlers and records a warning if it cannot recover their order. Dynamic changes to the input stack are outside this model.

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
