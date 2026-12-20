# Start a converted Unreal vehicle project

If the controlled pawn is a Character, follow the [walking import guide](chaos-character.md). For keyboard actions and map travel, see [Level Blueprint support](unreal-gameplay.md).

An Unreal driving map can contain a road and a PlayerStart while its car appears only during gameplay. Schwartz reads the map's GameMode and [four-wheel vehicle](chaos-vehicles.md) defaults to recreate that starting state. This requires a compatible Unreal Editor, the original project content and an enabled Chaos Vehicles plugin.

Use a project you trust. Opening a project can execute native plugins and Blueprint construction scripts. To convert and open its default map from the Schwartz checkout, run

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal convert MyGame/MyGame.uproject --out MyGameWeb --preview --open --json
```

Press **Play** to follow the imported vehicle. Use **W/S** to drive, **A/D** to steer and **Space** to brake. In `MyGameWeb/conversion/report.json`, check `startup.status` and `stats.vehicles`. The project keeps the startup record under `unreal.startup` in `schwartz.json`. A saved `scene.json` bundle needs a fresh export to pick up new startup information.

## Selection order

1. A placed pawn with **Auto Possess Player** set to **Player 0** takes precedence. If that pawn has a supported vehicle controller, the player follows it. The adapter reports `placed_vehicle`.
2. With no such pawn, the importer checks the level's **GameMode Override** in World Settings. If unset, it reads `GlobalDefaultGameMode` from the GameMapsSettings section of `Config/DefaultEngine.ini`. The `--content-only` path reads that class reference from the original project without copying the original configuration into the temporary project. Project-specific C++ classes still require a compatible build.
3. For a supported default pawn, the editor creates a transient instance at the PlayerStart location with its yaw, reads its configured components and destroys the instance. It never saves that instance to the map. The exported vehicle receives the label `PlayerVehicle`, and `startup.status` is `spawned_vehicle`.

If a map has several PlayerStarts, the first by actor path gives a reproducible result. Unreal can instead select different starts depending on occupancy or custom logic. A full export without starts or placed vehicles can use the World Settings location. A partial region without a PlayerStart skips this fallback.

The importer reads class defaults and the constructed vehicle. It does not execute BeginPlay, custom possession or spawning code, URL overrides, map-prefix rules, controllers, UI, or gameplay scripts. Inspect `unsupported_pawn`, `no_default_pawn` and `unresolved` statuses before relying on the result. The ordinary player still supports scene inspection, free flight and driving available converted vehicles. These rules follow the editor data used by `GameInstance.cpp` and `GameModeBase.cpp` in the installed Unreal 5.9 source.

## Reproduce the startup tests

The [fixture generator](../examples/agent/startup_fixture.py) uses a locally installed UE 5.9 Vehicle Advanced template. Choose fresh output directories. The two test maps each have one PlayerStart and no placed car. DriveLab uses the project's GameMode. Override sets it explicitly on the level.

The template's third map, `Lvl_VehicleBasic`, stores the course in World Partition packages. The generator copies `__ExternalActors__` and `__ExternalObjects__` and omits the verified `VehicleBasic.umap` redirector from the new project. Regenerate older fixtures to include the course.

```sh
python3 examples/agent/startup_fixture.py ../StartupLab
./schwartz unreal export ../StartupLab/DriveLab.uproject --content-only --out ../SpawnBundle
SCHWARTZ_STARTUP_SCENE=../SpawnBundle/scene.json python3 tests/toolkit_startup.py
./schwartz unreal convert ../SpawnBundle/scene.json --out ../SpawnWeb --preview --json
./schwartz unreal convert ../StartupLab/DriveLab.uproject --map /Game/Maps/Override --out ../OverrideWeb --preview --json
```

Check each report's `startup.source`. Expect `project` for the first map and `map` for the second. Template assets stay on your machine unless you choose to share them.

## Test the multi-map launcher

With the [toolkit's Playwright and Chromium dependencies](agent-toolkit.md#install) installed, convert the same fixture into a fresh output directory and run the [browser smoke test](../examples/agent/startup_playtest.cjs).

```sh
./schwartz unreal convert ../StartupLab/DriveLab.uproject --all-maps --physics-bridges --landscapes --out ../DriveProject --json
node examples/agent/startup_playtest.cjs ../DriveProject
```

The test opens every level listed in the conversion report, checks that **Escape** exits play, and restarts the last level. It checks the Landscape collision grid on the template course. On all three levels it waits for four grounded wheels and holds **W** until the speedometer registers movement. To check braking separately, run `./schwartz --project ../DriveProject/levels/level-0003 playtest --steps "$PWD/examples/agent/startup_playtest.json" --json` on the course. Confirm its level ID in `conversion/report.json` first. The script prints JSON and leaves the converted files unchanged. Set `SCHWARTZ_GPU=software` for software rendering or `CHROME_BIN` to select an installed Chromium browser.
