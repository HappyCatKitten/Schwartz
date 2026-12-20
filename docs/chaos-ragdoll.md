# Import a skeletal Physics Asset

The [physics importer](chaos.md) reads a placed Skeletal Mesh Component with an assigned Physics Asset. Turn on **Simulate Physics** in the level, or mark individual physics bodies as simulated in the asset. Enable physics collision, save the map and convert a trusted project with the native readers enabled.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal convert MyGame/MyGame.uproject --physics-bridges --out MyGameWeb --preview --open --json
```

Open `MyGameWeb/conversion/index.html` to check the imported physics counts. Press **Play** in `MyGameWeb/dist/index.html` to let the joints and bodies respond to gravity. The editor runs during extraction only. To read the asset with an existing compiled bridge, set `SCHWARTZ_RAGDOLL_PLUGIN` to its absolute `SchwartzRagdoll.uplugin` path outside the source project.

## What transfers

- The component supplies the active Physics Asset, placed transform, gravity switch and starting pose. Missing live pose buffers fall back to the reference pose. A body with default motion follows the component's simulation flag. Explicit kinematic bodies stay fixed.
- Each body uses its own bone-relative collision transform, mass, damping, friction and restitution. Single spheres, boxes and capsules retain their orientation. Complex or compound shapes use local box bounds and the converter records the approximation.
- The component supplies the collision profile for all body parts. Check per-body collision overrides separately.
- Joints use the parent reference frame and name both connected bodies explicitly. The source bundle records twist, swing 2 and swing 1 about the local X, Y and Z axes, in degrees. Linear and angular break thresholds and excluded body pairs also transfer. Translational joints become fixed at the attachment point and generate a warning.
- The bridge evaluates the original LOD 0 skin weights once and assigns each triangle to the physics body with the highest combined weight at its corners. Nonphysical child bones inherit their nearest ancestor's body. Unweighted faces attach to the nearest body. The rigid sections carry UVs, normals and material slots. The converter records a 1 mm render marker for a body without any assigned triangles when other sections exist. If the entire imported LOD is missing, it builds explicit box visuals instead.

The result is a segmented ragdoll. Seams can open where sections bend. Bone animation, live weighted skinning, muscle or motor drives, animation blending and changing poses from Blueprints require a separate implementation. Inspect the warnings before treating the result as a visual reference. The bridge currently limits each skeleton to 256 physics bodies, 250,000 source vertices and 500,000 source triangles. Shared [stage budgets](unreal-conversion.md) still apply.

## Reproduce the local check

The [fixture generator](../examples/agent/ragdoll_fixture.py) references the installed Unreal 5.9 editor's tutorial character and Physics Asset. It creates a new project with a rotated character above a collision mat. Keep locally generated Unreal content within the permissions for the original assets.

```sh
python3 examples/agent/ragdoll_fixture.py ../RagdollLab
./schwartz unreal export ../RagdollLab/RagdollLab.uproject --physics-bridges --out ../RagdollBundle
SCHWARTZ_RAGDOLL_SCENE="$PWD/../RagdollBundle/scene.json" python3 tests/toolkit_ragdoll.py
./schwartz unreal convert ../RagdollBundle/scene.json --out ../RagdollWeb --preview --json
./schwartz --project ../RagdollWeb playtest --steps "$PWD/examples/agent/chaos_ragdoll_playtest.json" --width 480 --height 270 --json
```

The [browser playtest](../examples/agent/chaos_ragdoll_playtest.json) checks the initial pose, the fall onto the mat and the three neck joint angles after 180 frames. It uses body and joint names from this tutorial asset.

On the tested 5.9 installation this asset produced 23 capsule bodies, 22 joints and 22 excluded collision pairs. The unweighted root needs one render marker. Each body maps to a named actor such as `Dummy-pelvis`. Inspect `ragdolls` and `constraints` in the export and the actor-level physics settings in `schwartz.json`. A regular animation-only character with no simulated bodies is outside this adapter's scope.
