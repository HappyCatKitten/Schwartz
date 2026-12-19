# Smuggler’s Cove geometry export

This recipe imports the authored `SC_demo_scene` map from [Poly Haven's collection](https://polyhaven.com/collections). Poly Haven publishes its assets under [CC0](https://polyhaven.com/license). The [UE 5.5 archive](https://dl.polyhaven.org/file/ph-assets/Scenes/smugglers_cove_ue5.5.zip) used here has 13,240,070,855 bytes. The original project file is `Smugglers Cove UE5 5.5/smugglers_Cove.uproject` and the map is `Smugglers Cove UE5 5.5/Content/Smugglers_cove/scenes/SC_demo_scene.umap`. The unmodified map has SHA-256 `914ef1949b309734d872cdac2061a058dc049974be1027d11b9ddceca33156c6`.

## Run on Linux

Use a fresh extraction of this directory. The dependencies are Bash, Python 3, Pillow, curl, GNU coreutils and a local Unreal Editor installation with PythonScriptPlugin, EditorScriptingUtilities, GLTFExporter and GeometryScripting. These scripts use the Linux Unreal 5.9 commandlet API. The source assets are UE 5.5. Reserve about 5 GiB free disk space, including 2.35 GiB that the scripts leave free. The largest scan reported approximately 7 GB of working memory just for mesh compilation. A separate editor installation and editor memory overhead are additional.

```bash
export UE_EDITOR=/path/to/UE_5.9/Engine/Binaries/Linux/UnrealEditor-Cmd
bash export.sh
```

The launcher uses temporary projects with an isolated home, caches and logs. It processes one commandlet at a time with four cores. The offline editor reads data from the map and exports conventional geometry. This package contains no UE engine code or binaries. The exported assets work independently of UE. No Unreal Nanite, water, lighting, foliage simulation or material shader is running in the browser.

## Source selection

`fetch.py` reads the last 524,288 bytes of the ZIP64 archive, then inclusive ranges 0–108,892,349, 2,037,028,814–2,040,397,690 and 13,239,944,029–13,239,944,529. Those ranges contain project descriptors, map, material, foliage, prop, ship and structure assets. `fetch_rocks.py` follows the reference names in the map to read only the 19 required terrain scan members. This run requested 1,623,261,606 bytes of member data before the directory and retries. All extracted assets are checked against ZIP CRCs. The byte offsets and terrain tile layout are revision-specific. If the archive changes, inspect its directory and verify the source map before updating the recipe.

## Reading the result

- `lab/scene.json` contains 219 actors. Of 210 static actors, 45 have no mesh in the original map. The remaining actors comprise 75 rock placements, 51 structures, 28 props, 10 ship components and the engine's basic plane. The ocean surface can be reconstructed analytically at `scene.water.z`, approximately 45.60 cm. No UE primitive is exported.
- Positions `p` are Unreal centimeters. Quaternions `q` use x, y, z, w order. `s` is the scale. The glTF files are Y-up meters. Converting a world point from UE to the glTF frame swaps Y with Z and multiplies by 0.01. Convert the complete transform basis when instancing. `lab/instances.bin` contains 463 painted world-space foliage transforms in nine nonempty batches. Each 40-byte record stores little-endian float32 translation xyz, quaternion xyzw, then scale xyz. Respect each batch’s byte offset and count. The foliage actor transform is already included.
- `lab/glb` contains the 57 distinct placed Poly Haven meshes. The level’s source inventory has 45,776,938 unique triangles and 283,556,408 triangles with all instances expanded. These totals use Nanite source counts where present. The exported conventional meshes in this run total 731,577 unique triangles and 5,563,913 expanded triangles, excluding landscape and ocean. UE recompilation can produce slightly different fallback counts. `lab/report.json` contains the exact counts for each run.
- For each glTF primitive, use its ordinal in the mesh to index the actor or foliage batch’s `primitive_materials`. A single primitive can omit its glTF material ID. Sparse source sections can disappear from fallback geometry. `mesh.primitive_slots` maps each glTF primitive ordinal back to an original UE slot. For the three shrubs, `mesh.dense` gives optional denser glTF files plus their own mappings. These variants retain more leaf area. Dense shrub 03 is especially useful because the original render fallback lost its leaf section. `Shrubs.py` changes the fallback settings in memory and does not save the source packages.
- `lab/terrain/merged.r16` contains the final 1,017 by 1,017 landscape as row-major little-endian unsigned 16-bit integers. For column i and row j, the UE coordinates in cm are `(-50800 + 100*i, -50800 + 100*j, 100 + (h-32768)*100/128)`. The five `merged_*.r8` weight fields have the same ordering. Normalize coast, sand, cliff, ocean and grass by their sum at each vertex. The landscape contributes 2,064,512 triangles at full resolution.
- The raw `edit_0` landscape differs substantially from the final seabed. The helper project in `elevation` loads the saved map and its materials without other geometry. It exports the packed terrain textures, stitches the four 512-pixel height atlases, and checks 15 collision heights. It identifies the five weight fields using landscape-component queries at sampled vertices, then probes discriminating pixels wherever an atlas assignment is ambiguous. For unmatched components it queries each vertex. The final mask sums in this run lie between 254 and 256 inclusive.
- `lab/validation.json` audits source transformations against all 210 stored static actor descriptors, checks finite glTF arrays and index bounds, and measures the foliage’s distance to the terrain. This run reproduced the original static actor bounds to better than 0.00001 cm and measured a median absolute gap of 0.59 cm between foliage origins and terrain.

## Materials and cameras

This recipe exports geometry, original material slot assignments and source references. It leaves compressed material textures and rendering to a separate pipeline. For the optional headless texture helper, place individual original texture .uassets under `materials/ue/Smugglers_cove/textures/...` with their original subpaths. Run `python3 tex/export.py` for PNG or `COVE_TGA=1 python3 tex/export.py` for TGA with PNG fallback. The output is flat under `materials/overflow`, so process colliding filenames in separate batches. The helper hardlinks source files into the temporary project only for the lifetime of the export.

One authored CineCameraActor is stored with its position, forward direction, sensor size and horizontal field of view in `lab/scene.json`. Additional shot studies use UE axes in **meters** and horizontal degrees. The first shot in `qa/first.json` reproduces the authored camera. `qa/shots.md` lists twelve additional compositions in `qa/shots.json` with tracks in `qa/routes.json`. Run `python3 qa/verify_routes.py` to recheck the complete camera moves against the exported object bounds and terrain.

With g++ and FFmpeg installed, run `bash qa/preview.sh qa/shots.json` to generate a diagnostic flat-color contact sheet at `qa/shots.jpg`. This simple rasterizer only tests geometry placement and framing. Use the actual runtime for showcase captures.

## Optional near-camera rock detail

After the base export, run `bash near.sh` to build 13 additional scan fallbacks. For just the shoreline in the Secret landing shot, run

```bash
bash near.sh SM_sand_rocks_small_01 SM_coast_rocks_03
```

For a six-scan shoreline and fortress set, use the following command on a fresh base export.

```bash
bash near.sh SM_sand_rocks_small_01 SM_coast_rocks_03 SM_sand_rocks_small_04 \
  SM_coastal_cliff_05 SM_coastal_cliff_02_d SM_coastal_cliff_04
```

For two more coastal scans seen from the gantry and inner harbor, add `bash near.sh SM_coast_rocks_02 SM_coast_rocks_01`. Each command appends or revalidates the named entries. Use a fresh base export for each exact subset. The six targets sum to 506,000 triangles, the eight targets to 647,000, and all 13 to 996,000. The compiled counts vary slightly. When comparing executions use the manifest counts, bounds, materials and UV ranges. Nanite compilation may produce different triangle orderings or GLB hashes.

The optional pass is resumable and runs a single editor process per scan. It sets the fallback target percentage on a loaded CC0 source mesh in memory, exports glTF, and verifies that the on-disk source package hash stayed unchanged. Large scans can take several minutes each. `near-targets.json` specifies the intended triangle counts. These settings are independent of `lab/glb` and `lab/scene.json`, which remain unchanged.

`lab/near.json` maps the full UE asset path to a `glb` path relative to `lab`, `primitive_materials`, `primitive_slots`, triangle counts and geometry checks. For nearby objects choose that variant when available. At a distance, retain the cheaper base geometry. All details use the same actor transforms and the same UV0 material assignment. The new variants contain conventional GLB triangles rebuilt from the original artist’s scans.
