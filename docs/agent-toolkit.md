# Schwartz Agent Toolkit

[Try the interactive examples](https://happycatkitten.github.io/Schwartz/toolkit/) · [Agent quick start](agents.md) · [MCP tool schemas](https://happycatkitten.github.io/Schwartz/toolkit/tools.json) · [Download the demos and offline guide](https://github.com/HappyCatKitten/Schwartz/releases/tag/agent-toolkit-v1)

One set of commands drives the terminal, CI and an MCP server. Build an editable scene, inspect the real WebAssembly renderer from several cameras, change one object and check what changed. The CLI uses Python for offline processing and Node for browser automation. Your game runs in Rust, WebAssembly and the Schwartz browser host.

[Convert an Unreal project](unreal-conversion.md) · [Test imported physics](chaos.md) · [Play a Level Blueprint](unreal-gameplay.md) · [Import and optimise assets](../tools/agent/assets_usage.md) · [Bake lighting](../tools/agent/lighting_usage.md) · [Browser tests and film](../tools/agent/browser_usage.md) · [MCP setup](#connect-an-agent)

## Install

The commands below use Bash from the engine directory. Use Python 3.12, Rust with Cargo, Node.js 20+ and npm. The example uses Chromium with WebGL 2. FFmpeg with libx264 is needed for video. Blender 4.5+ is needed for FBX and Blender files. The [Unreal bridge](unreal-conversion.md) uses a compatible Unreal Editor to extract source maps.

```sh
python3.12 -m venv tools/agent/.venv
. tools/agent/.venv/bin/activate
python -m pip install -r tools/agent/requirements.txt
rustup target add wasm32-unknown-unknown
npm ci --prefix tools/agent
(cd tools/agent && npx playwright install chromium)
export SCHWARTZ_HOME="$PWD"
export PATH="$SCHWARTZ_HOME:$PATH"
```

Run the activation and two export lines in each new terminal, or run `./schwartz` from the engine directory. On Windows call `python schwartz` with the environment active. Set `CHROME_BIN`, `BLENDER_BIN`, `FFMPEG_BIN` or `UE_EDITOR` to select particular executables. You can skip the browser download if `CHROME_BIN` is set. Use `schwartz --help` and `schwartz <command> --help` for flags.

## Build and test a first game

```sh
schwartz new relay --title Relay
cd relay
schwartz doctor
schwartz playtest --json
schwartz build --web
```

Open `dist/index.html` in a desktop browser. Drag to orbit and scroll to zoom. Click **Play**, look with the mouse and move with WASD. Hold Shift to run. Space jumps, click throws, E interacts, F toggles flight, R respawns and Esc returns to the authored camera. H hides or restores the controls.

The starter writes `playtest.json`. Its six steps check that the player lands, moves forward, collects the orange core, reaches the goal and stops. Open `.schwartz/playtest/index.html` and select a step to inspect its inputs and assertions. `schwartz test` runs the same script. Create another script to test a specific change with `schwartz playtest --steps walk.json`.

![Playtest timeline with six passing assertions, one pickup and the goal reached](media/toolkit-playtest.png)

## Import an ocean and test the helm

Use [the OceanResearch recipe](../examples/ocean_research/README.md) to extract the actual ocean map, weather presets and boat setup from a trusted source checkout. Pass `ocean_research: true` to `schwartz_unreal_convert` or `schwartz_unreal_export`. The converted project supports `schwartz_playtest` with `forward` for throttle and `right` for steering. The default script accelerates, turns and checks speed, movement and grounding. [Run the public crossing](https://happycatkitten.github.io/Schwartz/#run/ocean-research).

## Inspect an imported model

From the engine directory, create an independent demo. The [demo script](../examples/agent/demo.py) calls the CLI to import [Orbiter](../examples/agent/orbiter.glb), place it and set its camera. It adds reusable hangar parts and a short camera path through the same editable scene format. No model download or Blender installation is needed for this GLB.

```sh
cd "$SCHWARTZ_HOME"
python examples/agent/demo.py dock
cd dock
schwartz inspect --focus orbiter --angles 8 --elevation 10 --width 1440 --height 810 --out views
schwartz inspect --camera scene --view wireframe --width 1440 --height 810 --out edges
schwartz inspect --camera scene --light night --out night
```

Open `views/index.html`. Use the arrow keys to rotate through the eight PNGs. The strip below the image reports visible instances, triangles and draw calls for that view. With `--camera scene` the inspector uses the startup camera. The orbit camera frames the scene or a named actor. Use `--background` for scenery that should stay visible without affecting automatic framing.

![Eight rendered views of the imported Orbiter drone in its hangar](media/toolkit-inspector.png)

Switch to `edges/index.html` to check the silhouette and triangle density. Other passes include `albedo`, `normals`, `material`, `depth`, `ao`, `indirect` and `sun`. A blank or completely uniform image fails inspection. Some diagnostic passes can legitimately be uniform.

![Schwartz wireframe inspection showing the drone geometry](media/toolkit-wireframe.png)

## Catch a visual regression

Review the authored camera before approval. In the dock project, move the drone 30 cm, compare it against the approved image, then put it back.

```sh
schwartz inspect --camera scene --width 1440 --height 810 --out review
# After reviewing review/index.html
schwartz test --visual --baseline dock --update --camera scene --width 1440 --height 810
schwartz move orbiter --at 0,.3,0
schwartz test --visual --baseline dock --out regression --json  # expected exit 1
schwartz move orbiter --at 0,0,0
schwartz test --visual --baseline dock --json
```

On the run shown here, 362,299 pixels changed, or 31.06% of the frame. Restoring the drone returned the difference to zero. Open `regression/index.html` and switch between **Side by side** and **Wipe**. Orange marks pixels whose largest absolute RGB channel change exceeded `--tolerance`, default 10 on a 0–255 scale. Each view must stay within `--max-change`, default 0.01, or 1%.

![Actual failed visual comparison showing the approved drone, the raised drone and the changed pixels](media/toolkit-regression.png)

Commit `baselines/<name>/` with the project when using visual tests in CI. Only `--update` writes an approval. A comparison reuses the saved render settings. Keep the same renderer, browser, GPU and driver where possible. Set `SCHWARTZ_GPU=software` to request SwiftShader, `hardware` to require acceleration or `auto` to allow fallback.

## Edit, prepare and measure a scene

Use a fresh scratch project for these commands. Paths after `--project` resolve from the project directory. Names are unique within each of the asset, material and actor lists.

```sh
cd "$SCHWARTZ_HOME"
schwartz new workshop --empty
cd workshop
schwartz import "$SCHWARTZ_HOME/examples/agent/orbiter.glb" --name drone
schwartz place drone --name scout --at 0,0,0
schwartz move scout --rotation 0,-25,0 --scale 1,1,1
schwartz camera --position 2.45,2.52,5.25 --target 0,1.32,0 --fov 31
schwartz optimise drone --name drone-low --ratio .5 --size 256 --json
schwartz move scout --asset drone-low
schwartz material "$SCHWARTZ_HOME/assets/a3.webp" --name rust --size 256 --strength 3
schwartz place box --name plinth --material rust --at 0,.10,0 --scale 3,.20,2
schwartz place light --name key --color .2,.7,1 --at -2,3,1 --glow 30 --range 6
schwartz list --json
schwartz inspect --camera scene --out low
schwartz remove plinth
schwartz move scout --asset drone
schwartz doctor --json
```

- **Import and optimisation** support static GLB, glTF, OBJ with MTL, FBX and Blender geometry. The importer keeps source hierarchy metadata and applies transforms to vertices. Blended transparency uses a cutout approximation. Simplification preserves open edges and UV seams. Check `lod.actual_ratio`. Switch to a lower-detail copy explicitly.
- **Scene editing** uses metres, Y up, rotations in degrees and RGB tint values from 0 to 1. Primitives include `box`, `sphere` and `cylinder`. Use `--body fixed` for a collider. Use `--action pickup` or `--action goal` with `--range` to add objectives. Gameplay actions and dynamic bodies require single-mesh actors. Removing an actor keeps its source asset.
- **Materials** estimate surface detail from image brightness. See the [map packing reference](../tools/agent/assets_usage.md) for normal, roughness, metallic and occlusion outputs. Use `--material -` to restore the original surface. Roughness, metallic and glow factors on textured surfaces multiply the corresponding texture channels.
- **Project doctor** checks resources, actor references, numeric constraints, scene assembly, bake freshness and available dependencies. A missing optional tool can be a warning. A broken scene or failed assertion returns a non-zero status.

### Library

```sh
schwartz library search lantern
schwartz library fetch lantern
schwartz library use lantern --name streetlight
schwartz library add my-drone "$SCHWARTZ_HOME/examples/agent/orbiter.glb" --license LicenseRef-Owned --credit "Schwartz Orbiter example"
schwartz library search drone --json
```

The [catalogue](../tools/agent/library.json) pins five CC0 samples from the [Khronos glTF collection](https://github.com/KhronosGroup/glTF-Sample-Assets) with source links, sizes, credits and SHA-256 digests. Only `fetch` downloads catalogue items. The project keeps verified copies under `library/`. Register your own self-contained GLBs with accurate licence and credit information. The toolkit records these declarations and checks file integrity.

### Lighting

```sh
cd "$SCHWARTZ_HOME/relay"
schwartz lighting bake --resolution 64 --samples 8 --reflections --json
schwartz inspect --camera scene
schwartz build --web
```

The [lighting baker](../tools/agent/lighting_usage.md) unwraps static geometry, traces visibility and one diffuse bounce, then optionally captures six HDR faces for one local reflection probe. The generated cache lives in `.schwartz/bake/`. If scene inputs change, builds warn and fall back to dynamic lighting until rebaked.

### Profiling and film

```sh
cd "$SCHWARTZ_HOME/dock"
schwartz benchmark --focus orbiter --frames 120 --width 960 --height 540 --target-fps 60
schwartz record --seconds 5 --fps 24 --width 1440 --height 810 --path flight.json
schwartz build --web --json
```

Open `.schwartz/benchmark/index.html` for frame timings, draw calls, geometry and shader costs. Throughput is unpaced and can differ from displayed FPS. GPU timers depend on browser support. Buffer counts exclude textures and driver overhead. Opaque actor rankings use one camera pose. The video is a silent H.264 file at `.schwartz/record/film.mp4`. Omit `--path` for an orbit. [Camera and input file formats](../tools/agent/browser_usage.md) include all supported fields.

![Profiler with measured frame times and the most expensive opaque actors and shader passes](media/toolkit-benchmark.png)

## Connect an agent

`schwartz mcp --project /absolute/workspace` starts a local stdio server. Use the Python interpreter from the toolkit environment so a desktop MCP client resolves the same dependencies as the terminal. Replace the three paths in this example. Ensure Cargo, Node and FFmpeg are on the server's PATH.

```json
{
  "mcpServers": {
    "schwartz": {
      "command": "/absolute/Schwartz/tools/agent/.venv/bin/python",
      "args": ["/absolute/Schwartz/schwartz", "mcp", "--project", "/absolute/workspace"]
    }
  }
}
```

The server exposes 24 tools with typed arguments. Tool names use `schwartz_` followed by the command with spaces replaced by underscores. For example, call these tools in order. Each row gives the tool name and its arguments.

| Tool | Arguments |
| --- | --- |
| `schwartz_new` | `{"path":"game","empty":true}` |
| `schwartz_import` | `{"project":"game","source":"../models/ship.glb","name":"ship"}` |
| `schwartz_place` | `{"project":"game","asset":"ship","name":"pilot","at":[0,0,0]}` |
| `schwartz_inspect` | `{"project":"game","focus":"pilot","angles":4}` |
| `schwartz_build` | `{"project":"game","web":true}` |

The model must already be in the workspace. Each command returns structured JSON. Inspection also returns an inline JPEG contact sheet for up to eight views. Source files and generated projects stay within the configured workspace. Use a trusted workspace. Opening a Blender or Unreal project invokes installed software. Unreal Editor launches through MCP require `SCHWARTZ_MCP_UE=1`. Offline conversion of an exported `scene.json` works without that setting.

## Automation and files

- Add `--json` to any task command. Standard output is one JSON object with `ok` and task-specific fields. Errors include `error` or the failed checks. Exit 0 means success, 1 means a failed check or budget, and 2 means invalid input or a tool failure. The MCP server uses stdio for its own protocol.
- Keep `schwartz.json`, `assets/`, `materials/`, input scripts and approved baselines. `dist/index.html` contains the game, runtime and assets. The browser probes, development dependencies and profiler stay outside the release.
- Reports default to `.schwartz/<command>/` with `report.json`. Use `--out` to preserve separate runs. Use dedicated directories. The toolkit refuses to replace unrelated output files. Concurrent writers to one project receive a busy error and can retry.
- Run the automated suite from the engine directory with `python -m unittest discover -s tests -p 'toolkit_*.py' -v`. Browser tests compile a Wasm starter. Set `SCHWARTZ_TEST_BROWSER=1` for additional CLI, MCP and report checks. Set `BLENDER_BIN` for real FBX and .blend fixtures and `SCHWARTZ_LIGHTING_PAGE` to the absolute path of a probe-enabled `.schwartz/index.html` from the lighting exercise to test HDR capture.
