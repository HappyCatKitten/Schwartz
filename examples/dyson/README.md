# Dyson Sphere

[Watch at 60 fps](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere) · [Run the real-time short](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) · [Compare both Schwartz cuts](https://happycatkitten.github.io/Schwartz/extras/dyson-compare.html) · [Open the standalone HTML](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html)

[![Six orbital rings enclosing a star in Schwartz](../../docs/media/dyson-sphere.webp)](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere)

In the real-time version, **M** enables sound, **Space** pauses, **←** and **→** change shots and **F** toggles fullscreen. Tap the image to reveal the controls. Reduced motion starts paused.

The [camera](film.js) moves through eight four-second shots. Focus shifts from the nearest antennae to five ships crossing the photosphere. The camera then follows the power conduits, catches the convoy from behind and moves in on a solar prominence. The last close-up shows the receiver spinning up before the camera pulls back to reveal the array. [The score](sound.js) is synthesized in stereo at 48 kHz from the same clock, including the mechanical pulses and the ignition cue. Playback and recording use the same samples. The standalone HTML needs no network access.

## Inside the array

[![Counter-rotating receiver with a copper induction ring in Schwartz](../../docs/media/dyson-receiver.webp)](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere)

The [Rust level builder](../dyson.rs) constructs a cutaway model in one coordinate system. Distances are compressed for the camera. The arrangement is a cinematic study of a fictional machine. Its scale, orbits and energy output are artistic choices.

- Each of six rings has 48 [collector bays](spans.rs). The two nearest the camera have full wiring, converter boxes and support ribs. The other bays reuse three district layouts with staggered towers, lit windows and articulated solar panels. Ring widths vary independently of the docking pitch.
- [Receiver 07](receiver.rs) has a stationary housing, a rotor and a second ring that turns in the opposite direction. A mesh test checks the bearing clearances across every angle.
- Two streams of [solar sails](swarm.rs) put 181 small silhouettes between the trusses and the distant disk. They share a rigid mesh that turns slowly about the star.
- An [open lattice](lattice.rs) sits between the innermost collectors and the star. The struts follow a subdivided octahedron.
- Each [service ship](tender.rs) has two representations. The close formation uses one detailed lead ship and four lower-detail escorts. All five use full geometry as they pass in front of the star.

![Work ships flying above the collector bays in Schwartz](../../docs/media/dyson-convoy.webp)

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

![A magnetic loop rises through the corona beside the inner truss in Schwartz](../../docs/media/dyson-prominence.webp)

[The lighting shader](../../shaders/stellar.glsl) intersects camera rays with the photosphere, shades a moving noise field on its surface and models the convection cells, darker active regions and braided loops of the corona. Opaque depth clips the plasma so a nearby wing silhouettes against the star while a distant ring passes behind it. The model approximates illumination from a finite disk. The first ring uses local directional shadow maps. Distant illumination, reflections and shadows are approximate.

[Surface finishes](../../shaders/solar_cells.glsl) include ceramic (style 1), metal (2), indicator (3), rubber (5), copper (10), polished metal (11), photovoltaic cells (12), painted metal (13), power emitter (14) and optics (15). A panel's UV square spans 12 × 16 cells. The shader averages conductor widths over a pixel footprint to limit shimmer.

## Engine exhaust

The optional `plumes` module enables `stellar` and `spotlights`. While the star is active, each spotlight with a cone cosine of at least 0.98 (half-angle up to about 11.5°) emits a luminous jet along local −Z. The light range sets its length scale. The cone angle controls its width. The engine clips the light to the visible segment between the nozzle, the nearest solid surface and the photosphere.

Each ship carries two spotlights. The [flight rig](film.js) transforms their positions with the hull as it banks. The shaders integrate two density profiles for a compact white core and a diffuse blue wake. The cinematic lens uses the resolved highlights for horizontal streaks and glare. The solar sails, hardware and ships all use scene geometry.

## Rebuild

From the repository root, with Rust, the `wasm32-unknown-unknown` target and Python 3.11+ installed, run

```sh
mkdir -p dist/dyson
cargo run --release --example dyson --features levels -- dist/dyson/array.scw
python3 build.py --compact --modules webgpu,plumes,shadows,cinematic,reflections,indirect \
  --level dist/dyson/array.scw --sdk-only --sdk dist/dyson/scene.mjs
python3 examples/dyson/pack.py dist/dyson/scene.mjs 'dist/dyson/Dyson Sphere.html'
```

For the optional recording, install Node 22+, Chromium and FFmpeg with libx264. The stills script also needs Playwright. Set `CHROME_BIN` if needed. The recorder requires a new output file. It requests 1,920 frames at fixed simulation intervals, independent of device speed.

```sh
node examples/dyson/stills.mjs 'dist/dyson/Dyson Sphere.html' dist/dyson
node examples/showcase/record.mjs 'dist/dyson/Dyson Sphere.html' 'dist/dyson/Dyson Sphere.mp4' 2560 60
```

The [stills script](stills.mjs) writes a 2560 × 1200 PNG for each shot and an off-centre `Cover.png` for the gallery. On Linux with a compatible Vulkan driver, `SCHWARTZ_VULKAN=1` selects Vulkan for these captures. Set `SCHWARTZ_WEBGPU=1` for WebGPU recording.

To compare two sets of matching stills, run `python3 examples/dyson/compare.py ../Previous ../Current ../Current/Compare.html`. The gallery adds a **Before & after** link when it finds this file in the Dyson Sphere folder.

Open the HTML with `?capture` to control the timeline. Use `film.seek(16.15)`, `film.draw(0)` and `film.e.canvas.toDataURL()` in one JavaScript turn to capture a still. The [gallery build guide](../showcase/REBUILD.md) describes the poster and thumbnail files.

## Checks

```sh
cargo test --features levels --example dyson
cargo test --features plumes --lib
node tests/dyson_sound.mjs
# With Playwright and a Chromium browser installed
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware --webgpu
```

Omit `--hardware` to test with SwiftShader. The browser check visits all eight camera cuts, tests the live controls, checks thruster alignment and the orbiting sails, measures the light from the exhaust and receiver, and rejects unexpected network traffic.

The [WebGPU and WebGL 2 comparison](../../benchmarks/WebGPU/README.md#dyson-sphere) documents the earlier tour and the commands for comparing moving and stationary frames at two display sizes.
