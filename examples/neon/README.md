# Neon Run

[Watch at 60 fps](https://happycatkitten.github.io/Schwartz/#watch/neon-run) · [Run the real-time short](https://happycatkitten.github.io/Schwartz/#run/neon-run) · [Offline HTML](https://happycatkitten.github.io/Schwartz/extras/neon-run.html)

![Neon Run captured in the browser](../../docs/media/neon-run.png)

Open the HTML in a browser with WebGPU or WebGL 2. Choose a renderer in the gallery or add `?backend=webgpu` or `?backend=webgl2` to the standalone URL. Auto mode prefers a hardware WebGPU adapter and falls back to WebGL 2. The camera follows the car through eight four-second shots and keeps cycling. Move the pointer or tap to reveal controls. Press **M** for the original synthesizer score and engine audio, **Space** to pause, **F** for fullscreen and the arrow keys to cut between shots. Reduced motion starts paused.

Every frame in the HTML is rendered locally. The car, rail cars and streets come from the [Nightshift circuit](../../docs/nightshift.md). The [film](film.js) changes the camera, vehicle speed, paint, focus and weather. It adds [soft spray from both rear tyres](spray.js) and an optional [Web Audio score](sound.js). There are no external files or network requests during playback.

The optional `cinematic` feature uses the existing camera and rigid-body history for motion blur. The [display shader](../../shaders/present.frag) combines the shutter interval and a depth-aware aperture with 20 samples per affected pixel. Bloom adds horizontal glare. Cuts drop motion history and changes in lens focus preserve it. Curved motion, transparent surfaces and fast disocclusions are approximated.

The [Razor](../slipstream/razor.rs) is a procedural coupe. The bonnet carries a single wedge over the tyres. The [wheels](../slipstream/razor/wheels.rs) rotate around fixed brake calipers. The [nose](../slipstream/razor/nose.rs) has individual projectors, and three rows of lamps wrap around the [tail](../slipstream/razor/tail.rs) above the quad exhausts.

The [level cooker](level.rs) keeps the actor order and replaces the body and shared wheel meshes with two [virtual geometry archives](../../docs/virtual_geometry.md). Their 78 pages describe 66,236 body triangles and 25,720 triangles per wheel at full resolution. The browser requests the finest available level. Environment geometry uses conventional instancing. This example uses original Schwartz assets and rendering code.

## Rebuild

From the repository root, with Rust, the `wasm32-unknown-unknown` target and Python installed, run

```sh
mkdir -p dist/neon
cargo run --release --example slipstream --features levels -- dist/night.scw --night
cargo run --release --example neon --features clusters,levels -- dist/night.scw dist/neon
python3 build.py --compact \
  --modules webgpu,finishes,weather,indirect,cinematic,reflections,contact_shadows,probes,coatings,spotlights \
  --level dist/neon/night.scw --virtual 0=dist/neon/slot0.scmesh \
  --virtual 3=dist/neon/slot3.scmesh --sdk-only --sdk dist/neon/film.mjs
python3 examples/neon/pack.py dist/neon/film.mjs dist/Neon-Run.html
```

For a 32-second film with 1,920 unique time steps, install Node 22+, Chromium and FFmpeg with libx264. Choose a new output file. Set `CHROME_BIN` if Chromium has another executable name.

```sh
node examples/showcase/record.mjs dist/Neon-Run.html dist/Neon-Run.mp4 2640 60
```

The recorder renders the same audio graph offline at 48 kHz. A loopback socket passes one RGBA frame at a time to the encoder. Fixed simulation time keeps the camera and score synchronized even when rendering takes longer than playback.

In capture mode, `film.seek(seconds)` replays the car and tyre spray at 60 Hz to the requested point in the loop. It restarts weather and clears temporal history. Allow the renderer to settle with `film.draw(0)` before comparing stills. To reproduce the complete rain and motion history of the film, start at the beginning and advance in fixed time steps.

For manual capture open `Neon-Run.html?capture`. In the console call `film.draw(1/60)` and `film.e.canvas.toDataURL()` in the same JavaScript turn to read the next frame. Use `film.e.geometryStats()` and `film.e.lightingStats()` to inspect geometry and motion. The recorded frame rate does not measure device performance.

To check the three packed games, place `Neon Run.html`, `Nightshift.html` and `Slipstream.html` in the same directory. With Playwright installed, run `node tests/neon_examples.mjs <directory> --hardware`. This checks each cut, stream residency, stereo samples, drive and gate controls and the temporal comparison.
