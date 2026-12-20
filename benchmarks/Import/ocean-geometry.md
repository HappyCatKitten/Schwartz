# OceanResearch geometry check

The [measured report](ocean-geometry.json) compares the original `SM_Boat` LOD0 and Landscape from [OceanResearch revision f2e160d](https://github.com/N3onNarwhal/OceanResearch/tree/f2e160d46368a577e07492c9dc72c70944b00018) with two fresh imports, one by CLI and one by MCP. Both produced identical checks, including the same 1,179,004-byte `stage.scw`. This file holds the runtime world geometry and settings. The public [Sable demo](../../examples/ocean_research/) substitutes an original vessel.

## Results

| Input | Observation |
| --- | --- |
| Five UE sections across three materials | 4,360 vertices and all 9,312 indices matched after section repair, in cooked arrays and in the serialized stage. The greatest absolute world coordinate error in the stage was 1.17 µm. |
| Native UE 5.9.0 GLB | In this capture all 342 indices in the merged Screen material differed from the three original sections. 39 were out of range. The existing section repair corrected both kinds of error. Raw values may vary on recapture. |
| Winding and seams | 17 source triangles oppose their mean vertex normal. Their order was retained. UV0 preserves 1,742 additional distinct position and UV pairs at repeated positions. All four source UV channels survive GLB export. The hull vertex layout stores UV0 and UV1. |
| Tangents | All 270 negative glTF W signs survived. The procedural mesh API flags differ at those 270 vertices. With a single green-channel inversion, effective bitangent error was below 0.00000024 per component. This checks frame math only. |
| 64 Landscape components | The exported 2,804 vertices and 5,602 triangles reproduced every one of 1,018,081 editor R16 heights exactly, including the collapsed flat border. The surface has four outer edges and 8,401 paired interior edges with opposite winding. |
| Ground contact | JavaScript returned all 1,018,081 lattice heights exactly. The largest error at the 5,602 triangle centres was below 0.16 µm. UE reports five convex hulls on the vessel. The Ocean adapter uses authored buoyancy points and additional contact points. The checks do not establish equivalent hull collision or rigid-body motion. |

The Landscape covers −504 to +504 m on both horizontal axes, rising from 0 to 5.34375 m. During stage packaging, the adapter maps UV0 to a 64 m procedural shoreline and retains the original UV1. Material appearance and water rendering need separate checks.

## Reproduce

Use Python 3.11+, NumPy, SciPy, Pillow and Node.js. The first command exercises small synthetic fixtures on CPU without UE. For the full audit, install the [toolkit and MCP dependencies](../../docs/agent-toolkit.md), set `UE_EDITOR` to an absolute path to the compatible editor commandlet, and start in the Schwartz repository. Use a trusted workspace containing the pinned source in a sibling folder of the new capture and trial directories. The capture launcher verifies the map and hull package hashes, stages content only and runs a separate editor readback script. The MCP test in `repeat.py` enables editor exports for its own subprocess.

```bash
set -e
b=benchmarks/Import
python3 "$b/test_ocean_geometry.py" -v
work=/absolute/path/to/trusted/workspace
src="$work/OceanResearch/OceanResearch.uproject"
ref="$work/readback"
trial="$work/ocean-test"
bash "$b/capture_ocean.sh" "$src" "$ref"
python3 "$b/repeat.py" --trusted --source "$src" --out "$trial" --ocean-research \
  --map /Game/Maps/L_Dev_Ocean --size 256
for path in cli agent; do
  python3 "$b/ocean_geometry.py" "$ref" "$trial/$path/export" "$trial/$path/cooked" \
    > "$trial/$path/geometry.json"
done
cmp "$trial/cli/geometry.json" "$trial/agent/geometry.json"
```

Keep the original packages, readbacks, conversions and runtime files local. The checker uses the original UE section arrays as the triangle reference, concatenating them in source order within each material. It reads GLB and SCWORLD independently. It multiplies local UE coordinates by signed scale and applies the source quaternion and translation before converting centimetres to metres and swapping Y and Z. It compares with the engine's reconstructed Z, X, Y rotation and pivot. The axis swap reverses handedness, so a green-channel inversion compensates for the reversed cross product when the authored W is retained.

For terrain, every 126-quad component origin is checked. The verifier then intersects individual triangles with integer grid rows, evaluates the plane at each covered sample, and checks against `(R16 − 32768) / 128` metres at this map's scale. Shared edges must agree at all repeated samples. It separately calls the runtime ground sampler on the full grid and triangle centres.

The fixtures cover all eight scale signs, a rotated off-centre pivot, shared instanced meshes, two materials, a mirrored UV seam, tangents inferred from UV derivatives, a box collider's eight corners and malformed triangle streams. Two regressions failed on the pre-fix code. A 21 × 17 terrain's source centre was reported as `[1000, -150, 1600]` instead of UE XYZ `[1000, 1600, -150]` cm. A non-flat 2 × 2 field returned `[1, 1, 1, 1]` at its corners instead of `[1, 2, 3, 8]`. The flat ocean border had concealed the second issue. These fixes change source metadata and exact edge queries without changing this scene's terrain mesh.

For archived exports only, `--legacy-bounds` recognizes the old swapped source metadata and still requires the current writer to reproduce corrected bounds. `--skip-stage` allows a geometry-only audit when archived texture files are absent and records a null stage. Neither option was used for the published measurements.
