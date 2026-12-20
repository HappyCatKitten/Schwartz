# Build the interactive Physics Lab scenes

Install the [Agent Toolkit](../../docs/agent-toolkit.md#install). Run the commands from the Schwartz checkout, using fresh output directories. Each generator keeps its editable scene separate from the release player.

| Player | Imported data | Authored in Schwartz |
| --- | --- | --- |
| [Blueprint Lab](https://happycatkitten.github.io/Schwartz/#demo/physics-blueprint) | The two [CollisionLab maps](../../docs/unreal-gameplay.md#reproduce-the-two-map-test), eight Level Blueprint event chains, joint and body data, trigger and map travel | Primitive meshes, lighting, floor marks and lab walls |
| [Rooftop run](https://happycatkitten.github.io/Schwartz/#demo/physics-walk) | A manually authored interchange file using movement settings verified in the [UE first-person template](../../docs/chaos-character.md) | The entire course, milestones and materials |
| [Flow Lab](https://happycatkitten.github.io/Schwartz/#demo/physics-flow) | [Two saved Level Blueprint events](../../docs/unreal-gameplay.md#test-variables-and-control-flow), two variables, Sequence, Delay and Branch | Paired terminals, lighting and live variable display |
| [Linear actuator](https://happycatkitten.github.io/Schwartz/#demo/physics-slider) | [Two bodies and a slider](../agent/slider_lab_settings.json) exported from an Unreal 5.9 test map | Machinery, lighting and the E key impulse |

First convert CollisionLab and FlowLab following the linked guides. The other generators need no editor.

```sh
mkdir -p ../labs
python3 examples/agent/blueprint_lab.py ../BlueprintLab ../labs/BlueprintLab
python3 examples/agent/flow_lab.py ../FlowWeb ../labs/FlowLab
python3 examples/agent/walking_lab.py ../WalkBundle
./schwartz unreal convert ../WalkBundle/scene.json --out ../labs/WalkLab --json
python3 examples/agent/slider_lab.py examples/agent/slider_lab_settings.json ../labs/SliderLab

./schwartz --project ../labs/BlueprintLab/levels/level-0001 playtest --steps "$PWD/examples/agent/chaos_gameplay_playtest.json" --json
node examples/agent/gameplay_playtest.cjs ../labs/BlueprintLab
./schwartz --project ../labs/FlowLab playtest --steps "$PWD/examples/agent/blueprint_flow_playtest.json" --json
./schwartz --project ../labs/WalkLab playtest --steps "$PWD/examples/agent/walking_lab_playtest.json" --json
./schwartz --project ../labs/SliderLab playtest --steps "$PWD/examples/agent/slider_lab_playtest.json" --json
```

To stage all ten cards, point `physics.py` at the original five single-map projects (SportsCar, ChaosLab, ShardLab, ClothLab and RagdollLab), the three-map [driving project](../../docs/unreal-startup.md), and the new demo directory. The script renders WebP covers using Playwright and FFmpeg. Set `CHROME_BIN` to your browser if needed.

```sh
python3 examples/showcase/physics.py ../projects ../DriveProject ../gallery/physics --gameplay ../labs
node examples/showcase/physics_test.cjs http://127.0.0.1:8000/
```

The last command expects a running gallery server. It checks all ten cards, mobile layout, keyboard focus inside the nested launcher, map travel, movement, variable values, keyboard and on-screen controls, next demo and restart. Publish the release pages, covers and manifest only. Keep the two map files beside their launcher.
