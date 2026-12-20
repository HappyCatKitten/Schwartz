# Dyson Sphere

[Watch at 60 fps](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere) · [Run the real-time short](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) · [Compare both Schwartz cuts](https://happycatkitten.github.io/Schwartz/extras/dyson-compare.html) · [Open the standalone HTML](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html)

[![The sun emerging over a city-lit moon in Schwartz](../../docs/media/dyson-sphere.webp)](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere)

In the real-time version, **M** enables sound, **Space** pauses, **←** and **→** change shots and **F** toggles fullscreen. Press **Q** or tap **Ultra** to cycle through Ultra, High, Native and Fast. Tap the image to reveal the controls. Reduced motion starts paused.

The [camera](film.js) moves through eight four-second shots. Focus shifts from the nearest antennae to five ships crossing the photosphere. The camera then follows the power conduits, catches the convoy from behind and moves in on a solar prominence. The last close-up shows the receiver spinning up before the camera pulls back to reveal the array. [The score](sound.js) is synthesized in stereo at 48 kHz from the same clock, including the mechanical pulses and the ignition cue. Playback and recording use the same samples. The standalone HTML needs no network access.

## An eclipse in real time

The optional `satellite` module adds one spherical ocean world to the `stellar` pass. Set its position and radius in the same world units as the star. The camera, star and moon determine the eclipse geometry. The lighting pass intersects the view ray with the surface and uses the same distance in the temporal resolve. Geometry in front remains visible. The optional cinematic lens samples the light at the tangent on the lunar horizon.

```js
engine.setStellar({center:[0,0,0], radius:39});
engine.setSatellite({center:[-48.8,92.67,160.91], radius:13});
// Remove just the moon with engine.setSatellite(null).
```

Eight samples through the cloud layer give the rotating storm depth and let the clouds shade each other. Thin streaks of high cloud catch the light above the storm. Both layers cast shadows on ocean and land. The night side shows coastal lights through breaks in the clouds. A thin blue layer gives way to amber scattering near the sun. This model is for exterior views. It does not cast shadows onto the surrounding station.

## Inside the array

[![Counter-rotating receiver with a copper induction ring in Schwartz](../../docs/media/dyson-receiver.webp)](https://happycatkitten.github.io/Schwartz/#watch/dyson-sphere)

The [Rust level builder](../dyson.rs) constructs a cutaway model in one coordinate system. Distances are compressed for the camera. The arrangement is a cinematic study of a fictional machine. Its scale, orbits and energy output are artistic choices.

- Each of six rings has 48 [collector bays](spans.rs). The two nearest the camera have full wiring, converter boxes and support ribs. The other bays reuse three district layouts with staggered towers, lit windows and articulated solar panels. Ring widths vary independently of the docking pitch.
- [Receiver 07](receiver.rs) has a stationary housing, a rotor and a second ring that turns in the opposite direction. A mesh test checks the bearing clearances across every angle.
- Two streams of [solar sails](swarm.rs) put 181 small silhouettes between the trusses and the distant disk. They share a rigid mesh that turns slowly about the star.
- A [segmented power bus](circuit.rs) on the transit rails carries the last shot's ignition wave. Each end of a luminous strip stores the arrival time in seconds. One draw covers all six rings.
- An [open lattice](lattice.rs) sits between the innermost collectors and the star. The struts follow a subdivided octahedron.
- Each [service ship](tender.rs) has two representations. The close formation uses one detailed lead ship and four lower-detail escorts. All five use full geometry as they pass in front of the star.

![Work ships flying above the collector bays in Schwartz](../../docs/media/dyson-convoy.webp)

## Lighting the hardware

Four rectangular emitters cast shadows on the machinery. At [the receiver](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html?shot=2) a blue service strip reflects in the turbine blades while low amber light catches the copper tubes. The fourth lamp lights the convoy as it passes under a gantry. Two short-range lights behind the lead ship illuminate the exhaust shields.

The [level builder](occlusion.rs) estimates how much nearby metal blocks light at each vertex. It bakes the shading and a subtle colour tint into each moving assembly separately. This keeps the shadow under a lip attached as a blade rotates. The bake does not model changing occlusion between separate assemblies. It adds about 584 kB to the packed level without another rendering pass.

At ignition two moving lights follow the power wave in opposite directions on each ring. They use the same start angle and travel time as the emissive strips. When temporal upscaling is enabled, changing an emitter's colour or power preserves history elsewhere in the image. Changing a mesh material or cutting the camera still resets it.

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

[The lighting shader](../../shaders/stellar.glsl) intersects camera rays with the photosphere, warps the boundaries of moving convection cells on its surface and models darker active regions and braided loops of the corona. Opaque depth clips the plasma so a nearby wing silhouettes against the star while a distant ring passes behind it. The model approximates illumination from a finite disk. The first ring uses local directional shadow maps. Distant illumination, reflections and shadows are approximate.

[Surface finishes](../../shaders/solar_cells.glsl) include ceramic (style 1), metal (2), indicator (3), rubber (5), copper (10), polished metal (11), photovoltaic cells (12), painted metal (13), power emitter (14), optics (15) and a timed power bus (16). A panel's UV square spans 12 × 16 cells. The shader averages conductor widths over a pixel footprint to limit shimmer. Close to the camera, scratches and brush marks change the roughness and normal of the surface. Recessed fasteners and seams appear on broad painted and ceramic panels. Copper develops an oxide tint. These details fade as the pixel footprint grows.

## Checking shimmer in motion

[![Schwartz final pullback with the illuminated rails and crescent moon](../../docs/media/dyson-array.webp)](https://happycatkitten.github.io/Schwartz/extras/dyson-sphere.html?shot=8)

Append `?shot=8` to the live HTML to open on the pullback. The other seven shots use the same numbering. [Watch the previous and current renders at half speed](https://happycatkitten.github.io/Schwartz/extras/dyson-motion.mp4) or [compare six pairs of frames](https://happycatkitten.github.io/Schwartz/extras/dyson-compare.html).

At long range a narrow rail can occupy only a fraction of a pixel. [Ultra](../../docs/upscale.md#supersampling-for-fine-detail) shades up to four locations per output pixel. The shader broadens specular reflections where the surface normal varies rapidly. At 150% and above, fixed sample positions keep the lens from jumping between a foreground strut and the distant sun. The temporal filter still follows moving objects and discards history at each cut.

The default Ultra mode shades up to 200% of each output dimension, High up to 150%, Native 100% and Fast 75%. To limit memory use, the live player reduces supersampling above 7.2 million shaded pixels, or 3.3 million on devices with a coarse pointer. For a lower GPU load, press **Q** or open the HTML with `?quality=native` or `?quality=fast`.

[![Schwartz previous release and Schwartz Ultra, matching crops of the backlit receiver bank at 28.30 seconds](../../docs/media/dyson-sampling.webp)](https://happycatkitten.github.io/Schwartz/extras/dyson-compare.html)

[The stability test](../../tests/dyson_stability.mjs) measures an uncompressed central crop of the pullback, using 16 successive three-frame windows after warmup. A spike means the centre frame is more than 48 luma levels brighter than **both** neighbours on a 0–255 scale. This motion test includes true movement across pixels. The held-camera test isolates variation while the simulation clock is fixed.

| Backend on AMD RDNA 2 | Resolution | Held, previous → current | Moving at 60 steps/s, previous → current |
| --- | --- | ---: | ---: |
| WebGPU | 1280 × 600 | 35 → 0 | 709 → 85 |
| WebGL 2 | 1280 × 600 | 32 → 0 | 693 → 74 |
| WebGPU | 1920 × 900 | 41 → 0 | 802 → 492 |
| WebGL 2 | 1920 × 900 | 38 → 0 | 761 → 480 |

Values are spikes per million sampled pixels, rounded. The reference is the [previously published HTML](https://github.com/HappyCatKitten/Schwartz/blob/210235e49a0276d9ac8d5fe13b572b5a57f851fe/extras/dyson-sphere.html) at its default 75% scale. Ultra used 200% here, about 7.1 times as many shaded pixels per frame. The moving WebGPU crop’s mean absolute horizontal luma gradient rose from 5.39 to 6.41 at 1280 × 600. This measures edge contrast and can also respond to colour grading. The comparison clip is compressed separately.

Append `--tour` to sample all eight shots. At 1280 × 600 both backends recorded zero above-threshold spikes in all eight held views. In motion, some shots show more peaks as bright objects cross pixels. The WebGPU convoy shot rose from 4,231 to 4,938 per million. The `isolatedPerMillion` field excludes peaks with a similarly bright neighbour within two pixels in either adjacent frame. For Ultra this leaves 0.74 per million in the convoy shot. The spinning blades can travel much farther in one frame, so neither count reliably separates real motion from aliasing there.

## Engine exhaust

The optional `plumes` module enables `stellar` and `spotlights`. While the star is active, each spotlight with a cone cosine of at least 0.98 (half-angle up to about 11.5°) emits a luminous jet along local −Z. The light range sets its length scale. The cone angle controls its width. The engine clips the light to the visible segment between the nozzle, the nearest solid surface and the photosphere.

Each ship carries two spotlights. The [flight rig](film.js) transforms their positions with the hull as it banks. The shaders integrate a compact white core, a cooler hollow sheath and a diffuse blue wake. The cinematic lens uses the resolved highlights for horizontal streaks and glare. The solar sails, hardware and ships all use scene geometry.

## Rebuild

From the repository root, with Rust, the `wasm32-unknown-unknown` target and Python 3.11+ installed, run

```sh
mkdir -p dist/dyson
cargo run --release --example dyson --features levels -- dist/dyson/array.scw
python3 build.py --compact --modules webgpu,satellite,plumes,rect_lights,cinematic,reflections,indirect,supersample,exposure \
  --level dist/dyson/array.scw --sdk-only --sdk dist/dyson/scene.mjs
python3 examples/dyson/pack.py dist/dyson/scene.mjs 'dist/dyson/Dyson Sphere.html'
```

For the optional recording, install Node 22+, Chromium and FFmpeg with libx264. The stills script also needs Playwright. Set `CHROME_BIN` if needed. The recorder requires a new output file. It requests 1,920 frames at fixed simulation intervals, independent of device speed.

```sh
node examples/dyson/stills.mjs 'dist/dyson/Dyson Sphere.html' dist/dyson
node examples/showcase/record.mjs 'dist/dyson/Dyson Sphere.html' 'dist/dyson/Dyson Sphere.mp4' 2560 60
```

The [stills script](stills.mjs) writes a 2560 × 1200 PNG for each shot and an off-centre `Cover.png` for the gallery. On Linux with a compatible Vulkan driver, `SCHWARTZ_VULKAN=1` selects Vulkan for these captures. Set `SCHWARTZ_WEBGPU=1` for WebGPU recording.

To generate the labelled motion clip, run `node examples/dyson/motion.mjs ../Previous/Dyson\ Sphere.html ../Current/Dyson\ Sphere.html ../Current/Motion.mp4` with WebGPU and FFmpeg's drawtext filter available. The clip shows the moon, receiver, convoy and pullback at half speed. The comparison page links this clip when it exists. To measure a previous build, append `--baseline` to the stability test command.

To compare two sets of matching stills, run `python3 examples/dyson/compare.py ../Previous ../Current ../Current/Compare.html`. The gallery adds a **Before & after** link when it finds this file in the Dyson Sphere folder.

Open the HTML with `?capture` to control the timeline. Use `film.seek(16.15)`, `film.draw(0)` and `film.e.canvas.toDataURL()` in one JavaScript turn to capture a still. The [gallery build guide](../showcase/REBUILD.md) describes the poster and thumbnail files.

### Record the showcase film

The [WebGPU recorder](master.mjs) renders a 2560 × 1200 master at 60 fps. It warms up temporal history at each cut and averages two samples over a 180° shutter (half a frame). The fast receiver spin uses four samples over 270°. The recorder counts from zero, so that shot is index 6.

Run this in Bash with WebGPU and `ffprobe` available. You can resume an interrupted render by rerunning the loop. Use a fresh output directory after changing the scene or capture settings.

```bash
set -eu
X=dist/dyson/master
NEW='dist/dyson/Dyson Sphere.html'
mkdir -p "$X/reels"
export SCHWARTZ_VULKAN=1  # Linux with a compatible Vulkan driver
for k in 0 1 2 3 4 5 7 6; do
  f="$X/reels/$k.mp4"
  [ ! -e "$f" ] || continue
  samples=2
  shutter=180
  if [ "$k" = 6 ]; then
    samples=4
    shutter=270
  fi
  node examples/dyson/master.mjs "$NEW" "$f" --width 2560 --fps 60 --temporal \
    --samples "$samples" --shutter "$shutter" --start-shot "$k" --shots 1 --crf 15
done
node examples/dyson/master.mjs --join "$X/Dyson Sphere.mp4" "$X"/reels/{0..7}.mp4
```

`--join` copies all 1,920 video frames in shot order and encodes the complete 32-second stereo score once at 48 kHz. This avoids audio gaps at cuts. The showcase streams a 1920 × 900 copy made from the master.

```bash
mkdir -p "$X/web/films"
ffmpeg -v error -threads 3 -i "$X/Dyson Sphere.mp4" -filter_threads 2 \
  -vf "scale=1920:-2:flags=lanczos" -c:v libx264 -preset medium -threads 5 -crf 17 \
  -profile:v high -maxrate 8920k -bufsize 13380k -g 120 -c:a aac -b:a 192k \
  -movflags +faststart "$X/web/films/dyson-sphere.mp4"
```

## Checks

```sh
cargo test --features levels --example dyson
cargo test --features satellite,plumes,rect_lights,cinematic,supersample,exposure --lib
node tests/dyson_sound.mjs
# With Playwright and a Chromium browser installed
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware
node tests/dyson_examples.mjs 'dist/dyson/Dyson Sphere.html' --hardware --webgpu
node tests/dyson_stability.mjs 'dist/dyson/Dyson Sphere.html' webgpu 1280
node tests/dyson_stability.mjs 'dist/dyson/Dyson Sphere.html' webgl2 1280
```

Omit `--hardware` to test with SwiftShader. The browser check visits all eight camera cuts, tests the live controls, checks thruster alignment, rail timing and temporal history, measures the light from the exhaust and receiver, and rejects unexpected network traffic.

The [WebGPU and WebGL 2 comparison](../../benchmarks/WebGPU/README.md#dyson-sphere) documents the earlier tour and the commands for comparing moving and stationary frames at two display sizes.
