![Schwartz Engine — orange endurance racer under a neon monorail](docs/media/schwartz.png)

# Schwartz Engine

Build a game in Rust. Run it in a browser or on Linux. Pick the systems your game needs and let Cargo omit the rest.

**[Download the demos](https://github.com/HappyCatKitten/Schwartz/releases/latest)** · [Build a game](#build-a-game) · [Choose modules](docs/modules.md) · [View the roadmap](ROADMAP.md)

Schwartz is an experimental, editor-free runtime. The WebAssembly and Linux players share the same simulation, geometry, animation and rendering code. A small JavaScript host connects the browser to WebGL 2, input and Web Audio. The native host uses OpenGL, X11 and EGL. The engine has no third-party Rust crates or npm runtime dependencies.

## Captured in Schwartz

The banner is illustrated concept art. These screenshots come directly from the running engine. Select an image to inspect the full frame.

[![Slipstream running at 75% resolution, with the reconstruction inspector open](docs/media/slipstream.png)](docs/media/slipstream.png)

| [Afterglow · indirect light](docs/radiance.md) | [Sundial · shadow tiles](docs/shadow_pages.md) |
| --- | --- |
| [![Blue light bouncing around the gallery](docs/media/afterglow.png)](docs/media/afterglow.png) | [![Sun across the bronze dial and courtyard](docs/media/sundial.png)](docs/media/sundial.png) |

In [Slipstream](docs/upscale.md), select **Drive**, switch between temporal and spatial rendering, and slow down to inspect the wheel spokes. [Highline](games/highline/game.toml) is the smallest playable 3D example. It asks for just the `gameplay` feature and lets the build tool infer the rest.

## Rendering studies

| Study | What to look for |
| --- | --- |
| [Virtual geometry](docs/virtual_geometry.md) | Coarse meshes cover missing detail while higher-resolution pages stream into a bounded GPU cache. |
| [Global illumination](docs/radiance.md) | A light behind the camera illuminates matte and reflective surfaces. |
| [Shadow pages](docs/shadow_pages.md) | A moving shadow crosses fine, cached shadows under a slatted roof. |
| [Temporal reconstruction](docs/upscale.md) | The engine renders at 50–100% on each axis and reuses a display-resolution image. |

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

To emit a Linux executable alongside HTML in one invocation, add `--native dist/highline` to the first build. Use `--sdk dist/highline.mjs` to embed the same game in an existing browser app. With `--sdk-only` the packager skips HTML. `--help` lists all flags.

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
| [Import static models](docs/models.md) | [GLB and OBJ reader](src/model.rs) |
| [Rigging and animation](docs/animation.md) | [Pennant](examples/animate.rs) |
| [Reflections and materials](docs/reflections.md) | [Material study](examples/reflections.rs) |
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

The full renderer combines adaptive terrain, instanced scenery, distance-based geometry, deferred materials, a small tiled light list, shadow maps, water reflections, temporal filtering, bloom and atmospheric effects. It uses screen-space approximations for some secondary light and reflections. Those disappear or lose information outside the view. The base level stays resident. Geometry pages and scenery cells can use separate streaming budgets. Rendering requires WebGL 2 or desktop OpenGL.

Static GLB and OBJ import, programmatic skeletal clips and a sphere and oriented-box solver are available. The partition module streams static scenery, with limited support for game state. Large-scale network replication and deforming-mesh reprojection remain open work. The measurements describe specific workloads. They do not establish parity with any other engine.
