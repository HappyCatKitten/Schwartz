# Driving an imported Chaos vehicle

Place a four-wheel Chaos vehicle on a collision-enabled road or configure
the [startup GameMode and a PlayerStart](unreal-startup.md). Save the map.
If an existing vehicle has Auto Possess Player set to Player 0, Schwartz
selects it before consulting GameMode.

Use a trusted project with the Chaos Vehicles plugin enabled and a compatible
local editor. The first command runs Unreal. The second runs entirely offline
and can be repeated after editing the manifest. Choose fresh output folders.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal export MyGame/MyGame.uproject --map /Game/Maps/Track --out TrackBundle
./schwartz unreal convert TrackBundle/scene.json --out TrackWeb --preview --json
```

Open `TrackWeb/conversion/index.html` to check the imported actors, material
warnings and vehicle count. Open `TrackWeb/dist/index.html` and press **Play**.
The camera follows the first car. Orange tyre indicators show front and rear
contacts in left-to-right order. The speed readout is signed km/h.

| Control | Action |
| --- | --- |
| W/S or ↑/↓ | Accelerate or reverse, braking before changing direction |
| A/D or ←/→ | Steer with speed-sensitive assistance |
| Space | Brake |
| R | Reset the car |
| H | Hide or show the HUD |
| Esc | Return to the preview camera |

## What transfers

The editor adapter reads the placed actor's
`ChaosWheeledVehicleMovementComponent`, wheel class defaults, socket positions,
offsets, unit-scale actor pose, engine and transmission settings. It exports
rigid static mesh components on the pawn. The chassis and its accessories form
one render group. A component centred near a wheel position is assigned to that
wheel. Negative scales are preserved for mirrored wheels.

Schwartz drives the car with its own four-ray suspension and tyre contact solver.
The editable profile lives under `chaos.vehicles` in `schwartz.json`. Its
`chassis` references a dynamic box body. Each `wheels` entry references a
passive visual actor, in FL, FR, RL, RR order. Use `null` for an invisible
wheel. The cooker resolves each visual to its material-split draw range.

| UE information | Schwartz approximation |
| --- | --- |
| Wheel centres and radii | Two symmetrical axles, mean track, common radius, metres, local −Z forward |
| Vehicle mass and dimensions | Kilograms, one estimated chassis box and four equally loaded struts |
| Suspension travel, spring rate, damping ratio | Sum of raise and drop, effective stiffness in N/m and viscous damping in N·s/m. The fit reserves at least 20% of travel at rest. |
| Torque and gearing | Peak torque times first reduction and efficiency divided by radius. Maximum speed uses top gearing and maximum rpm. |
| Steering, brakes, friction | Mean front angle, summed brake torque converted to force, mean friction multiplier |

The transfer omits Blueprint execution, animation, gear changes, torque curves,
differential behaviour, wheel-specific tyres and the original physics asset.
Skinned-only bodies or missing rigid wheels use labelled box and cylinder
proxies. Unsupported wheel counts or scaled pawns fall back to ordinary scene
export with a warning. A missing plugin prevents vehicle detection. Check
`stats.vehicles` before assuming a car was imported.

When Unreal cannot export a base colour graph, the converter can assign
approximate rubber, alloy, trim, tinted glass or amber paint by material name.
Each replacement is listed in the conversion report. Shared paint and glass
masks can still look solid. Inspect the result before using it as a visual
reference.

## Programmatic control

In a running Schwartz scene with the vehicle module installed, use the vehicle
name from the profile. The player supplies keyboard input to the followed car.
Release that controller before sending raw inputs.

```js
engine.chaos.followVehicle(null)
engine.chaos.drive("SportsCar", { throttle: 0.6, steer: 0.08, brake: 0 })
engine.draw(1 / 60)
const { speed, contacts, wheels } = engine.chaos.vehicle("SportsCar")
console.log(speed, contacts, wheels[0].compression)
engine.chaos.resetVehicle("SportsCar")
```

Throttle and steering range from −1 to 1. Brake ranges from 0 to 1. Speed is
in m/s and compression in metres. The standalone release player keeps the
engine private. Use the SDK or an agent build for scripted checks.

## Verification

To generate a local test project from an installed UE 5.9 Vehicle Advanced
template, set `UE_EDITOR` as above and run these commands from the repository.
The new folder must be outside the Unreal installation. Keep the generated
template assets local unless you have permission to share them.

```sh
python3 examples/agent/vehicle_fixture.py ../DriveLab
./schwartz unreal convert ../DriveLab/DriveLab.uproject --out ../DriveLabWeb --preview
```

Run `python3 tests/toolkit_chaos_vehicle.py` for offline coverage of SI units,
actor transforms, proxy geometry, profile validation and missing plugins.
A local UE 5.9 test used a placed Vehicle Advanced sports-car Blueprint on a
flat collision box. The adapter imported 19,692 car triangles across eleven
draws, including its body, lights and four separate wheel groups. The Blueprint
and Unreal assets are local test inputs and are excluded from this repository.

The adapter was written for the editor properties exposed by the UE 5.9 Chaos
Vehicles plugin. The local `ChaosVehicleWheel.h`,
`ChaosVehicleMovementComponent.cpp` and
`ChaosWheeledVehicleMovementComponent.cpp` helped identify spring units, wheel
reference positions and offsets. The Schwartz runtime and adapter contain no
Epic implementation code.
