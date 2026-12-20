# Rebuild a Schwartz showcase

Each scene builds to a self-contained HTML file. Open it locally in a current desktop browser with WebGL 2, WebAssembly SIMD and gzip decompression. Playback uses Schwartz and needs no server, editor, downloads or installed game engine.

The first build uses a locally installed Unreal Editor to export geometry and placement from the original maps. The Poly Haven export and material steps also fetch source data. **For a fully offline rebuild**, start with a saved scene workspace and an installed toolchain, then use the [cached build commands](#rebuild-from-a-saved-workspace). The HTML alone does not contain the source workspace.

For the Lower Sector reflection maps, first build the base scene, then run the [reflection bake](bake/reflections/README.md) and repeat the pack step. The baker uses the renderer itself to capture the surrounding buildings at seven positions in daylight and at night. Omitting the atlas leaves screen-space and sky reflections available.

## Set up a fresh build

Run these examples from the Schwartz repository root on little-endian Linux. Use a short path for each editor project. Keep each scene in its own directory. A full export requires an empty destination and leaves the original source archive untouched.

1. Install Python 3.12 with venv and pip, Bash, GNU coreutils, curl and Rust with Cargo. The optional lightmap pass also needs a C++17 compiler with OpenMP and the [Embree 4](https://www.embree.org/) development headers and library.
2. Install Unreal Editor separately. The export recipes were tested with Unreal Editor 5.9 on Linux and the PythonScriptPlugin, EditorScriptingUtilities, GLTFExporter and GeometryScripting plugins. Only the `export` and `near` stages launch the editor.
3. Download the [CC0 PNG input kit](https://github.com/HappyCatKitten/Schwartz/releases/download/showcase/Schwartz-Source-Maps.zip). Pass the ZIP directly or a directory containing `lower/overrides/`, `nama/overrides/` and `cove/overrides/`. Only the selected scene's files are needed. The driver checks their SHA-256 values against [overrides.json](overrides.json).
4. For Lower Sector, download Michael Altuna's individual [LowerSector.zip](https://drive.google.com/drive/folders/1XVWHz8tEUWJI6DQ_ROUi8vrBQo3XsEBe?usp=sharing) and keep it intact. The tested archive is 501,655,150 bytes. Both the exporter and material cooker read this file. The two Poly Haven recipes download selected ranges of the original project archives automatically.

Prepare the environment once. Replace the three paths with your local copies.

```bash
python3.12 -m venv dist/showcase-venv
source dist/showcase-venv/bin/activate
python -m pip install -r examples/showcase/materials/requirements.txt scipy==1.18.1
rustup target add wasm32-unknown-unknown

export UE_EDITOR=/opt/UE_5.9/Engine/Binaries/Linux/UnrealEditor-Cmd
maps=/data/showcase-overrides.zip
lower=/data/LowerSector.zip
driver=examples/showcase/rebuild.py
```

For Embree outside the compiler search path, set `EMBREE_ROOT` to the installation prefix, or set `EMBREE_INCLUDE_DIR` to the parent of `embree4/` and `EMBREE_LIBRARY_DIR` to the directory containing `libembree4.so`. The reference bake used GCC 15.2 and Embree 4.3.3. Set `BAKE_NATIVE=1` for CPU-specific optimization. The default helper is portable across CPUs supported by your toolchain.

Allow extra working space for materials, the Rust target directory, generated scenes and HTML. The exporter alone used about 326 MiB for Lower Sector beyond its ZIP, about 2 GiB for Namaqualand and about 5 GiB of free space for Smugglers Cove, including the reserve checked by the export scripts. The largest Cove mesh required around 7 GB of memory in addition to editor overhead. These estimates exclude the installed editor.

## Build one scene

Append `--check` to a command first to inspect dependencies, external inputs, free disk space and the planned commands. Preflight checks selected stages only. It never runs the editor, downloads a scene or rebuilds a stage. Editor plugin availability, upstream data and the generated files are validated during the actual run.

```bash
python "$driver" lower --lower-source "$lower" --overrides "$maps"
python "$driver" nama --overrides "$maps"
python "$driver" cove --overrides "$maps" --near SM_sand_rocks_small_01 SM_coast_rocks_03 SM_sand_rocks_small_04 SM_coastal_cliff_05 SM_coastal_cliff_02_d SM_coastal_cliff_04
```

Each line is independent. The Cove command includes the six optional scans used for the shoreline and fort. Omit `--near` to use the base export. Add `--skip-bake` to any line to skip static light tracing and its build dependencies. The default runs the bake with five threads. Set `--threads 8` to choose another tracing budget.

| Scene key | Original level | Default browser file |
| --- | --- | --- |
| `lower` | [Michael Altuna’s MA_Mod03](export/lower/README.md) | `dist/showcase/lower/Lower Sector.html` |
| `nama` | [Poly Haven’s Namaqualand Showcase](export/nama/README.md) | `dist/showcase/nama/Namaqualand.html` |
| `cove` | [Poly Haven’s SC_demo_scene](export/cove/README.md) | `dist/showcase/cove/Smugglers Cove.html` |

Use `--work /data/builds/cove` to choose a different scene root. Repeat the same option for later commands on that scene. Use `--output /data/films/Cove.html` to change only the final file. The driver resolves relative arguments from the directory in which you launch it.

## Rebuild from a saved workspace

Activate the virtual environment and set `driver=examples/showcase/rebuild.py` in a new shell. Pass a comma-separated list to `--stages`. The driver runs only those stages, in the order below. It checks files from omitted stages before starting work.

| Stage | Required input | What it produces |
| --- | --- | --- |
| `export` | Editor, scene recipe and source assets | `lab/` geometry, scene data, cameras or landscape and placements |
| `near` | Optional Cove editor project with the terrain scans still present | Additional `lab/near/*.glb` meshes and `lab/near.json` |
| `materials` | PNG kit and the Lower Sector ZIP or Poly Haven downloads | `materials/` full and compact profiles, plus HDR lighting for the landscapes |
| `bake` | `lab/`, `materials/` and the C++ toolchain | `bake/` lightmaps, metadata and optional placement coefficients |
| `cook` | `lab/`, `materials/` and any existing `bake/` files | `cooked/stage.scw`, `pack.json`, `meta.json` and scene-specific streams |
| `sdk` | `cooked/stage.scw` and the Rust toolchain | `cooked/sdk.mjs` with the stage and Wasm embedded, plus `build.json` |
| `pack` | Cooked scene, SDK, referenced textures and tour scripts | Self-contained HTML with the scene, audio score and controls |

These commands use only local scene data. Cargo also needs its toolchain and any dependencies installed in advance.

```bash
export CARGO_NET_OFFLINE=true
python "$driver" nama --stages bake,cook,sdk,pack
python "$driver" cove --stages cook,sdk,pack
python "$driver" lower --stages sdk,pack
python "$driver" lower --stages pack --compact
```

After changing geometry, settings or actor data, run `cook,sdk,pack`. The SDK embeds the stage, so rebuilding the SDK is essential. After changing only the camera tour in `film.js`, player or score, run `pack` alone. This final step needs only Python's standard library. If a stage fails, correct the reported input or tool and select the remaining stages. A partial editor export can be resumed with the individual commands in its linked recipe, or repeated in a fresh workspace.

The six [live films](https://happycatkitten.github.io/Schwartz/) offer a choice of WebGPU, WebGL 2 or Auto. Auto tries hardware WebGPU first and falls back to WebGL 2. To build both renderers into any imported tour, pass `--webgpu` to the `sdk` stage. A later pack-only step uses whichever renderers are already in the SDK. Standalone players accept `?backend=webgpu` or `?backend=webgl2`. See [matched images and timings](../../benchmarks/WebGPU/README.md).

The optional `--compact` flag selects the smaller texture variants where available and omits the second geometry detail tier. It adds “Compact” to the default filename. The material cooker already builds both texture profiles. Every SDK uses `build.py --compact` for gzip compression, including the full-quality tour.

## Export the source levels separately

The driver copies the appropriate exporter into the scene root, then runs the matching `export.sh` there. To do the same manually, choose three unused destination paths. The following example assumes the absolute `lower` and `UE_EDITOR` variables above.

```bash
base="$PWD/dist/manual"
mkdir -p "$base"
cp -R examples/showcase/export/lower "$base/lower"
cp -R examples/showcase/export/nama "$base/nama"
cp -R examples/showcase/export/cove "$base/cove"
(cd "$base/lower" && bash export.sh "$lower")
(cd "$base/nama" && bash export.sh)
(cd "$base/cove" && bash export.sh)
```

Lower Sector exports 90 GLBs and both camera lens records. Namaqualand exports the terrain, 33,689 foliage transforms, LODs and eight indexed close-up meshes. Cove reconstructs the saved seabed and five painted fields, then exports 57 placed meshes and three denser shrubs. Keep `terrain/merged.r16` for Cove. The raw `edit_0` data there describes a different surface.

Continue a manual export with the matching scene key and workspace, for example

```bash
python "$driver" nama --work "$base/nama" --overrides "$maps" --stages materials,bake,cook,sdk,pack
```

See the [material recipes](materials/README.md) for channel definitions, source records and reference hashes. The driver runs their `build.py` under `.recipes/` in each workspace. The separate kit's `<output>/<scene>/` files are moved to `<work>/materials/` for the stage cooker.

## Optional Cove close-ups

Run the extra pass before removing the temporary editor project. In a previously exported workspace, use either the staged driver or the original recipe.

```bash
python "$driver" cove --stages near,cook,sdk,pack --near SM_sand_rocks_small_01 SM_coast_rocks_03 SM_sand_rocks_small_04 SM_coastal_cliff_05 SM_coastal_cliff_02_d SM_coastal_cliff_04
# Equivalent geometry-only command in a manual export
(cd "$base/cove" && bash near.sh SM_sand_rocks_small_01 SM_coast_rocks_03 SM_sand_rocks_small_04 SM_coastal_cliff_05 SM_coastal_cliff_02_d SM_coastal_cliff_04)
```

Selecting `--stages near` with no mesh list processes all 13 entries in [near-targets.json](export/cove/near-targets.json). The exporter validates existing variants and launches one editor process per missing scan. A scan can take several minutes. The scene cooker retains the ordinary fallback for medium range and assigns each detailed scan to tier two. The compact player uses tier one. The terrain lightmap uses the base meshes and dense shrub exports for shadow casting.

## Streamed cliffs in Smuggler’s Cove

The optional `--geometry` switch uses the **existing exported near scans** from the previous section. Include the near stage if they have not been exported yet. After `cook`, run the following from the repository root.

```bash
driver=examples/showcase/rebuild.py
cove=dist/showcase/cove
python "$driver" cove --work "$cove" --geometry --stages sdk,pack
python examples/showcase/host.py "$cove" "$cove/cooked" examples/smugglers-cove/film.js \
    dist/site/scenes/smugglers-cove --geometry
```

The [geometry recipe](geometry.py) calls [instance_geometry](../../tools/instance_geometry.rs) on the tier-two bundles. It separates the rock and cliff slots from the other models, checks every oriented triangle and all twelve vertex attributes at leaf resolution, and writes SHA-256 digests in `cooked/geometry/index.json`. Rebuild the SDK with `--geometry` whenever the input tier changes. By default the two sand assemblies use their existing mesh tiers.

For the [graph hierarchy](../../docs/clusters.md#graph-partitions-for-textured-scans), replace `--geometry` with `--graph` on the **sdk** step. This also enables streamed geometry. Continue to pass `--geometry` to `host.py` or to a later pack-only step. Both packagers read the archived recipe and use the finer one-pixel Full and two-pixel Compact defaults. On an existing geometry-enabled SDK, `python examples/showcase/geometry.py "$cove" --graph` recooks only the per-mesh archives. See the [transfer and image measurements](../../benchmarks/Hierarchy/README.md).

Use `--sand` on the **sdk** step to include Sand 01 and Sand 04. This enables `--graph --page-codec` and measures their existing medium tiers against near detail before using them as complete fallback meshes. Add `--webgpu` for the GPU selectors. Run the SDK stage again if either medium or near input changes. The [six-scan check](../../tests/showcase/README.md#cove-sand) compares matched close-ups under pressure and after streaming.

For six-scan builds the streamed Full profile uses a 0.5 px target and Compact uses 2 px. The [shoreline measurements](../../benchmarks/Hierarchy/shore.md) document the transfer cost. Add `--bounded` to the SDK cook to preserve chart and material boundaries with more conservative error estimates. This mode increases geometry traffic on some routes. See the [resident zoom and real camera checks](../../benchmarks/Hierarchy/bounded.md) before choosing it.

The hosted player defaults to conventional rendering. Add `?geometry=stream&shot=3&quality=full` for the fort, `?geometry=pages&shot=3` for a coloured compact view or `?geometry=roots&shot=3` to see only the coarse meshes at close range. Press **R** for page detail, cache occupancy, draw calls and loaded page bytes. Changing to or from Resident reloads the scene. The streamed route omits the corresponding static tier-two assets. Shared materials, medium meshes and the remaining tiers load normally.

The current site uses `--sand --webgpu` in the Cove SDK and `--geometry` for hosting and packing. The optional [page codec](../../docs/clusters.md#lossless-page-compression) repacks the mesh without changing vertex values or triangle order. Rebuild the SDK when enabling it for the first time. Older decoders cannot read these pages.

Try [the beach comparison](https://happycatkitten.github.io/Schwartz/#upgrades/17) or [start near the rowboat](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/rowboat). The player accepts `?geometry=stream&look=rowboat`. Other fixed starting points are `shore`, `lagoon` and `bay`. They open a paused 16:9 view. Drag to look, use WASD to fly or change shots to return to the tour.

In the [streamed fort view](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/3/11.5), select WebGPU, press **R** and change **Page renderer**. The options cover CPU draws, GPU selection, [hierarchical depth](../../docs/gpu_geometry.md) and [visibility-buffer shading](../../docs/visibility_buffer.md). A standalone URL can use `?geometry=stream&backend=webgpu&raster=combined&shot=3&pose=11.5`. Other `raster` values are `cpu`, `gpu`, `hiz` and `visibility`. This applies only to streamed pages. WebGL 2 draws those pages with CPU selection.

The offline `--geometry` edition embeds each archive once and loads detail into graphics memory as needed. Its disk size includes the whole hierarchy. Omit the switch for the original offline layout. See [the runtime API and limits](../../docs/virtual_geometry.md#streamed-detail-for-painted-instances) and [the page delivery check](../../tests/showcase/README.md#cove-geometry).

With `--graph --webgpu` the [streamed cove](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/2/5/traversal) also offers **Page requests** under **R**. Standard uses CPU requests, Feedback filters them by GPU visibility, and Traversal walks mesh hierarchies on the GPU. Use `?geometry=stream&shot=2&pose=5&demand=traversal` or `demand=feedback` in the standalone player. Selecting CPU rendering or WebGL 2 returns to the standard planner. See [matched downloads and image differences](../../benchmarks/Hierarchy/README.md).

The current site uses `--webgpu --precise-emission --secondary-cards 15000` in the Lower Sector SDK. Use the same commands with and without the last flag for the [paired surface views](../../tests/showcase/README.md#surface-comparisons). Rebuild both the SDK and the hosted or standalone package. [Secondary projections](../../docs/layered_cards.md) cover more corners and opposing surfaces. The [high-precision capture](../../docs/card_gpu.md) retains dimmer emission in the same texture format.

[Contact shading](https://happycatkitten.github.io/Schwartz/#upgrades/18) is available on both browser renderers under **R**. The player starts on Standard unless requested with `?ao=half`, `?ao=full` or `?ao=off`. Add `&aoView=1` for the diagnostic. [Horizon ambient occlusion](../../docs/horizon_ao.md) adds a separate pass when active.

For [Lower Sector at night](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/rain/hierarchical), the dual-renderer SDK includes **Fine reflections** under **R** on WebGPU. Standalone players accept `?camera=1&rays=hierarchical`. The [hierarchical reflection search](../../docs/hierarchical_reflections.md) is optional. It can recover thin distant features and adds work to the reflection pass.

The Lower Sector player includes [extra bounces](../../docs/radiosity.md) and [adaptive diffuse probes](../../docs/adaptive_probes.md) on both backends. WebGPU also includes the [render graph](../../docs/render_graph.md) and [cached ray hits](../../docs/transport_links.md). Press **R** and select a bounce count before enabling **Reuse ray hits**. All four options start off. The city budgets two complete 20-ray replays and 176 bytes per padded surface card. At 212,171 cards these limits are 8,499,200 lookups per frame and 37,396,480 bytes. Lower quality levels reserve less. An unsupported renderer keeps the normal sliced solver.

Try [the combined test](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/day/combined/2) or open the player with `?camera=1&light=day&adaptive=1&bounces=2&graph=1&links=1&rays=hierarchical`. The selectors also work separately. The camera, tour and audio stay paused while inspecting settings. The renderer keeps drawing until the last bounce and screen history settle.

## Optional static lighting

Keep the full material profile for tracing. Use `--stages bake,cook,sdk,pack` to refresh lighting after geometry, material or light changes. The driver copies `examples/lower-sector/lights.json` into the scratch baker to keep the runtime lamps and the static local lighting in sync. The Lower Sector pass produces both the sky and sun atlas and a colored local-light atlas. The two landscapes produce ground visibility and placement coefficients. Cove also traces a separate receiver at the original waterline.

Skipping the bake leaves existing lightmaps in place. To test a scene without them, use a fresh workspace or move its `bake/` directory aside before cooking. For lower-resolution previews, different sun directions and texture decoding, see the [Lower Sector baker](bake/lower/README.md) and [shared terrain baker](bake/landscapes/README.md). A changed sun direction must also match the runtime light.

## Before and after

The [upgrade viewer](https://happycatkitten.github.io/Schwartz/#upgrades/1) compares successive Schwartz builds. [Compare renders](https://happycatkitten.github.io/Schwartz/#compare) separately shows the reference Unreal cameras. The upgrade views use full-quality, fixed-camera captures at 1920 × 1080 with the same pose and frame time on each side. The garage lighting test places the same two lamps behind the camera in both builds.

Store matched PNGs in the captures directory under `Upgrades/<id>-<key>-before.png` and `Upgrades/<id>-<key>-after.png`, using the IDs and view keys from [upgrades.json](upgrades.json). The gallery builder generates WebP copies. It skips missing pairs so historical builds are optional. Link to a specific step with `#upgrades/<id>`, or add the one-based view number as in `#upgrades/1/2`.

Build [Lightwell](../../docs/card_cook.md#lightwell-lighting-lab) as `Lightwell.html` beside the captures directory and supply a `Lightwell.png` poster there. The gallery will include it among the demos. Each comparison can launch its scene. Use `#run/lower-sector/full/1/day/probes` for the first daylight camera in probe view or `#run/smugglers-cove/compact/pages/3/11.5` for the third shot at 11.5 seconds. Supplying a time inside the shot pauses the player there. Omit the time to start at the cut.

## Film recording and gallery

The [recorder](record.mjs) renders a self-contained tour at fixed simulation intervals, reusing its live camera and Web Audio score. Node 22+, Chromium and FFmpeg with libx264 are required. If necessary, set `CHROME_BIN` to your browser executable. Write to a new MP4 path with a width and cadence of your choice.

```sh
node examples/showcase/record.mjs "Lower Sector.html" "Lower Sector.mp4" 2560 60
```

For [the moving lamp comparison](../../docs/transport_links.md#compare-the-moving-lamp), run the following with a WebGPU adapter. The recorder runs both paths for a second before frame zero, checks that their cameras agree on every frame, and packs the two views vertically in one video. The gallery decodes a single frame for both sides of the divider.

```sh
node examples/card-room/capture.mjs Lightwell.html Showcase/Upgrades webgpu
SCHWARTZ_WEBGPU=1 node examples/showcase/record.mjs Lightwell.html Showcase/Upgrades/16-sweep.mp4 1280 60 \
  "view=globe&mode=motion&backend=webgpu&bounces=2&links=0" \
  "view=globe&mode=motion&backend=webgpu&bounces=2&links=1"
```

On Linux with a supported Vulkan driver, set `SCHWARTZ_VULKAN=1` for the recorder if the browser picks a software adapter.

The hosted copy uses a smaller encode of the same 480 frames. After building the site, run

```sh
ffmpeg -y -i Showcase/Upgrades/16-sweep.mp4 -threads:v 5 -preset medium -crf 18 -c:v libx264 \
  -movflags +faststart -g 240 -pix_fmt yuv420p -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
  dist/site/films/upgrade-16-sweep.mp4
```

For publishing, place each master in the same folder as the full and compact HTML files, using the full title for both folder and filename. The hosted builder scales movies to 1,920 pixels wide and keeps the original cadence and aspect ratio. Captures used for the gallery run at 60 fps. Live performance depends on the device.

The [Neon Run](../neon/README.md), [Dyson Sphere](../dyson/README.md) and [Ocean Research](../ocean_research/README.md) folders are optional. Each uses one HTML file, two in-engine captures named `Cover.png` and `Frame.png`, and an optional MP4. Use the exact folder name for both the HTML and the movie, for example `Dyson Sphere/Dyson Sphere.html`. The real-time version works without the video.

Use the directory with the scene folders and `Compare/` as the first argument of `python3 examples/showcase/gallery.py`. Pass the same directory as the second argument to build for local playback. To build for deployment, pass the site directory where `host.py` wrote the scene folders. The script preserves the optional independent `toolkit/` bundle. Rebuild your hosted and offline catalogs after replacing captures.

## What runs in the browser

Each scene has its own `cook.py` and `film.js`. The driver selects only the following module roots. [build.py](../../build.py) resolves their dependencies and writes the result in `cooked/build.json`.

| Scene | Requested module roots |
| --- | --- |
| Lower Sector | `surfaces,shadows,cinematic,reflections,indirect,spotlights,weather,volumetrics,skies,radiance,rect_lights,reflection_maps,transmission,exposure,surface_cache,radiosity,adaptive_probes` |
| Namaqualand | `landscapes,instancing,shadows,cinematic,indirect,volumetrics,exposure,canopy,aerial` |
| Smugglers Cove | `landscapes,instancing,shadows,cinematic,indirect,volumetrics,exposure,canopy,aerial,ocean` |
| Smugglers Cove with `--geometry` | Same roots plus `virtual_geometry` |

With `--webgpu`, Lower Sector adds `hierarchical_reflections,render_graph,transport_links`. Streaming builds of Cove add `visibility_buffer`, plus `geometry_traversal,geometry_residency,render_graph` for graph archives. Other tours add the WebGPU backend alone. These builds include the WebGL 2 fallback.

Open the [grouped Cove route](https://happycatkitten.github.io/Schwartz/scenes/smugglers-cove/?quality=full&geometry=stream&shot=2&pose=5&raster=hiz&demand=grouped) on a WebGPU device. Press **R**, select **GPU + Hi-Z** for the page renderer and **Grouped traversal** for page requests. The overlay shows how many instances were hidden. **Reuse page tables** is a separate switch. Standard requests and ordinary GPU draws remain the defaults. The [route test](../../benchmarks/Hierarchy/gpu-route.md) checks image correctness through rapid turns and teleports.

To check offline delivery, run `node tests/showcase/sector_offline.mjs "$full" "$compact" --hardware --cove` on both six-scan geometry bundles. WebGPU uses grouped traversal and WebGL 2 checks the CPU fallback.

The Lower Sector `sdk` stage uses the level and material table to produce `cards.bin` and registers it in `meta.json`. Both delivery profiles use the same capture. Rebuild `sdk` after a change to the imported geometry or surface table. See [the capture format](../../docs/card_cook.md) and [lighting controls](../../docs/surface_cache.md).

The Lower Sector cook also writes `bounce.bin` from the full-resolution material layers. Both tiers share this small table. Re-run the cook and package after changing a surface, even if the mesh files are unchanged. Press **R** in the running scene to isolate [dynamic indirect light](../../docs/radiance.md#lower-sector).

The browser uses conventional mesh tiers or Schwartz mesh pages, Schwartz lighting and its own water and atmosphere. Unreal Nanite and Lumen are absent from this runtime. The original artwork is CC0. Source and dependency notices are included with the [material](materials/README.md), [Lower Sector lighting](bake/lower/LICENSES.md) and [landscape lighting](bake/landscapes/LICENSES.md) recipes.

## Physics Lab

Build the [five single-map projects](../agent/README.md) with the current release player. Use folders named `SportsCar`, `ChaosLab`, `ShardLab`, `ClothLab` and `RagdollLab`. Add the [three-map DriveLab](../../docs/unreal-startup.md) conversion with `--all-maps --physics-bridges --landscapes`. Use a new destination and the same Playwright, Chromium and FFmpeg installation as the render tests.

```sh
python3 examples/showcase/physics.py /path/to/players /path/to/DriveLab site/physics
```

This command builds the original six simulations. To include Blueprint Lab, Rooftop run, Linear actuator and Flow Lab, [prepare the four additional players](PHYSICS.md) and add `--gameplay /path/to/labs` to the command. The builder stages the compiled HTML players, captures one WebP cover per demo with the HUD hidden, and writes `physics/demos.json`. Serve this directory alongside the gallery. The navigation item and the entry in More demos appear when the manifest loads. Test `#physics`, `#demo/physics-course` and `#demo/physics-ragdoll`. Next and Previous stay within Physics Lab. The three-map launcher opens the game's default map separately.

Keep the generated `physics/` folder when refreshing the rest of the site. Publish only players you have rights to distribute. The public examples use converted Unreal Engine 5.9 template and tutorial content from Epic Games. The original source projects, editable assets, engine binaries, local paths and conversion diagnostics are excluded. The optional editor readers run at conversion time. See [Epic's Unreal Engine licence](https://www.unrealengine.com/eula/unreal).

## Dynamo and the material comparisons

Use the [Dynamo checks](../../benchmarks/Materials/README.md) to create the standalone player and the 1080p WebGPU captures. Put `Dynamo.html` beside the gallery folder. Copy `after.png` there as `Dynamo.png` for the demo thumbnail. In the gallery's `Upgrades` directory, use names of the form `23-assembly-before.png` and `23-assembly-after.png`. The other camera names are `windings`, `manifold` and `baseplate`. The packer emits the same two states at every stop.

Upgrade 22 shares four material sheets with the quality report. Reproduce the [input diagnostics](../../benchmarks/Import/materials.md) and put the WebPs in the gallery's `media` directory. The assembler exposes a comparison only when both sides exist. The hosted catalogue and offline edition can use the same rendered frames.

The public Dynamo now includes all three finishes. Use `python3 examples/materials/pack.py --showcase Dynamo.html` to build it. Select **A** for vertex colours, **B** for the material graph or **C** for the layered finish. Links such as `#demo/dynamo/2/layers` hold a specific view. Upgrade 26 uses the [moving comparisons](../../benchmarks/Surface/layers.md). Each 60 Hz clip stacks the graph above the layered render so that pausing or seeking keeps the two views together.

```sh
node tests/showcase/dynamo.mjs dist/site --hardware --layers
node tests/showcase/upgrade_images.mjs dist/site 26 --motion
```
