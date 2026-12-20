# Temporal reconstruction

[Drive Slipstream](https://happycatkitten.github.io/Schwartz/#demo/slipstream) · [See the car geometry](../examples/slipstream/razor.rs) · [Reference comparison](../benchmarks/Temporal/compare.html)

**Temporal** reuses the previous display image. **Spatial** filters the current frame alone. **Full res** renders the scene at the output size with temporal anti-aliasing. Set the speed to 18 km/h for a slow inspection. Switch to **Spokes** with the arrow buttons to look at the wheel, then use **Chase** to see how quickly the railing and road move. Press **H** for an unobstructed view.

## Add it to a game

Choose `upscale` to enable the reconstruction shader, rigid-motion history, the scale control and its statistics. It implies `taa` and `renderer`. With `taa` alone the smaller single-resolution renderer stays in place. The camera, low-resolution effects and final display have distinct roles. `resolution` sets the output size of the canvas, then `setRenderScale` sets the 3D shading resolution as an integer percentage of that output.

```js
const engine = await createEngine(canvas)
engine.resize()
engine.setRenderScale(75)
engine.taa = true
engine.draw(1 / 60)
const {width, height, outputWidth, outputHeight, motion} = engine.lightingStats()
```

The default is 75%. Both axes round to the nearest even size with a 16-pixel minimum. At 1280 × 720, a frame at 75% shades 960 × 540 main-view pixels. That is 56.25% of the pixel count. Two HDR histories remain at 1280 × 720. At eight bytes per texel the pair uses about 14.06 MiB, even at 50% scale. Geometry, shadows, simulation and presentation have separate costs.

For Rust use `engine.renderer.set_scale(75)` and `engine.options.taa = true`. The native player accepts `--scale 50` through `--scale 100`. A screen resize, scale change, scene load, quality change, large camera discontinuity or re-enabling temporal accumulation drops stale history. Set `engine.reset = true` in the browser or `engine.renderer.reset = true` in Rust when a scripted cut happens below the automatic thresholds.

## Supersampling for fine detail

Add `supersample` when thin geometry or bright metal shimmers in motion. It includes `upscale` and `taa`. The default stays at 75% until you request a higher scale.

```sh
python3 build.py --compact --modules webgpu,supersample --sdk-only --sdk dist/detail.mjs
```

```js
import {createEngine} from "./dist/detail.mjs"

const engine = await createEngine(canvas)
engine.resize()
engine.setSupersampling(150)
engine.draw(1 / 60)
const {scale, width, height, outputWidth, outputHeight} = engine.lightingStats()
console.table([{scale, width, height, outputWidth, outputHeight}])
```

In the browser, `setSupersampling` accepts integer percentages from 100 through 200. Use `setRenderScale` for 50 through 100. Both control the same setting and reject out-of-range or fractional values with a `RangeError`. In Rust, enabling `supersample` raises the upper limit of `engine.renderer.set_scale` to 200. The native player's `--scale` option still stops at 100.

| Scale | Shading grid for 1920 × 900 output | Main-view pixel count vs. native | Camera jitter with TAA |
| ---: | ---: | ---: | ---: |
| 100% | 1920 × 900 | 1× | Full |
| 125% | 2400 × 1126 | ≈1.56× | Half |
| 150% | 2880 × 1350 | 2.25× | Off |
| 200% | 3840 × 1800 | 4× | Off |

Above native resolution, WebGL 2 and WebGPU combine a 4 × 4 neighbourhood with Gaussian weights measured in display pixels. At 200%, each output pixel covers four shaded positions, and the filter also samples neighbouring pixels. Jitter fades linearly between 100% and 150% of the output width. The fixed grid keeps lens depth steadier on thin edges. Temporal reprojection continues while `engine.taa` is enabled. Set it to `false` for a purely spatial resolve.

### Budgeting the shading grid

The main colour and geometry buffers grow with the pixel count. Both history buffers stay at output resolution. Bloom targets stop growing at one quarter of each output dimension. The renderer reduces the scale on both axes together to keep the longest side within 8192 pixels. After drawing, check `lightingStats().width` and `height` for the actual grid. The `scale` field reports the request.

[Dyson Sphere](../examples/dyson/film.js) adds its own pixel budget. Press **Q** to cycle through Ultra (200%), High (150%), Native (100%) and Fast (75%). The demo limits supersampling to about 7.2 million shaded pixels, or 3.3 million for live playback with a coarse pointer. It rounds the allowed scale down in 10-point steps, keeping at least native resolution unless you choose Fast. At 1920 × 900, Ultra reaches 200% on the larger budget and 130% on the smaller one. Hover over the quality control to check the selected scale.

## Rebuild Slipstream

Run in the engine folder. The Rust example cooks a shared curved bridge span, a mountain basin and a seven-part vehicle. The standalone HTML drives the car and spins each wheel according to its track radius. The native command captures the starting camera.

```sh
mkdir -p dist/circuit
cargo run --release --example slipstream --features levels -- dist/circuit/race.scw
python3 build.py --compact --modules finishes,shadow_pages,indirect,upscale,bloom,skies,reflections,water \
    --level dist/circuit/race.scw --sdk dist/circuit/game.mjs --out dist/circuit/viewer.html \
    --native dist/circuit/game
python3 examples/lab/pack.py temporal dist/circuit/game.mjs dist/circuit/Slipstream.html
dist/circuit/game --headless --quality 2 --scale 75 --size 1440x900 --frames 45 --capture dist/circuit/frame.ppm
```

## What the shader does

1. Both `taa` and `upscale` use a fixed display grid. Each 16-frame cycle places one jitter sample in every cell of a 4 × 4 input grid and in every sixteenth of each axis. A cut resets the cycle, starting near the pixel centre and building history over eight frames.
2. Reconstruct the present sample using a 3 × 3 neighbourhood. Track the nearest surface, detect overlapping layers and estimate local colour variance in luminance and chroma. The filter broadens in motion to reduce high-frequency aliasing.
3. Reproject the point using the previous camera. With `upscale` a moving actor also supplies its previous pose times its inverse current pose. This covers translation, rotation, scaling and shear. The identifier buffer holds a one-byte key into 192 affine transforms in the frame uniform. The original 16-bit actor ID remains available for picking.
4. Read the history pixel directly when stationary. In motion, use five taps to approximate a cubic filter, with depth from the central footprint. Clip the result to local colour bounds. For thin edges that momentarily vanish, test four more neighbours on the same surface. Reject history on uncovered background behind a moving silhouette.
5. Present at the display resolution. The optional sharpening filter measures neighbours on this grid.

The transform table adds 9 KiB to the frame uniform when enabled. Instances beyond capacity, singular poses and newly visible actors skip reuse where their pixels are identified. The renderer tracks camera motion on terrain, procedural foliage and water. Animated vertex deformation, particles, specular changes and water ripples can still shimmer or leave short trails. This system does not generate intermediate frames.

## Verification

The [motion comparison](https://happycatkitten.github.io/Schwartz/#upgrades/7) records the previous and current shaders at 60 samples per second. It holds each view for 80 frames, then pans and returns. **Play** starts both views from a single video decoder. You can pause, drag the divider or switch sides. Each source is a 320 × 180 crop of a 768 × 432 display. On the rooftop, geometry is rendered at 514 × 290. The flowers use the full 768 × 432. Auto exposure and aperture blur are off, and the simulation clock is frozen. Playback speed does not measure real-time rendering speed.

For a reproducible synthetic check, run `node tests/temporal_host.mjs --hardware` with the [browser environment](../tests/showcase/README.md). Add `--webgpu` to test WGSL and `--taa` to test the single-resolution path. The fixture measures narrow bars, slanted edges, moving actors and illumination changes in the HDR buffers.

To re-record the gallery comparison, serve the two gallery builds on local ports and run the [capture tool](../examples/showcase/temporal.mjs). Both servers must include the complete scene chunks. Use the same device for both builds.

```sh
node examples/showcase/temporal.mjs http://localhost:8000/ http://localhost:8001/ ./Upgrades
```

### Measurements on imported scenes

These six-view averages compare the [preceding build](https://github.com/HappyCatKitten/Schwartz/commit/ab545ea) with the 16-phase resolve. Tests ran in WebGL 2 on AMD Radeon integrated graphics. The camera samples were Lower Sector at 1.6 and 9.6 seconds in daylight and rain, plus Namaqualand at 1.6 and 17.6 seconds. Each view was rendered at 768 × 432 with 32 warm-up frames, 16 stationary frames and 16 moving frames.

| Render scale | Stationary RMS before | Stationary RMS after | Moving RMS error change |
| --- | ---: | ---: | ---: |
| 100% | 3.14 | 1.14 | −2.4% |
| 67% | 3.83 | 1.49 | +1.6% |
| 50% | 4.82 | 1.92 | +1.7% |

Stationary RMS measures changes in display luma between consecutive frames, in levels out of 255. Moving RMS compares each frame to an independently rendered reference at three times the width and height, averaged down to the display grid. Lower is better in both tests. At the two lower scales the still view is steadier, but the error during movement increases slightly. This comparison covers a particular set of cameras and one GPU.

The [paired browser fixture](../tests/upscale_web.mjs) moves a red object four metres across a blue wall, checks identity and motion encoding, reads the newly exposed and covered regions, tests history invalidation and exercises 100%, 75%, 60%, 50% and 100% in sequence. Both renderers returned the expected actor and motion key with zero mean patch colour error in [this run](../benchmarks/WebGPU/temporal.json). This measurement covers the flat-colour patches, not all edges of the frame.

Build `python3 build.py --compact --modules webgpu,upscale --sdk-only --sdk dist/temporal.mjs`. Serve the repository with `python3 tools/serve.py . --port 8000` and run the following in the browser console.

```js
const {verifyReconstruction} = await import("/tests/upscale_web.mjs");
const sdk = await import("/dist/temporal.mjs");
for (const backend of ["webgpu","webgl2"]) console.table(await verifyReconstruction(sdk, backend));
```

The [Linux benchmark](../benchmarks/Temporal/README.md) compares motion against supersampled reference frames from the Sundial scene. Its timings apply to that workload and hardware. Epic's renderer was outside this comparison.
