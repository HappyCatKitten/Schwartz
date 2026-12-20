# Dyson Sphere

[Watch at 60 fps](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere) · [Run the real-time short](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) · [Open the standalone HTML](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html)

[![Six orbital rings enclosing a star](../../docs/media/dyson-sphere.webp)](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere)

In the real-time version, **M** enables sound, **Space** pauses, **←** and **→** change shots and **F** toggles fullscreen. Tap the image to reveal the controls. Reduced motion starts paused.

Every four seconds the [camera](film.js) cuts to a new view. Watch the five service ships transit the star, then fly behind them. The last close-up shows the receiver spinning up. [The score](sound.js) is synthesized in stereo at 48 kHz from the same clock, including the mechanical pulses and the ignition cue. Playback and recording use the same samples. The standalone HTML needs no network access.

## Inside the array

[![Counter-rotating receiver with a copper induction ring](../../docs/media/dyson-receiver.webp)](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere)

The [Rust level builder](../dyson.rs) constructs a cutaway model in one coordinate system. Distances are compressed for the camera. The arrangement is a cinematic study of a fictional machine. Its scale, orbits and energy output are artistic choices.

- Each of six rings has 48 [collector bays](spans.rs). The two nearest the camera have full wiring, converter boxes and support ribs. Other bays instance simpler models in three layouts.
- [Receiver 07](receiver.rs) has a stationary housing, a rotor and a second ring that turns in the opposite direction. A mesh test checks the bearing clearances across every angle.
- An [open lattice](lattice.rs) sits between the innermost collectors and the star. The struts follow a subdivided octahedron.
- Each [service ship](tender.rs) has two representations. The close formation uses one detailed lead ship and four lower-detail escorts. All five use full geometry as they pass in front of the star.

![Work ships flying above the collector bays](../../docs/media/dyson-convoy.webp)

## The stellar module

`stellar` is optional. It adds a world-space light and sky to both the WebGL 2 and WebGPU renderers. Builds without the module leave its shaders, uniforms and SDK method out. A dual build tries a hardware WebGPU adapter on a secure origin and keeps WebGL 2 available. Use `?backend=webgl2` or `?backend=webgpu` to require a specific backend while testing.

```js
engine.setStellar({
    center: [0, 0, 0], radius: 39,
    brightness: 1, corona: 1.62, stars: 0.91, activity: 2,
    output: 1, rotation: 0, dust: 0.66
});
// engine.setStellar(null) restores the original environment.
```

The center and radius use world units. `rotation` is in radians. Omit `time` to follow the engine clock, or provide an explicit time in seconds for synchronized playback. `activity` controls eruptions. `output` controls the brightness of power emitters. Moving or resizing the star resets the temporal filter.

[The lighting shader](../../shaders/stellar.glsl) intersects camera rays with the photosphere, shades a moving noise field on its surface and integrates light through the corona. Opaque depth clips the plasma so a nearby wing silhouettes against the star while a distant ring passes behind it. The model approximates illumination from a finite disk. The first ring uses local directional shadow maps. Distant illumination, reflections and shadows are approximate.

[Surface finishes](../../shaders/solar_cells.glsl) include ceramic (style 1), metal (2), indicator (3), rubber (5), copper (10), polished metal (11), photovoltaic cells (12), painted metal (13), power emitter (14) and optics (15). A panel's UV square spans 12 × 16 cells. The shader averages conductor widths over a pixel footprint to limit shimmer.

## Rebuild

From the repository root, with Rust, the `wasm32-unknown-unknown` target and Python 3.11+ installed, run

```sh
mkdir -p dist/dyson
cargo run --release --example dyson --features levels -- dist/dyson/array.scw
python3 build.py --compact --modules webgpu,stellar,shadows,cinematic,reflections,indirect \
  --level dist/dyson/array.scw --sdk-only --sdk dist/dyson/scene.mjs
python3 examples/dyson/pack.py dist/dyson/scene.mjs 'dist/dyson/Dyson Sphere.html'
```

For the optional recording, install Node 22+, Chromium and FFmpeg with libx264. Set `CHROME_BIN` if needed. The recorder requires a new output file. It requests 1,920 frames at fixed simulation intervals, independent of device speed.

```sh
node examples/showcase/record.mjs 'dist/dyson/Dyson Sphere.html' 'dist/dyson/Dyson Sphere.mp4' 2560 60
```

Open the HTML with `?capture` to control the timeline. Use `film.seek(16.15)`, `film.draw(0)` and `film.e.canvas.toDataURL()` in one JavaScript turn to capture a still. The [gallery build guide](../showcase/REBUILD.md) describes the poster and thumbnail files.

## Checks

```sh
cargo test --features levels --example dyson
cargo test --features stellar --lib
node tests/dyson_sound.mjs
# With Playwright and a Chromium browser installed
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware --webgpu
```

Omit `--hardware` to test with SwiftShader. The browser check visits all eight camera cuts, tests the live controls, changes the receiver output and rejects unexpected network traffic.

The [WebGPU and WebGL 2 comparison](../../benchmarks/WebGPU/README.md#dyson-sphere) includes moving and stationary image checks, timings, and commands for both display sizes.
