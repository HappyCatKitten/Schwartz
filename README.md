![Schwartz Engine — graphite widebody coupe under a neon monorail](docs/media/night-drive.png)

# Schwartz Engine

Write gameplay in JavaScript for the browser or use the engine directly from Rust. Pick the systems your game needs and let Cargo omit the rest.

**[Run the live showcase](https://happycatkitten.github.io/Schwartz/)** · [Download the demos](https://github.com/HappyCatKitten/Schwartz/releases/latest) · [Build a game](#build-a-game) · [Choose modules](docs/modules.md) · [Agent Toolkit](https://happycatkitten.github.io/Schwartz/toolkit/) · [Convert Unreal levels](docs/unreal-conversion.md) · [View the roadmap](ROADMAP.md)

Schwartz is an experimental, editor-free runtime. The WebAssembly, Linux and Windows players share the Rust simulation, geometry, animation and rendering logic. A small JavaScript host connects the browser to WebGL 2, optional [WebGPU](docs/webgpu.md), input and Web Audio. The native players use OpenGL with X11 or EGL on Linux and WGL on Windows. The engine has no third-party Rust crates or npm runtime dependencies.

The [rendering guide](docs/rendering.md) maps global illumination, virtualized geometry, GPU shaders and the rendering pipeline to their implementations, demos and current limits.

## Browser showcase

[![Schwartz real-time gallery](docs/media/showcase.webp)](https://happycatkitten.github.io/Schwartz/)

Choose [Lower Sector](https://happycatkitten.github.io/Schwartz/#lower-sector), [Namaqualand](https://happycatkitten.github.io/Schwartz/#namaqualand), [Smuggler’s Cove](https://happycatkitten.github.io/Schwartz/#smugglers-cove), [Neon Run](https://happycatkitten.github.io/Schwartz/#neon-run), [Dyson Sphere](https://happycatkitten.github.io/Schwartz/#dyson-sphere) or [Ocean Research](https://happycatkitten.github.io/Schwartz/#ocean-research). Use **Next scene** or **Auto-advance** to play them in sequence. **Run scene** renders locally. **Watch film** plays a 60 fps recording with stereo sound. [More demos](https://happycatkitten.github.io/Schwartz/#demos) includes Orbiter, Relay Arena, a converted Unreal level and the Relay starter alongside earlier projects.

[Explore the rendering upgrades](https://happycatkitten.github.io/Schwartz/#upgrades/1) using the same camera before and after each change. [Temporal reconstruction](https://happycatkitten.github.io/Schwartz/#upgrades/7) includes synchronized footage so you can judge shimmer in motion.

Watch the [clock reflection in Afterimage](https://happycatkitten.github.io/Schwartz/#upgrades/14) as the camera moves. [Run the station](https://happycatkitten.github.io/Schwartz/#demo/afterimage/1) and press **A** or **B** on WebGPU to compare the two traces from any of four angles. [Build the scene](examples/afterimage/).

Watch [a lamp orbit the globe](https://happycatkitten.github.io/Schwartz/#upgrades/16). In the [live WebGPU scene](https://happycatkitten.github.io/Schwartz/#demo/lightwell/100/globe/2/motion), toggle **Reuse hits** while the lamp is moving to see what the extra bounces contribute.

[Compare streamed beach detail](https://happycatkitten.github.io/Schwartz/#upgrades/17) in Smuggler’s Cove. Start a free flight at [the rowboat](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/rowboat) or [the shoreline](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/stream/shore). Press **R** to inspect mesh pages.

Try [the combined lighting test](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/day/combined/2) in Lower Sector. Press **R** to change the lamp and see the cost of caching ray hits and sharing render targets. Read the [lighting measurements](benchmarks/Surface/transfers.md) and [Cove streaming results](benchmarks/Hierarchy/README.md#combined-delivery-results).

See how [visible surfaces guide shadow detail](https://happycatkitten.github.io/Schwartz/#upgrades/12) in Sundial. In Lightwell, compare [extra light bounces](https://happycatkitten.github.io/Schwartz/#upgrades/13) on an engraved globe or [adaptive sampling](https://happycatkitten.github.io/Schwartz/#upgrades/15) on twenty narrow rails. [Run the experiment](https://happycatkitten.github.io/Schwartz/#demo/lightwell/100/rails/adaptive) to check both grids against a higher-resolution reference.

Try [off-camera lighting](https://happycatkitten.github.io/Schwartz/#upgrades/9) in [Lightwell](https://happycatkitten.github.io/Schwartz/#demo/lightwell). Try the [half-open shutter](https://happycatkitten.github.io/Schwartz/#demo/lightwell/50), turn around to see the lights behind you, then [compare moving shadows and reflections](https://happycatkitten.github.io/Schwartz/#upgrades/11). In Smuggler’s Cove, [compare coarse and streamed cliffs](https://happycatkitten.github.io/Schwartz/#upgrades/10) or [inspect the individual pages](https://happycatkitten.github.io/Schwartz/#run/smugglers-cove/compact/pages/3/11.5).

[**Fly around Exchange**](https://happycatkitten.github.io/Schwartz/exchange/) · [City comparisons](https://happycatkitten.github.io/Schwartz/exchange/compare/) · [Build the district](examples/city-stream/exchange/README.md)

Exchange is an original 2.4 km district rendered in Schwartz. Press **C** for the guided flight, or drag to look and fly with **WASD** and **Q/E**. The gallery labels each frame and separates the Crosswind comparison from the Unreal Engine references.

[**City Sample gallery**](https://happycatkitten.github.io/Schwartz/city-sample/) compares three Unreal reference frames with static 3D reconstructions rendered by Schwartz. Inspect the meshes in your browser or read the [method, results and noncommercial data credits](examples/city-study/). The full Unreal project and traffic simulation are outside this study.

[Compare renders](https://happycatkitten.github.io/Schwartz/#compare) shows two matched camera views of Lower Sector in Unreal Engine and Schwartz. Lighting, materials and exposure differ. These ports use CC0 art and layouts from [Michael Altuna](https://michaelaltuna.com/lowersector) and [Poly Haven](https://polyhaven.com/collections). All six live tours offer WebGPU and WebGL 2 in the same Rust and WebAssembly player. See the [per-scene rendering comparisons](benchmarks/WebGPU/README.md). Unreal Editor is only used for offline extraction and reference captures.

[Physics Lab](https://happycatkitten.github.io/Schwartz/#physics) now includes ten interactive demos. [Watch a Blueprint branch update live](https://happycatkitten.github.io/Schwartz/#demo/physics-flow). [Fire a Blueprint impulse and switch maps](https://happycatkitten.github.io/Schwartz/#demo/physics-blueprint), [jump a rooftop barrier](https://happycatkitten.github.io/Schwartz/#demo/physics-walk) or [launch a 3 kg carriage](https://happycatkitten.github.io/Schwartz/#demo/physics-slider). [Drive the course](https://happycatkitten.github.io/Schwartz/#demo/physics-course), [drop a ragdoll](https://happycatkitten.github.io/Schwartz/#demo/physics-ragdoll), or [switch between three maps](https://happycatkitten.github.io/Schwartz/physics/drive/index.html). See the [physics import guide](docs/chaos.md) for what transfers.

To try a trusted Unreal source project locally, [set up the importer](docs/unreal-conversion.md#launch-a-project) and run `./import-unreal.sh MyGame.uproject --open`. Test [walking from PlayerStart](docs/chaos-character.md), [sliding constraints](docs/chaos-sliders.md) and [Level Blueprint events](docs/unreal-gameplay.md) that control props and switch maps. General Blueprint graphs and C++ gameplay still need porting.

[Showcase source](examples/showcase/) · [Rebuild the scenes](examples/showcase/REBUILD.md) · [Generated site](https://github.com/HappyCatKitten/Schwartz/tree/gh-pages)

## Ocean Research

[**Take the helm**](https://happycatkitten.github.io/Schwartz/#run/ocean-research) · [**Start in heavy weather**](https://happycatkitten.github.io/Schwartz/#run/ocean-research/heavy-storm) · [Watch the film](https://happycatkitten.github.io/Schwartz/#watch/ocean-research) · [Compare three effects](https://happycatkitten.github.io/Schwartz/#upgrades/20) · [Agent import and build guide](examples/ocean_research/)

[![RV Sable sailing through a lightning storm in Schwartz](docs/media/ocean-research.webp)](https://happycatkitten.github.io/Schwartz/#run/ocean-research)

The Agent Toolkit extracted the ocean map, weather presets, wave settings and hull parameters from [Avery Lanier’s OceanResearch](https://github.com/N3onNarwhal/OceanResearch). The public crossing uses RV Sable, a research vessel built for Schwartz. Press **W** to drive, **I** to inspect the water or **M** for sound.

## Dyson Sphere

[**Watch the 60 fps film**](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere) · [**Run in Schwartz**](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) · [Compare the two cuts](https://happycatkitten.github.io/Schwartz/extras/dyson-compare.html) · [Offline HTML](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html) · [Source and build guide](examples/dyson/README.md)

Watch the sunrise over a storm on an ocean moon. Five service ships cross the solar disk, then pass beneath the gantry. Cool service lights and amber reflections sweep over the turbine as Receiver 07 powers six orbital rings. The live player starts in [Ultra](examples/dyson/README.md#checking-shimmer-in-motion). Press **Q** to lower GPU load. The 32-second film samples the same scene several times per frame to capture fast motion.

[Jump to the ring ignition](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html?shot=8) · [Compare four shots at half speed](https://happycatkitten.github.io/Schwartz/extras/dyson-motion.mp4)

[![Dyson Sphere in Schwartz, a star rising over the city lights on a moon](docs/media/dyson-sphere.webp)](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere)

## Build with an agent

Give your coding agent the [quick start](docs/agents.md) or [connect an MCP client](docs/agent-toolkit.md#connect-an-agent). The [interactive toolkit](https://happycatkitten.github.io/Schwartz/toolkit/) pairs 13 worked examples with screenshots, prompts, MCP calls and terminal commands. Import assets, edit named actors, bake lighting, inspect camera angles, test gameplay and compare renders before packaging a browser build. [Import an Unreal project](docs/unreal-conversion.md) with `--all-maps` to build a browser launcher and review each level separately. The [physics importer](docs/chaos.md) supports rigid bodies, limited joints, collision channels, triggers, Landscape collision, segmented ragdolls, four-wheel vehicles, radial forces, fracture pieces and cloth. The [gameplay test](docs/unreal-gameplay.md#reproduce-the-two-map-test) checks imported key bindings, physics events and travel between maps.

[![Agent Toolkit with Orbiter render passes and playable examples](docs/media/toolkit-showcase.webp)](https://happycatkitten.github.io/Schwartz/toolkit/)

[Toolkit manual](docs/agent-toolkit.md) · [24 MCP tool schemas](https://happycatkitten.github.io/Schwartz/toolkit/tools.json) · [Download projects and offline guide](https://github.com/HappyCatKitten/Schwartz/releases/tag/agent-toolkit-v1)

```sh
# After the toolkit setup, run from the engine directory.
python3 examples/agent/demo.py dock
./schwartz --project dock inspect --focus orbiter --angles 8 --elevation 10
./schwartz --project dock build --web
```

Open `dock/.schwartz/inspect/index.html` to review the images or `dock/dist/index.html` to run the scene.

## Watch Neon Run

[**Watch at 60 fps with sound**](https://happycatkitten.github.io/Schwartz/#watch/neon-run) · [**Run in the engine**](https://happycatkitten.github.io/Schwartz/#run/neon-run) · [Offline HTML](https://happycatkitten.github.io/Schwartz/extras/neon-run.html) · [How it works](examples/neon/README.md)

Eight shots follow the Razor under the monorail. The same Rust model drives all three car demos, down to the tread, brake calipers and polished exhaust pipes. Select the preview for the full film. In the live version press **M** for sound.

<a href="https://happycatkitten.github.io/Schwartz/#watch/neon-run">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/neon-run.png">
    <img alt="Neon Run, a real-time capture of a coupe on a rain-soaked neon street" src="docs/media/neon-run.webp" width="100%">
  </picture>
</a>

## Drive Nightshift

[**Play Nightshift**](https://happycatkitten.github.io/Schwartz/#demo/nightshift) · [Offline HTML](https://happycatkitten.github.io/Schwartz/extras/nightshift.html) · [Game source](examples/lab/night.js) · [Build guide](docs/nightshift.md)

Choose **Gate run** and steer through twelve green gates. Use **A** and **D** or the touch arrows to change lanes. **W** and **S** adjust speed. For a closer look, select **Drive**, pause to orbit the car and switch between rain, wet asphalt and dry pavement.

[![Nightshift in Schwartz, photographed from the circuit](docs/media/circuit.png)](docs/media/circuit.png)

## Captured in Schwartz

The banner above the title is concept art. The coupe on the street and all the frames below are real-time captures from the engine. Select an image to inspect the full frame.

| [Nightshift · gate run](docs/nightshift.md) | [Meridian · streamed city](docs/partition.md) |
| --- | --- |
| [![Neon gates in third-person pursuit](docs/media/gates.png)](docs/media/gates.png) | [![Coastal city with a tram and canal](docs/media/meridian.png)](docs/media/meridian.png) |


| [Afterglow · indirect light](docs/radiance.md) | [Sundial · shadow tiles](docs/shadow_pages.md) |
| [Lightwell · screen probes and reflections](docs/surface_cache.md) | [Visibility buffer · GPU shading](docs/visibility_buffer.md) |
| --- | --- |
| [![Blue light bouncing around the gallery](docs/media/afterglow.png)](docs/media/afterglow.png) | [![Sun across the bronze dial and courtyard](docs/media/sundial.png)](docs/media/sundial.png) |

In [Slipstream](docs/upscale.md), select **Drive**, switch between temporal and spatial rendering, and slow down to inspect the wheel spokes. [Highline](games/highline/game.toml) is the smallest playable 3D example. It asks for just the `gameplay` feature and lets the build tool infer the rest.

## Rendering studies

| Study | What to look for |
| --- | --- |
| [Virtual geometry](docs/virtual_geometry.md) | Coarse meshes cover missing detail while higher-resolution pages stream into a bounded cache. Optional [WebGPU compute](docs/gpu_geometry.md) selects pages and generates draw arguments. |
| [Global illumination](docs/radiance.md) | A light behind the camera illuminates matte and reflective surfaces. |
| [Shadow pages](docs/shadow_pages.md) | A moving shadow crosses fine, cached shadows under a slatted roof. |
| [Temporal reconstruction](docs/upscale.md) | The engine renders at 50–100% on each axis and reuses a display-resolution image. |
| [World streaming](docs/partition.md) | [Meridian](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Meridian.html) keeps nearby districts in a bounded cache and replaces the rest with distant silhouettes. |

The [benchmarks](benchmarks) include reproducible scenes, timings and image comparisons. On the tested AMD Linux machine at 1280 × 720, the temporal study measured a 2.46 ms median at 75% versus 3.61 ms at 100%. See the [method and quality measurements](benchmarks/Temporal/README.md) before comparing hardware or scenes.

## Play

The standalone HTML files can be opened from disk. Use a recent browser with WebGL 2 and hardware acceleration. The packaged builds use Wasm SIMD and native gzip decompression. No internet connection or installation is required once you have the files.

| Game | Goal |
| --- | --- |
| Highline | Cross the rooftop lifts, collect three cells and enter the gate |
| Sunken Relay | Follow the bridge across the lake and restore power to the ring |
| Red Canyon | Collect the cells along the canyon route |
| Physics Range | Hit all five targets with thrown balls |
| Aurora Run | Fly through fifteen checkpoints in order and cross the finish gate |
| Beacon Pier | Activate the beacon, collect the cell and cross the gate |

The four middle games share the showcase player. Highline and Beacon Pier are independent examples with their own manifests. [Night Lanes](examples/headless/README.md) runs only the physics and scene modules with its own Canvas display. [Wave Machine](docs/actors.md) uses rendering and a named actor API.

### Controls

Click **Play** to enter a world or **Free flight** to inspect it. Use **WASD** and the mouse, or drag to look. Hold **Shift** to move faster. **Space** jumps, **E** interacts, **X** or a click throws a ball and **R** returns to the start. In flight use **Space** or **E** to rise, **Q** to descend. **F** toggles flight when the challenge allows it.

On the web, **P** pauses, **M** toggles sound if included, **G** changes quality, **V** steps through render views and **K** saves a screenshot. Use the statistics button to see CPU, GPU and frame counts. The settings panel can benchmark a camera path and export a JSON record. Touch controls and a gamepad are also supported. The native player prints its controls and build-specific options with `--help`.

## Build a game

If you want to get started in JavaScript, download [Relay with its source and prebuilt SDK](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/JavaScript-Starter.zip). Follow the [JavaScript quick start](docs/javascript.md) or inspect the [Nightshift game](examples/lab/night.js) to see how to write controls, cameras and scoring. No Rust toolchain is needed to run a prebuilt game or use the prebuilt SDK.

### Build from source

Use current stable Rust with Cargo, Python 3.11+ and the Wasm standard library. The project was tested with Rust 1.99.1. From this directory, run

```sh
rustup target add wasm32-unknown-unknown
python3 build.py --game games/highline/game.toml --explain
python3 build.py --game games/highline/game.toml --compact \
  --out dist/highline.html --report dist/highline.json
```

Open `dist/highline.html`. The level is already included in the repository. Edit [examples/mini.rs](examples/mini.rs) to change the game and run the following to regenerate its level.

```sh
cargo run --release --features levels,gameplay --example mini -- games/highline/mini.scw
```

A project manifest like this belongs beside the level file.

```toml
[game]
title = "Highline"
level = "mini.scw"
objective = "Collect all three cyan cells, then enter the orange gate."

[engine]
modules = ["gameplay"]
```

Add only the systems you want. For a build with shadows and bloom, use `modules = ["gameplay", "shadows", "bloom"]`. Use an optional `exclude` list to protect a budget. `--explain` shows each dependency path and `--report` records the actual result.

### Other targets

```sh
# Browser showcase with four worlds
python3 build.py --compact --out dist/showcase.html

# A game with sound, water, sky, shadows and more
python3 build.py --game games/pier/game.toml --compact --out dist/pier.html

# Just the renderer, delivered as a reusable module
python3 build.py --sdk-only --modules renderer --compact --sdk dist/renderer.mjs

# No canvas or graphics device required
python3 build.py --sdk-only --modules physics --compact --sdk dist/physics.mjs

# Offline audio with no canvas, or positional sounds and physics together
python3 build.py --sdk-only --modules audio --compact --sdk dist/audio.mjs
python3 build.py --sdk-only --modules audio,physics --compact --sdk dist/simulation.mjs

# Linux player with just the Highline game, no Wasm toolchain needed
python3 build.py --game games/highline/game.toml --native-only --native dist/highline
./dist/highline --modules
./dist/highline
```

To emit a native executable alongside HTML in one invocation, add `--native dist/highline` to the first build. Use `--sdk dist/highline.mjs` to embed the same game in an existing browser app. With `--sdk-only` the packager skips HTML. `--help` lists all flags.

### Native platforms

The default build targets your Cargo host. Set `--native-target` to build the same manifest for another target with an installed Rust standard library, linker and platform libraries. Choose `.exe` for Windows outputs.

| Target | Window and graphics | Tested environment |
| --- | --- | --- |
| Linux x86-64 | X11, GLX or headless EGL | Physical AMD graphics and Mesa software rendering |
| [Linux ARM64](docs/arm64.md) | X11 or EGL | QEMU with ARM64 llvmpipe for offscreen rendering |
| [Windows x64](docs/windows.md) | Win32, WGL and optional WinMM audio | GNU target through Wine, including interactive checks |

The last two ports need testing on physical machines running their target operating systems.

### Native Linux

Install a build toolchain and the development link libraries for GL and X11. The tested host provides `libGL.so.1`, `libEGL.so.1` and `libX11.so.6`. Builds with photographic skies or materials also use `libwebp.so.7`. Audio uses `libpulse-simple.so.0`. Windowed play needs an X11 session, including XWayland. For offscreen capture and benchmarks, the native host creates an EGL context.

```sh
cargo build --release --features desktop,showcase --bin schwartz-player
./target/release/schwartz-player --scene relay
./target/release/schwartz-player --headless --scene aurora --size 1280x720 \
  --frames 17 --capture aurora.ppm
./target/release/schwartz-player --headless --scene relay --size 1280x720 \
  --quality 2 --benchmark --frames 360
```

The benchmark warms ten frames, follows a deterministic camera path and waits for GPU completion after each timed frame. Normal play permits overlapping work. The native benchmark excludes a window, HUD and an active game. Report the quality, dimensions, hardware and driver when comparing results.

## Integrate the library

A project can depend directly on the Rust library. By default it exports math and deterministic noise. Select features in the consuming game's Cargo manifest.

```toml
[dependencies]
schwartz = { path = "../Schwartz", default-features = false, features = ["physics"] }
```

The [independent bowling game](examples/headless) demonstrates this path. To choose startup order for your own systems, see [Rust module lifecycle](docs/lifecycle.md) or run `cargo run --features lifecycle,physics --example boot -- 33 --trace`. For an interactive browser scene, see the [JavaScript SDK](docs/web.md). For audio cues in a worker or embedded game, see the [standalone mixer](docs/audio.md#standalone-webassembly-mixer).

## Guides

| Topic | Example or reference |
| --- | --- |
| [Feature selection and dependencies](docs/modules.md) | [Build tool](build.py) and [Cargo graph](Cargo.toml) |
| [Make a small platform game](docs/mini.md) | [Highline](examples/mini.rs) and [Beacon Pier](examples/first_world.rs) |
| [JavaScript host](docs/web.md) | [Named actors](docs/actors.md) and [Wave Machine](examples/web) |
| [Physics from JavaScript](docs/physics-js.md) | [Replay and query tests](tools/sim.test.mjs) |
| [Rust module lifecycle](docs/lifecycle.md) | [Bank Shot](examples/boot.rs) |
| [Import static and animated models](docs/models.md) | [GLB and OBJ reader](src/model.rs) |
| [Rigging and animation](docs/animation.md) | [Pennant](examples/animate.rs) |
| [Reflections and materials](docs/reflections.md) | [Material study](examples/reflections.rs) |
| [Controls and accessibility](docs/controls.md) | [Keyboard remapping and motion checks](tests/controls_web.mjs) |
| [Cook levels and models for delivery](docs/cook.md) | [Verify mesh pages, regions and tile archives](tests/cook.rs) |
| [WebGPU and WebGL 2 fallback](docs/webgpu.md) | [Image and game state checks](benchmarks/WebGPU/README.md) |
| [Frame profiling and budgets](docs/budgets.md) | [Checks for Highline](tests/budgets_highline.toml) |
| [Background jobs](docs/jobs.md) | [Page reads in browser workers](tests/jobs_web.mjs) |
| [Save and resume](docs/checkpoint.md) | [Portable checkpoints](examples/checkpoint.rs) |
| [Multiplayer](docs/multiplayer.md) | [Two browser clients](docs/multiplayer-web.md) and [UDP example](examples/multiplayer.rs) |
| [Pathfinding and navigation](docs/navigation.md) | [Route closures and recovery](tests/navigation.mjs) |
| [Audio](docs/audio.md) | [Synthesizer and mixer](src/audio.rs) |
| [Asset credits](docs/assets.md) | Processed maps, meshes, skies and font licenses |

## Verify a checkout

```sh
cargo test --all-targets --all-features
cargo test --doc --all-features
cargo clippy --all-targets --all-features -- -D warnings
python3 tools/check_modules.py --plan-only
python3 tools/check_modules.py --extended --cargo --compact
python3 tools/check_modules.py --small --scalar
```

Full native tests need the Linux link libraries. The last two tests also use Node 20+ for real Wasm with a recording graphics host. Rust-only games can test without those dependencies. For example, run `cargo test --features levels,gameplay --example mini`.

## Scope of this prototype

The full renderer combines adaptive terrain, instanced scenery, distance-based geometry, deferred materials, a small tiled light list, shadow maps, water reflections, temporal filtering, bloom and atmospheric effects. It uses screen-space approximations for some secondary light and reflections. Those disappear or lose information outside the view. The base level stays resident. Geometry pages and scenery cells can use separate streaming budgets. Browser games can include WebGPU alongside WebGL 2. Native builds use desktop OpenGL.

Static GLB and OBJ import, programmatic skeletal clips and a sphere and oriented-box solver are available. The partition module streams static scenery, with limited support for game state. Large-scale network replication and deforming-mesh reprojection remain open work. The measurements describe specific workloads. They do not establish parity with any other engine.
