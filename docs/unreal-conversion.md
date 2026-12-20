# Import an Unreal project into Schwartz

Use the [Agent Toolkit](agent-toolkit.md) to convert one or all available maps from a source `.uproject`. Each map becomes an editable Schwartz project. The default conversion also builds an offline HTML player. The resulting world supports camera inspection, free flight and [simulation of imported bodies, joints, vehicles, fracture pieces, radial forces and cloth](chaos.md). [Level Blueprint events](unreal-gameplay.md) can drive physics and travel between converted maps. General Blueprint and C++ gameplay still needs a port.

![A street-level camera from Lower Sector, converted from the Unreal map and running in the Schwartz WebGL player](media/toolkit-sector.png)

## Try a project

First follow the [toolkit setup](agent-toolkit.md#install). Set `UE_EDITOR` to the absolute path of a compatible UnrealEditor-Cmd executable. Use a project you trust. Opening a project can load its native modules and plugins. The scanner only reads files and can run without Unreal installed.

```sh
export UE_EDITOR="/absolute/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd"
schwartz unreal scan "/projects/City/City.uproject" --json
```

### Launch a project

On Linux, after toolkit setup, run `./import-unreal.sh /path/to/Trusted.uproject --open` from the engine directory. This [shortcut](../import-unreal.sh) enables the native readers, Landscape conversion, and previews. It creates a sibling folder called `Trusted-Web`, adding a number if needed. Pass `--map` to convert a single level. Use `--out` to choose another destination.

On Linux, this command builds the optional editor readers, converts the maps and opens the generated launcher. Use a fresh destination outside the source project.

```sh
./schwartz unreal convert "/projects/City/City.uproject" --all-maps \
  --physics-bridges --landscapes --out city-levels --preview --open --json
```

- Open `city-levels/dist/index.html` to start the configured game map. Pick another level from the list or press **Restart**. Each level loads into a clean instance. [OpenLevel by name](unreal-gameplay.md) can trigger the same switch. Each switch resets game state. Streaming, seamless travel and save-game logic need separate work.
- Inspect `city-levels/conversion/index.html` for per-level reports and errors. The project JSON includes `converted`, `failed`, `requested_map`, `entry_map` and `maps`. If a level fails to import, the launcher uses the first success. If none succeed, the command returns an error and preserves the report.
- Inspect `maps[].startup` for [vehicle possession and PlayerStart](unreal-startup.md). Check `maps[].stats` and the detailed warnings for skipped actors and approximations. A successful build alone does not establish gameplay compatibility.
- Use `./schwartz --project city-levels/levels/level-0001 doctor --json` on an individual generated level. Its standalone player lives under that level's `dist/`. The launcher keeps a copy of each player under the top-level `dist/`. After editing and rebuilding a level, refresh its corresponding HTML copy there.
- Omit `--preview` and `--open` for automated builds without a browser. The MCP tool `schwartz_unreal_convert` accepts `all_maps` with the same trusted-project restrictions as a single map.

### Choose a single level

Read `maps`, `default_map`, `engine`, `plugins` and `warnings`. Pick a package path exactly as listed, without a `.umap` extension. Use a new destination outside the Unreal project. From a desktop terminal, `--open` launches the completed build in your default browser. Omit it on a headless machine.

```sh
schwartz unreal convert "/projects/City/City.uproject" \
  --map /Game/Maps/Downtown --out city-web --preview --open
schwartz --project city-web doctor --json
schwartz --project city-web inspect --camera scene --view normals --out checks/normals
```

**Open `city-web/conversion/index.html` first.** Review the captured image, search for actors by label or asset, and check the skipped classes and warnings. **Open build** starts `city-web/dist/index.html`. Drag to orbit, scroll to zoom, or choose **Play** to explore. Use WASD to move, the mouse to look, Space to ascend, Q to descend, and Esc to return to the camera.

![Conversion report with a Schwartz frame, import totals, skipped classes, warnings and searchable actors](media/toolkit-unreal.png)

| Option | Effect |
| --- | --- |
| `--all-maps` | Build all discovered maps independently. Combine with `--map` to pick the first one. Named cameras and the OceanResearch preset require a single level. |
| `--map /Game/…` | Choose a source map. Omit to use a detected startup map or the only available map. |
| `--camera NAME` | Choose an exported camera by label or unique name. The default is the first camera, then an exterior view for a converted car, then a PlayerStart or automatic framing. |
| `--preserve-materials PREVIOUS` | [Carry material edits forward](../tools/agent/material_reimport.md) by source identity into a fresh output. Inspect the conflicts and swatches in `conversion/index.html`. MCP uses `preserve_materials`. |
| `--size 256` | Set texture resolution. Shared, identical packed layers are reused. Higher values raise memory and file size. |
| `--physics-bridges` | On Linux, build and cache the [native physics readers](chaos.md#import-vehicle-fracture-radial-force-and-cloth-data) using the installed Unreal Editor. Use this flag for trusted source projects. |
| `--preview` | Render a 1440 × 810 preview. For maps with cloth or moving rigid bodies, also simulate 1.5 seconds and capture the result. Requires Playwright and WebGL 2. |
| `--no-build` | Produce the editable project without compiling a release. Omit `--preview` too to avoid the web toolchain. |
| `--json` | Print counts, loss summaries, output paths and warnings as one JSON object. The complete actor mapping stays in `conversion/report.json`. |

## Import the OceanResearch simulation

[Try the browser demo](https://happycatkitten.github.io/Schwartz/#run/ocean-research) or [rebuild both boats](../examples/ocean_research/README.md). For Avery Lanier’s [OceanResearch](https://github.com/N3onNarwhal/OceanResearch) project the bridge has an opt-in data adapter.

```sh
schwartz unreal convert OceanResearch/OceanResearch.uproject \
    --ocean-research --size 1536 --out crossing --preview
schwartz --project crossing playtest --json
```

The adapter defaults to `/Game/Maps/L_Dev_Ocean`. It reads wave parameters, weather graph literals and hull components, then links the boat, water grid and Landscape to a Schwartz simulation. Check the report for the wave, weather and buoyancy counts. Rebuilding the converted project does not need Unreal. Changes to Blueprint graph wiring can require an adapter update.

Both `unreal export` and `unreal convert` accept these options.

| CLI | MCP boolean | Scope |
| --- | --- | --- |
| `--content-only` | `content_only` | Stages asset packages in a temporary project with stock plugins and separate editor caches. Requires trusted assets. Omits source configuration, project code and custom plugins. |
| `--landscapes` | `landscapes` | Exports supported terrain. With `--physics-bridges`, saved collision tiles can supply the mesh and physics, including loaded streaming proxies. See [Landscape limits](chaos.md#what-the-importer-preserves). |
| `--ocean-research` | `ocean_research` | Enables both options above and extracts this project’s simulation data. |

## Separate extraction from conversion

For a flyable map from one or more World Partition exports, see [stream a city](city_stream.md). The CLI command `schwartz unreal city` and MCP tool `schwartz_unreal_city` produce a paged `.sccity` archive and an optional browser viewer.

The editor step runs a [Python commandlet](https://dev.epicgames.com/documentation/en-us/unreal-engine/scripting-the-unreal-editor-using-python) with PythonScriptPlugin, EditorScriptingUtilities and GLTFExporter. The bridge requests these plugins for the launch. Build any project modules required by your editor version first. The bridge saves its export in a new directory. Unreal itself may populate its normal caches. The original source remains the reference for later exports.

```sh
schwartz unreal export /projects/City/City.uproject --map /Game/Maps/Downtown --out city-export
schwartz unreal convert city-export/scene.json --out city-port --no-build
schwartz --project city-port build --web
```

Keep the entire `city-export/` directory together. Its `scene.json` contains the Unreal transforms, component identities, camera and light settings and conversion warnings. `glb/` contains mesh and material variants. Relative image references point into `glb/textures/`. Move this folder to another machine to do the conversion without Unreal installed.

After conversion, edit `schwartz.json` or use the CLI. For example, copy an actor name from the conversion report and use `schwartz --project city-port move NAME --at 2,1,-3`, then rebuild. The report is a snapshot of the import. Re-export changed Unreal data into a fresh folder to preserve your local edits.

For MCP clients, use `schwartz_unreal_scan`, `schwartz_unreal_export` and `schwartz_unreal_convert`. The server allows scanning and exported scene conversion by default. Launching the editor through MCP requires an explicit `SCHWARTZ_MCP_UE=1` in the server environment and a trusted workspace. The desktop `--open` option is CLI-only. With `preview: true` the conversion tool also returns a JPEG preview to the agent.

## What transfers

| Source | Result |
| --- | --- |
| Loaded, visible static mesh components, including supported components on Blueprint actors and instances | Reusable static geometry. Actor and component transforms convert from centimetres, Z up to metres, Y up. Mirrored instances get corrected winding and tangent frames. |
| Material instances, texture samples, constants, arithmetic, masks and supported blends | [Material translation](unreal-materials.md) maps supported inputs directly or bakes compatible static subgraphs. The local report shows each source, decision, named exception and material swatch. Dynamic expressions, arbitrary custom functions and independent texture transforms need review. |
| Projected decals and constant glass | [Material checks](../benchmarks/Import/materials.md) cover projector placement, tint and ordering, emission, alpha, roughness and simple glass panes. Unsupported effects may need a custom shader. |
| Perspective cameras, CineCameraActors and PlayerStart | Converted camera position, forward direction and approximate vertical field of view. The camera list stays in the scene metadata. Lens effects, camera roll and Sequencer animation are outside the conversion. |
| One directional sun, up to 32 local lights, sky, fog and post-process volumes | The [shot report](../benchmarks/Parity/shot.md) records spot cones, panel dimensions, orientation, shadow flags, unit conversion and grade controls. It lists unsupported overrides and the limits of shared exposure, sky and fog. |
| Box, sphere and capsule colliders, simulated static mesh components, and supported Physics Constraints | [Schwartz physics](chaos.md) uses the imported mass, collider, gravity, damping, friction, restitution and break limits. Check bounds approximations in the report. |
| Physics Assets and trigger volumes | [Segmented ragdolls](chaos-ragdoll.md), twist and swing limits, [collision responses and overlaps](chaos-channels.md). Check unsupported drives and animation. |
| Four-wheel vehicles placed or [spawned by GameMode](unreal-startup.md) and Radial Force components | [Vehicle controls](chaos-vehicles.md), tyre contacts, brake and steering inputs. Continuous forces and explicit impulses transfer. [Supported Level Blueprint events](unreal-gameplay.md) can fire radial impulses. |
| [Geometry Collections](fracture.md) and cloth | The native readers extract fracture pieces and simulation triangles. Check anchors, inferred bonds, cloth pins and proxy warnings. |
| Character pawns and persistent Level Blueprints | [Walking from PlayerStart](chaos-character.md), [keyboard and overlap events](unreal-gameplay.md), scalar variables, branches, sequences, delays, impulses, simulation toggles and literal map travel. |
| Niagara, skeletal animation, navigation, other gameplay logic, UI, audio and complex collision | Require separate work. Free flight lets you inspect the map. Report counts describe loaded actors and encountered components. They do not enumerate hidden dependencies or unloaded World Partition cells. |

The converter reads a source project with loose `Content/*.umap` files or the bridge's exported manifest. Packaged games, cooked archives and arbitrary individual `.uasset` files are outside this workflow. The resident stage supports 4,096 runtime instances, 256 meshes, 1,024 materials, 256 distinct texture layers, a 32-megapixel layer budget per channel group and a 64 MiB geometry file. Split larger levels before conversion. These limits apply to the generated stage, including extra mesh parts and mirrored variants.

## Verified example

The screenshots show the [Lower Sector](../examples/showcase/export/lower/README.md) city by Michael Altuna. This test used a scratch copy of its staged Unreal 5.9 project and the general converter. The CLI invoked the editor, exported the map, built the browser player and rendered its preview.

```sh
schwartz unreal convert ue/Sector.uproject --map /Game/LS_Mod/MA_Mod03 \
  --camera CineCameraActor_1 --out sector --preview --json
```

The original conversion included **1,348 static mesh placements**, 313,334 placed triangles, 101 mesh and material combinations, 27 distinct packed texture layers, 16 lights, two cameras and a player start. The report counted 64 skipped or substituted items, including 51 decals and a sky dome. Animated emission, glass and two layered colours required approximations. This test covers the Linux 5.9 commandlet on a static level. Other project versions, plugins and game systems can need different preparation.

The [public demo](https://happycatkitten.github.io/Schwartz/#demo/sector-conversion) and [downloadable project](https://github.com/HappyCatKitten/Schwartz/releases/tag/agent-toolkit-v1) use Schwartz boxes for five engine mesh variants across 20 placements. The public version retains the artist’s surfaces and all 1,348 placements, with 312,566 placed triangles. The screenshots above show this version. See the [recipe and credits](../examples/agent/README.md).
