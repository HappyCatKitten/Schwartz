# Neon Run

[Watch the MP4](https://github.com/HappyCatKitten/Schwartz/releases/download/neon-run/Neon-Run.mp4) · [Download the offline short](https://github.com/HappyCatKitten/Schwartz/releases/download/neon-run/Neon-Run.html) · [Release and video](https://github.com/HappyCatKitten/Schwartz/releases/tag/neon-run)

![Neon Run captured in the browser](../../docs/media/neon-run.png)

Open the HTML in a WebGL 2 browser. The camera follows the car through eight four-second shots and keeps cycling. Move the pointer or tap to reveal controls. Press **M** for the original synthesizer score and engine audio, **Space** to pause, **F** for fullscreen and the arrow keys to cut between shots. Reduced motion starts paused.

Every frame in the HTML is rendered locally. The car, rail cars and streets come from the [Nightshift circuit](../../docs/nightshift.md). The [film](film.js) changes the camera, vehicle speed, paint, focus and weather. It adds [soft spray from both rear tyres](spray.js) and an optional [Web Audio score](sound.js). There are no external files or network requests during playback.

The optional `cinematic` feature uses the existing camera and rigid-body history for motion blur. The [display shader](../../shaders/present.frag) combines the shutter interval and a depth-aware aperture with 20 samples per affected pixel. Bloom adds horizontal glare. Cuts drop motion history and changes in lens focus preserve it. Curved motion, transparent surfaces and fast disocclusions are approximated.

The [level cooker](level.rs) keeps the actor order and replaces the body and shared wheel meshes with two [virtual geometry archives](../../docs/virtual_geometry.md). Their 38 pages describe 43,180 body triangles and 11,120 triangles per wheel at full resolution. The browser requests the finest available level. Environment geometry uses conventional instancing. This example uses original Schwartz assets and rendering code.

## Rebuild

From the repository root, with Rust, the `wasm32-unknown-unknown` target and Python installed, run

```sh
mkdir -p dist/neon
cargo run --release --example slipstream --features levels -- dist/night.scw --night
cargo run --release --example neon --features clusters,levels -- dist/night.scw dist/neon
python3 build.py --compact \
  --modules finishes,weather,indirect,cinematic,reflections,contact_shadows,probes,coatings,spotlights \
  --level dist/neon/night.scw --virtual 0=dist/neon/slot0.scmesh \
  --virtual 3=dist/neon/slot3.scmesh --sdk-only --sdk dist/neon/film.mjs
python3 examples/neon/pack.py dist/neon/film.mjs dist/Neon-Run.html
```

For deterministic frame capture open `Neon-Run.html?capture`. In the console call `film.draw(1/30)` to advance one thirtieth of a second and `film.e.canvas.toDataURL()` in the same JavaScript turn to read that frame. Use `film.e.geometryStats()` and `film.e.lightingStats()` to inspect geometry and motion. The interactive version advances with the browser clock, so a recorded video does not measure device frame rate.
