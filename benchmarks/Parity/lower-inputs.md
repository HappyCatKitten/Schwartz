# Lower Sector reference inputs

[Measured input report](lower-inputs.json) · [Unreal export](../../examples/showcase/export/lower/README.md) · [Schwartz cooker](../../examples/lower-sector/cook.py) · [Player overrides](../../examples/lower-sector/film.js)

Both 1920 × 1080 camera projections meet the one-pixel requirement on the imported mesh geometry. Lighting and final-image agreement remain open. Both standalone Development UnrealGame cameras reproduced the positions, orientations and lenses from the earlier editor diagnostic. Repeating this report with the two runtime camera cache records produced an identical result.

| View | UE camera | Pitch, yaw, roll ° | Vertices in frustum | Maximum error vs source lens | Maximum error vs observed UE pose |
| --- | --- | --- | ---: | ---: | ---: |
| [Street](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/day) | CineCameraActor_1 | 15.20, 59.00, 0 | 216,883 | 0.000309 px | 0.000317 px |
| [Bridge](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/2/day) | CineCameraActor_0 | −13.00, −64.40, 0 | 223,469 | 0.000255 px | 0.000241 px |

The original cameras use a 23.76 × 13.365 mm filmback, 12.41704 mm focal length, f/2.8 and 87.46757° horizontal field of view. Schwartz uses 56.57576° vertical at the same aspect ratio. The report records positions, orientation, filmback, lens, focus, mapped camera arrays and unjittered world-to-pixel matrices. Divide the first two matrix outputs by the third. The pixel origin is the top left. The source transform takes Unreal centimetres, the cooked transform takes Schwartz metres. To convert a point, swap Y and Z and divide by 100.

## Scope of the test

The script reads the GLB source positions and source-map actor transforms independently of the cooked SCWORLD vertex tables, signed scale handling and stored rotations. It matches indices with reflected winding for 144 mirrored placements. It checks 1,328 map placements across 90 meshes and 312,326 triangles. This map has zero Nanite-enabled source meshes in the supplied component probe. Use a separate geometry workload to evaluate Nanite.

The test includes occluded vertices. The report keeps the nearest vertex per cell of a 4 × 3 grid as traceable landmarks with actor, mesh, vertex and pixel positions. Triangle visibility and rasterisation, temporal jitter, lens effects and the final display need rendered comparisons. The 19 replacement cubes and the floor proxy are outside this geometry check. Schwartz also replaces the source sky sphere and omits four actors without a hose mesh.

## Inputs that still affect appearance

* The stage has all 15 local fixtures. There are nine rectangular lights, five point lights and one spot. The check verifies placement, frame orientation, power multiplied by linear colour, range, shadow flags, panel dimensions and outer spot cone. Use `lighting.imported[].actor` to join to the separate component audit by `name`. The stage power is measured **before** the player changes it.
* Daylight drops 17 added accents and removes the rain and wetness. It rescales illuminance and emissive output, retains the source sun direction, and uses Schwartz atmosphere, baked sky visibility, exposure and colour settings. The report pins the daylight script and the original post-process fields. Values in different lighting systems cannot be compared directly.
* Vertex slots and source material IDs agree. Packed layers, instance overrides, decal mappings and special materials are recorded. Original shading graphs and reflections still need matched final images. The 51 projected decals are counted separately.

## Reproduce

Use the [showcase setup](../../examples/showcase/REBUILD.md). Set `LOWER_WORKSPACE` to the root containing `lab`, `ue`, `materials` and `cooked`. The optional component export and log independently verify mesh flags, local lamp inputs and observed camera motion. Supply a log containing the Street and Bridge camera cache records in that order. Omit those two flags to run only the source and stage checks. No editor or GPU is needed to audit existing files.

```sh
python3 benchmarks/Parity/lower_inputs.py "$LOWER_WORKSPACE" \
  --ue-log "$UE_CAMERA_LOG" --asset-flags "$COMPONENT_EXPORT" \
  --out lower-inputs.json
LOWER_WORKSPACE="$LOWER_WORKSPACE" python3 benchmarks/Parity/test_lower_inputs.py
```

Use `--map` for another location of the original MA_Mod03.umap and `--cooked` for a separate stage directory. The script rejects a changed map digest, unexpected missing project meshes, changed fixture geometry and a projection error exceeding one pixel. The tests deliberately perturb field of view, position and roll.
