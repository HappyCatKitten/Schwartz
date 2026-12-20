# Geometry Collection import

The optional **SchwartzFracture** plugin reads rigid pieces from a Geometry Collection in the Unreal Editor. It exports rest geometry to ordinary GLBs. The browser build uses Schwartz rigid bodies and breakable welds. No editor binaries ship with a game.

## Build and verify on Linux

Use the same installed Unreal Editor for the bridge build and export. The tested version is 5.9. Only build trusted plugin source and open trusted projects. Run these commands from the Schwartz checkout with the toolkit's Python dependencies installed. Use fresh output directories outside the project you are importing.

```bash
export UE_EDITOR=/path/to/UE_5.9/Engine/Binaries/Linux/UnrealEditor-Cmd
mkdir -p /tmp/schwartz-lab
python examples/agent/fracture_build.py \
  examples/agent/fracture_bridge/SchwartzFracture.uplugin /tmp/schwartz-lab/build
export SCHWARTZ_FRACTURE_PLUGIN=/tmp/schwartz-lab/build/Plugins/SchwartzFracture/SchwartzFracture.uplugin

python examples/agent/fracture_fixture.py /tmp/schwartz-lab/project
SCHWARTZ_FRACTURE_SCENE=/tmp/schwartz-lab/project/export/scene.json \
  python tests/toolkit_fracture.py
```

The test creates three custom triangular prisms in an editor asset, stacks them under a root cluster, anchors the bottom one, then saves and reloads the level. It checks the actual exported triangles, anchors and imported joints. The plugin stays in a separate build project. The commandlet loads it for the current launch while the environment variable is set. Unset the variable to disable it.

To verify the fallback against the same project, run a second export without the native reader.

```bash
env -u SCHWARTZ_FRACTURE_PLUGIN ./schwartz unreal export \
  /tmp/schwartz-lab/project/ShardLab.uproject --map /Game/ShardMap --out /tmp/schwartz-lab/proxy
SCHWARTZ_FRACTURE_SCENE=/tmp/schwartz-lab/project/export/scene.json \
  SCHWARTZ_FRACTURE_PROXY=/tmp/schwartz-lab/proxy/scene.json python tests/toolkit_fracture.py
```

The sample's three prisms total 24 rendered triangles. Their repeated geometry shares one GLB. The fallback creates three boxes totalling 36 triangles and loses the authored fixed anchor. The fixture's source graph can be regenerated empty by the editor. In that case the two welds are inferred.

## What survives conversion

Each visible rigid piece gets its own world transform, material sections, first UV channel and normals when available. Identical geometry and materials within the asset reuse GLBs. Inspect `scene.json` under `fractures` for the source, hierarchy, anchor indices, damage levels, piece count and weld count. The corresponding `actors` entries identify the original bone. Positions are Unreal centimetres until conversion.

Convert the exported test or a project of your own.

```bash
./schwartz unreal convert /tmp/schwartz-lab/project/export/scene.json \
  --out /tmp/schwartz-lab/browser --build
./schwartz unreal export /path/to/Island.uproject --map /Game/Maps/Island --out /tmp/island-export
```

## Approximations and limits

- Collision uses a local bounding box for each shard. Static, kinematic or anchored bones and their descendants become fixed bodies. To pin or release an individual piece, edit its `physics.simulate` in the exported scene before conversion. Recheck that each weld has at least one moving endpoint.
- Authored connection edges become welds. A cluster-to-cluster edge joins its closest pair of leaves. When the asset has no usable graph, the converter builds a proximity tree within each parent cluster and records `inferred_edges`. Unrelated roots stay separate. Disabling clustering skips welds.
- Level thresholds approximate break force, with 1 strain unit mapped to 0.01 N. A missing threshold defaults to 500 N. Adjust `constraints[].break_force` in UE force units before conversion, or `chaos.joints[].break_force` in newtons in `schwartz.json`. This model omits layered fracture propagation, transient fields, cached animation, embedded instances, exact Chaos collision volumes and size-specific damage rules. Test gameplay under load.
- Without the native plugin, the commandlet tries the deepest rest level's mass and extents as box proxies. These omit real surfaces, shallower leaves and authored anchors. Their graph is inferred. Check the warnings before using these results. If the editor cannot supply usable extents, the collection is skipped.
- Split large maps before export. The native reader caps a collection at 500,000 vertices, 500,000 faces and 4,096 bones. The adapter limits an individual collection to 512 visible pieces and the converter allows up to 4,096 joints across the level. Standard Schwartz scene and material limits still apply.
