# See, measure and play a Schwartz scene

These commands run a compiled Schwartz WebAssembly game in headless Chromium. They write PNGs, a gallery, measurements or video to a project directory. The browser tooling stays out of the shipped game.

Use the toolkit's normal build dependencies plus Node.js with Playwright and Chromium. Install the browser packages from the engine directory with `npm ci --prefix tools/agent` and `(cd tools/agent && npx playwright install chromium)`. To reuse an existing Chromium installation, set `CHROME_BIN` to its executable. For recording, install FFmpeg with libx264 and put it on the path or set `FFMPEG_BIN`.

Run the examples from the engine checkout. Every file argument after `--project lab` is relative to `lab/`. Each command writes `report.json` in `lab/.schwartz/<command>/` by default. Use `--out` to keep separate runs and `--json` to get the result on stdout.

## Inspect the starter

```sh
./schwartz new lab
./schwartz --project lab inspect --focus core --angles 8 --width 1280 --height 720
./schwartz --project lab inspect --view wireframe --angles 2 --out checks/edges
./schwartz --project lab inspect --view material --camera scene --out checks/surfaces
```

Open `lab/.schwartz/inspect/index.html`. Select a thumbnail or use ← and → to cycle through views. Home and End jump to the first and last. The readout shows camera position in metres, vertical field of view, triangles, draw calls and visible instances. Save an individual PNG or copy the directory with its images to share the offline gallery.

- The orbit camera frames the scene, ignoring background actors. `--focus NAME` frames a named actor while keeping the scene around it. `--angles` accepts 1–72 views and `--elevation` sets the tilt in degrees from −89 to 89. Use `--camera scene` for one shot from the authored camera. It cannot be combined with `--focus`.
- `--view` selects `beauty`, `albedo`, `normals`, `depth`, `material` (roughness and metal), `ao` (ambient occlusion), `indirect`, `sun` (sun visibility) or `wireframe`. The wireframe pass uses depth-tested edges from the renderer's primary opaque geometry. A uniform or empty image is flagged in `blank_views`, even when a particular debug pass is naturally flat.
- `--light day` and `--light night` temporarily change sky, sun and exposure. Authored local lights and any baked lightmaps remain in use. The default `scene` preserves the authored settings.
- Width and height default to 960 × 540 and accept 64–4096 pixels per dimension.

After reviewing two angles, approve and compare those same views with the following commands.

```sh
./schwartz --project lab inspect --angles 2
./schwartz --project lab test --visual --baseline starter --angles 2 --update
./schwartz --project lab test --visual --baseline starter --json
```

The second command writes `lab/baselines/starter/`. The third reuses the saved settings and writes a side-by-side comparison to `lab/.schwartz/test/index.html`. By default a pixel counts as changed if any RGB channel differs by more than 10. A view fails if more than 1% of its pixels change. Adjust these limits with `--tolerance` and `--max-change`. Use the same browser and device when comparing renders.

## Test movement and objectives

Save this array to `lab/walk.json`. The player lands, walks forward, collects the orange core and reaches the goal.

```json
[
  {"frames":20, "expect":{"grounded":true}},
  {"frames":160, "yaw":0, "forward":1, "expect":{"collected":1, "won":true}}
]
```

```sh
./schwartz --project lab playtest --steps walk.json --width 320 --height 180 --json
```

Open `lab/.schwartz/playtest/index.html` to see the input timeline. Select a segment to find its step, final position, displacement and expected and actual values. Green segments pass all checks, orange segments have failures and grey ones run without assertions.

For [imported Level or Actor Blueprints](../../docs/unreal-gameplay.md), send a bound key code with `{"pressKey":"KeyK"}` or `{"releaseKey":"KeyK"}`. Inspect `rulesFired`, `actionsFired`, `lastMessage`, `body.Prop.simulating`, `nextLevel` and `gameplayErrors`. For graphs with control flow, [assert the current variable values](../../examples/agent/blueprint_flow_playtest.json) using names such as `variable.bArmed` and check `pendingDelays`. A placed actor exposes `variable.<owner>.<member>`. Use the source object name from `gameplay_actors` in the conversion report. [Generate actor checks](../../examples/agent/blueprint_actor_playtest.py) or try the [Enhanced Input movement recipe](../../examples/agent/blueprint_input_playtest.json). Imported walking controls stay held until released. Map travel is recorded during a test so that assertions can finish. The [launcher check](../../examples/agent/gameplay_playtest.cjs) verifies real navigation separately.

The runner drives the engine's gameplay inputs at 60 simulation frames per second. Each script can have 1–1024 steps and 1–18,000 total frames. The default is one frame per step. Without `--steps` the runner looks for `playtest.json` in the project, then falls back to a walk and jump smoke test.

| Step field | Meaning |
| --- | --- |
| `right`, `forward`, `up` | Held movement axes from −1 to 1. Omitted axes are zero. |
| `yaw`, `pitch` | Absolute view angles in radians. A yaw of zero faces negative Z. Omitted angles keep the prior direction. |
| `sprint` | Hold for the whole step. |
| `jump`, `throw`, `interact`, `flight`, `respawn` | Set a flag to `true` to press it once at the start of the step. |
| `expect` | A map of state fields to exact numbers, booleans or inclusive numeric ranges such as `{"distance":{"min":0.5,"max":2.9}}`. |

State includes `x`, `y`, `z`, `yaw`, `pitch`, `playing`, `collected`, `total`, `won`, `nearSwitch`, `events`, `elapsed`, `thrown`, `flying`, `grounded`, `swimming`, `speed`, `contacts`, `movingBodies`, `goal` and `feet`. The runner also measures the step's horizontal displacement (`distance`), maximum foot height (`peakFeet`), maximum rigid-body contacts (`peakContacts`) and combined event bits (`eventMask`). To test a wall, place a fixed box between the spawn and the core, then check that the player's Z coordinate stays on the spawn side and `collected` stays zero.

## Measure a frame budget

```sh
./schwartz --project lab benchmark --frames 120 --target-fps 60 --json
```

Open `lab/.schwartz/benchmark/index.html` to see the frame-time chart, 95th-percentile timings, geometry and shader costs. Orange bars show CPU time and blue bars show GPU time when available.

After eight warm-up draws the benchmark renders one orbit at the requested size. It waits for pixel readback every eight frames and at the end. `fps` measures completion throughput without display pacing. `metrics` gives CPU and available GPU timings, draw calls, triangle counts and Wasm memory. `buffers` reports allocated vertex, index, instance and uniform buffer bytes. Texture storage and driver overhead are outside this count.

A separate draw at the starting pose ranks up to 20 visible opaque actors by triangle count in `objects`. The `meshBytes` for two actors can refer to the same mesh. `shaders` reports draw counts by pass and GPU times where timer queries succeed. Unavailable times are null. Compare costs using the same resolution and rendering device. `SCHWARTZ_GPU=auto` tries hardware rendering with software fallback. Use `hardware` to require acceleration or `software` to force SwiftShader.

A missed frame-rate target, a failed gameplay assertion or an excessive image difference returns exit code 1. Inspect the JSON result for details.

## Record a camera move

Save the following path as `lab/camera.json`.

```json
[
  {"time":0, "position":[4,2,5], "target":[0,1.08,0]},
  {"time":1, "position":[1,1.5,4], "target":[0,1.08,0], "fov":38},
  {"time":2, "position":[-1,2.1,3], "target":[0,1.08,0], "fov":44}
]
```

```sh
./schwartz --project lab record --seconds 2 --fps 24 --path camera.json --width 640 --height 360
```

The result is a silent H.264 MP4 at `lab/.schwartz/record/film.mp4`. Rendering can run slower than playback. Use 2–512 keyframes in increasing time order, starting at zero and ending at `--seconds`. Positions and targets are in metres with Y up. Vertical `fov` defaults to 44 degrees and accepts 15–110. The camera eases through the positions, targets and fields of view. Repeat a pose to hold it.

Omit `--path` for a full orbit. Movie width and height must be even. The defaults are 6 seconds at 24 fps. Duration can range from 0.1 to 120 seconds and frame rate from 1 to 60 fps.
