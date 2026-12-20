# Checking an Unreal conversion

[Region comparison](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/region) · [Conversion checksums](ocean-repeat.json) · [Boat and terrain verification](ocean-geometry.md)

The CLI and the local MCP server each exported **L_Dev_Ocean** into a new directory and cooked it as a new Schwartz project. Both preserved the same scene inventory, settings and cooked geometry. The source directory retained its original contents and modification times across 538 entries. A separate probe of the Unreal editor checked the converted geometry against native values. Agreement between two runs alone cannot catch an error present in both.

[Material sheets](materials.md) · [Material reimport](reimport.md) · [Shot settings](../Parity/shot.md) · [Ocean data and behaviour](ocean-data.md)

The repeat check also identified two stray bytes in the original boat GLB. The first index buffer stopped at byte 342 and the next stream began at byte 344. The editor filled the gap differently on two runs. The [section writer](../../tools/agent/unreal_sections.py) now clears 1–3 alignment bytes between packed views or at the end of the chunk. It preserves referenced data, overlaps, larger gaps and extra chunks, and skips independently compressed streams. The comparison still checks the exact file bytes. See the [regression cases](../../tests/toolkit_glb_padding.py).

## Choose a map

`./schwartz --json unreal scan MyProject/MyProject.uproject` inventories map candidates, declared modules, plugin descriptors and external packages without launching UE. A descriptor can be present without its plugin loading. Unreadable locations are distinguished from searched locations. The scan inspects the first bytes of unusually small content files for unresolved Git LFS pointers.

Use a trusted project and a matching editor. Content-only mode makes a fresh temporary project with loose packages, the bridge plugins and selected built-in dependencies. It omits source modules, custom plugins and project configuration. Unreal still reads binary packages. Project-specific code and Blueprint graphs require porting. Both the CLI and the agent tools support explicit map and optional region selection.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
./schwartz unreal export MyProject/MyProject.uproject --content-only \
  --map /Game/Maps/Block --region-cm=-8000,-8000,-500,8000,8000,6000 --out block-export
./schwartz unreal convert block-export/scene.json --out my-block --no-build
```

The region uses UE world centimetres and the order min X, min Y, min Z, max X, max Y, max Z. On MCP, pass `region_cm` as the same comma-separated string. Omit the option for a normal loaded-map export. See [the editor descriptor API](https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/WorldPartitionBlueprintLibrary) and [ActorDesc](https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/ActorDesc). The editor API is experimental. The measurements below use UE 5.9.0 on Linux.

The exporter selects saved bounds intersecting the box, asks the editor to load actors, and checks loaded GUIDs against the selection. It keeps global effects and actors without a matching saved spatial descriptor. A known bounded mesh outside the box is excluded even if runtime streaming is off. A mesh crossing the boundary stays whole. Missing requested descriptors are counted, with up to 16 example names and packages. Duplicate GUIDs can arise in nested level instances. The report does not prove complete runtime grid, HLOD or Data Layer coverage. A region can reduce exported geometry while **staging still copies the project’s loose content**.

The receipt is in `scene.json → source.audit`, `schwartz.json → unreal.sourceAudit` and `conversion/report.json → source_audit`. Look at `unsupported`, `skipped` and `warnings` alongside the coverage record. A loaded actor can have no supported components.

## What the smaller box changed

The OceanResearch source includes a separate **Lvl_ThirdPerson** map. This [real export](region.json) exercises its 65 saved actor descriptors, of which 64 are runtime candidates. All meshes on this map were flagged non-spatial. The first selection retained all of them. Applying saved mesh bounds removed 51 outside descriptors. Both runs reported one unobserved ChaosDebugDrawActor.

| Measure | Full map | Selected region |
| --- | ---: | ---: |
| Requested runtime descriptors | 64 | 13 |
| Observed descriptors | 63 | 12 |
| Exported mesh instances | 54 | 4 |
| Instanced triangles | 5,724 | 368 |
| Overlapping mesh bounds omitted | — | 0 |

All retained triangle positions matched exactly. The site’s orthographic diagram uses measured triangle positions and flat diagnostic colours. It illustrates the selected geometry. Camera pose, real-time frame rate and lighting are outside its scope.

## Reproduce the checks

Install the [toolkit dependencies](../../docs/agent-toolkit.md). Work in a trusted directory with the source in a subdirectory. The experiment needs a fresh sibling path and space for two exports and temporary staging. `--trusted` launches the editor and enables the bridge only in the verification child process.

```sh
P=benchmarks/Import
SRC=/work/OceanResearch/OceanResearch.uproject
python3 "$P/repeat.py" --trusted --source "$SRC" --out /work/paired \
  --ocean-research --map /Game/Maps/L_Dev_Ocean
MAP=/Game/ThirdPerson/Lvl_ThirdPerson
./schwartz unreal export "$SRC" --map "$MAP" --content-only --out /work/full
./schwartz unreal export "$SRC" --map "$MAP" --content-only \
  --region-cm=1300,-1400,-100,1700,-1000,600 --out /work/region
python3 "$P/region.py" /work/full /work/region --diagram /work/geometry.json
node "$P/region_diagram.mjs" /work/geometry.json /work/coverage
```

Keep the geometry, original assets and any absolute editor logs private. The public results contain counts and digests. The diagram command needs FFmpeg with WebP support. The test-specific reader supports single identity-node GLBs, as exported for this map.
