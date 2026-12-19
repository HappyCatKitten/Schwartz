# Namaqualand geometry export

Use [Poly Haven's Namaqualand Unreal project](https://blog.polyhaven.com/namaqualand/) and the [Poly Haven asset license](https://polyhaven.com/license). The [UE5 source ZIP](https://dl.polyhaven.org/file/ph-assets/Scenes/namaqualand_ue5.zip) has 4,952,757,958 bytes. The release identifies Unreal 5.4. This extraction used Unreal Editor 5.9 on Linux. Only a temporary project and copies of the original assets are opened. The exporter uses the installed editor to read the map. No Unreal engine binaries are part of the output.

## Run on Linux

Use a fresh copy of this folder with Bash, Python 3.10+, GNU coreutils, curl and an installed editor that includes PythonScriptPlugin, EditorScriptingUtilities, GLTFExporter and GeometryScripting. Allow around 2 GiB of scratch space.

```bash
export UE_EDITOR=/path/to/UE_5.9/Engine/Binaries/Linux/UnrealEditor-Cmd
bash export.sh
```

The script isolates project files, HOME, temporary files and UE caches under this directory. The commandlets run headless with NullRHI, so glTF material baking is disabled. Geometry and texture processing are separate. A complete run also creates intermediate high-resolution GLBs. Remove `lab/hero` after `validate_hero.py` succeeds to keep just the lighter `lab/hero_indexed` copies. Run again in a clean folder to avoid reusing existing exports.

## Inputs and provenance

The archive paths used are `Namaqualand_ue5/Namaqualand.uproject`, `Namaqualand_ue5/Content/Namaqualand/Levels/Showcase.umap`, and the sibling `Meshes`, `Materials` and `FoliageType` trees. The map opens as `/Game/Namaqualand/Levels/Showcase`. The unmodified map's SHA-256 is `1f7b9f58ac4508bce0d8182b4d1cb5da5931e519a2930fb06d58214005075f2a`.

`fetch.py` retrieves the ZIP64 directory from the final 524,288 bytes and three inclusive byte ranges. They cover 0–1,202,270, 836,765,861–1,113,308,298 and 4,935,488,240–4,935,488,646. These ranges total 277,745,116 bytes before the directory and any retries. The script validates the extracted files against the central-directory CRCs. The full HDRI and texture trees are skipped. The data ranges are specific to this revision. Update the offsets from a fresh ZIP directory if the upstream archive changes.

## Export contract

* `lab/scene.json` contains 1,063 actors, 12 original cameras, 1,032 static mesh actors, 100 distinct active mesh keys and 83 nonempty foliage batches. UE actor translations are centimeters, rotations use quaternion components x, y, z, w and scale is dimensionless. The GLBs are standard glTF meters with Y up. Swapping the UE Y and Z axes and applying 0.01 converts a world-space point to the GLB coordinate convention. Convert the complete transform basis when placing a mesh.
* `lab/instances.bin` contains 33,689 world-space transforms. Each batch in `scene.json` provides `byte_offset` and `count`. Each little-endian 40-byte record contains ten float32 values in translation xyz, quaternion xyzw, scale xyz order. Do not apply the foliage actor transform twice.
* `lab/terrain/edit_0.r16` contains the single authored landscape layer, exported directly with the landscape editor subsystem. The 505 × 631 row-major uint16 values are little-endian. Vertex column i, row j has UE coordinates in cm `(-6300 + 25*i, -9450 + 25*j, 100 + (h-32768)*25/128)`. The first loaded row extends beyond the landscape actor origin. The accompanying r8 weights correspond to Gravelly Sand, Sandy Gravel, Rock Face and Tiger Rock. Normalize weights per vertex.
* `lab/glb` contains UE render fallbacks. `lab/lod/0` through `lab/lod/3` contain the authored low-poly variants. Their filenames keep the active map's NN suffix for stable joins. `lab/lod.json` contains source paths and triangle counts. `lab/lod_report.json` flags impostor planes as unusable without the matching UE shader and atlas. The run produced 390 alternate files including 39 impostors. Fallback detail varies sharply, so compare counts before choosing a near-camera tier.
* `lab/hero_indexed` contains eight source-resolution meshes. `FromSource.py` builds temporary meshes from UE static mesh descriptions, preserving the original face topology. `index_hero.py` welds matching vertices along compatible UV and normal seams, discards unused texture coordinate sets and builds tangents. `validate_hero.py` checks positions, UVs and material slots for every triangle, then checks the tangent frames.
* `scene.json` material entries contain `texture_paths` from source asset references, scalar and vector settings and material inheritance. These paths list references, so consult parent materials for inherited textures. The texture arrays in these GLBs are intentionally empty. The optional helper `hero/ue/Scripts/Tint.py` exports original texture assets placed in `hero/ue/Content/Namaqualand/Textures` to `materials/overflow` using `bash hero/run.sh Tint`. The separate material pipeline supplies the source images and packs their maps.

The 98 active natural mesh variants have 4,259,809 Nanite source triangles before instancing. This is a source inventory. Rendering uses exported conventional mesh tiers and does not execute Unreal's Nanite or Lumen runtime.
