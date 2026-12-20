# Walk an imported Unreal map

When the default pawn derives from Unreal's `Character`, Schwartz can start a first-person player at the selected PlayerStart. The importer reads the map's GameMode override or the project's `GlobalDefaultGameMode`. A placed character set to **Auto Possess Player 0** takes priority, including in a level without a PlayerStart. A selected preview camera affects inspection only.

Use a trusted project with the [Unreal converter](unreal-conversion.md). Launching the editor can run project code. These commands create a fresh web build.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal convert MyGame/MyGame.uproject --out MyWalkWeb --open --json
```

Press **Play**, move with **WASD**, turn with the mouse, jump with **Space**, and press **R** to respawn. **Escape** exits play. For a first-person launch, open the built `dist/index.html` with `?play=1` appended to the URL.

Walking activates when an imported character profile loads. A spawn marker by itself leaves void stages in flight mode. The SDK's `engine.play(2)` still starts at the preview camera in flight mode. A fall 130 metres below the starting feet triggers respawn. Ordinary imported maps support actor coordinates up to 5,000 metres on each axis.

## Enhanced Input

Add `--physics-bridges` to the Unreal export or conversion command, or use `./import-unreal.sh`. With a supported first-person pawn, Schwartz follows saved input action wires into **Jump** and **Add Movement Input**. It follows the controller’s startup graph to literal mapping contexts and reads the mapped keys. It recognises two-axis movement, YXZ swizzling, axis negation and simple jump triggers. The generated player shows the resulting controls. Check `startup.keyboard` for context and action paths, and `character.keys` for the editable browser bindings.

The UE 5.9 first-person test map transferred nine keys, covering WASD, the four arrows and Space. The [keyboard playtest](../examples/agent/blueprint_input_playtest.json) checks that releasing W leaves Up active, then checks jumping, landing and strafing. The test commands below use the template’s saved keyboard layout.

This adapter covers one walking controller. Dynamic mapping changes, gamepad axes, touch actions, arbitrary triggers, other abilities and the full player graph still need work. If the reader cannot establish a complete supported layout, the player retains its default WASD and Space controls.

## What the importer reads

- `startup.status` in `conversion/report.json` identifies `spawned_character` or `placed_character`. A supported conversion reports `stats.characters: 1`. Check the warnings if a Character lacks a walking movement component, PlayerStart, or collision surfaces.
- `startup.character` records Unreal coordinates and dimensions in centimetres. As in Unreal's `GameModeBase.cpp`, the default spawn uses the start location and yaw. The importer subtracts the standing capsule half-height to place the feet, swaps Y and Z, and stores an editable spawn in metres. Multiple starts use the first actor path without occupancy checks.
- `character.walk_speed` and `character.jump_speed` in `schwartz.json` are the CharacterMovement component's Max Walk Speed and Jump Z Velocity in metres per second. Rebuild after editing them. Collision surfaces must permit Pawn queries. A trigger can overlap the player without blocking movement. See [collision profiles](chaos-channels.md).

The web build adds the optional `chaos_character` module when the converted scene has an active walking character. It applies these editable `character` settings in the Rust controller.

| Setting | Effect |
| --- | --- |
| `radius`, `half_height` | Standing capsule dimensions in metres. Contacts and Pawn trigger queries share the same stack of overlapping spheres. |
| `eye_height` | Camera height above the feet, including the capsule half-height and Unreal's Base Eye Height. |
| `max_step` | Maximum rise in metres when stepping onto a near-horizontal box. |
| `walkable_floor_z` | Minimum upward normal component for walking on slopes. This uses Unreal's name for the upward axis. |
| `gravity_scale` | Multiplier on world gravity for the player alone. |

Respawn retains these settings. Builds with the `checkpoint` feature also save the profile. The controller approximates a capsule, with half-height limited to 20 times the radius to keep contact checks bounded. It uses Schwartz acceleration, braking and jump timing. Custom movement modes, animation graphs, camera rigs, weapons and Blueprint code require separate work.

## Reproduce the first-person test

With the [toolkit dependencies](agent-toolkit.md#install) and the UE 5.9 first-person Blueprint template installed, run the commands below from the Schwartz checkout. The [fixture script](../examples/agent/character_fixture.py) copies the original map, external actors, Blueprints and standard content packs into a new local project. The optional `--trigger` step opens the copy in the editor and adds a query-only box called WalkGate. Only this test needs that trigger. Keep template content local unless you have permission to share it.

```sh
python3 examples/agent/character_fixture.py ../WalkLab --trigger
./schwartz unreal export ../WalkLab/WalkLab.uproject --out ../WalkBundle --physics-bridges --json
SCHWARTZ_CHARACTER_SCENE=../WalkBundle/scene.json python3 tests/toolkit_chaos_character.py
./schwartz unreal convert ../WalkBundle/scene.json --out ../WalkWeb --json
./schwartz --project ../WalkWeb playtest --steps "$PWD/examples/agent/blueprint_input_playtest.json" --out checks/keys --json
./schwartz --project ../WalkWeb playtest --steps "$PWD/examples/agent/chaos_character_playtest.json" --width 320 --height 180 --out checks/walk --json
```

The [416-frame test](../examples/agent/chaos_character_playtest.json) checks that the player starts on the raised platform, walks through WalkGate at 6 m/s, jumps, lands, hits a wall and respawns. The UE 5.9 template run passed 34 assertions. Check `passed` and each step's `failed` list in the JSON output.

| Frame | `overlap.WalkGate/$player` | `beginOverlap.WalkGate/$player` | `endOverlap.WalkGate/$player` |
| --- | --- | --- | --- |
| 30, on platform | false | 0 | 0 |
| 42, inside gate | true | 1 | 0 |
| 50, beyond gate | false | 0 | 1 |

The event counts cover each step. The overlap value describes the final frame of that step. This test assumes the installed template's original map layout and default movement speeds.
