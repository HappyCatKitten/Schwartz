# Temporal reconstruction

[Drive Slipstream](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Slipstream.html) · [See the car geometry](../examples/slipstream.rs) · [Reference comparison](../benchmarks/Temporal/compare.html)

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

1. Jitter the camera in input pixels using eight positions centred on zero. The display grid remains fixed.
2. Reconstruct the present sample using a 3 × 3 neighbourhood. Track the nearest surface near silhouettes and estimate local colour variance in luminance and chroma.
3. Reproject the point using the previous camera. A moving actor also supplies its previous pose times its inverse current pose. This covers translation, rotation, scaling and shear. The identifier buffer holds a one-byte key into 192 affine transforms in the frame uniform. The original 16-bit actor ID remains available for picking.
4. Sample the previous full-resolution image with a five-fetch cubic approximation. Test its depth against the projected surface and account for nearby foreground coverage. Clip the result to the local colour envelope and lower its weight for mismatches and rapid motion.
5. Present at the display resolution. The optional sharpening filter measures neighbours on this grid.

The transform table adds 9 KiB to the frame uniform when enabled. Instances beyond capacity, singular poses and newly visible actors skip reuse where their pixels are identified. The renderer tracks camera motion on terrain, procedural foliage and water. Animated vertex deformation, particles, specular changes and water ripples can still shimmer or leave short trails. This system does not generate intermediate frames.

## Verification

The [paired browser fixture](../tests/upscale_web.mjs) moves a red object four metres across a blue wall, checks identity and motion encoding, reads the newly exposed and covered regions, tests history invalidation and exercises 100%, 75%, 60%, 50% and 100% in sequence. Both renderers returned the expected actor and motion key with zero mean patch colour error in [this run](../benchmarks/WebGPU/temporal.json). This measurement covers the flat-colour patches, not all edges of the frame.

Build `python3 build.py --compact --modules webgpu,upscale --sdk-only --sdk dist/temporal.mjs`. Serve the repository with `python3 tools/serve.py . --port 8000` and run the following in the browser console.

```js
const {verifyReconstruction} = await import("/tests/upscale_web.mjs");
const sdk = await import("/dist/temporal.mjs");
for (const backend of ["webgpu","webgl2"]) console.table(await verifyReconstruction(sdk, backend));
```

The [Linux benchmark](../benchmarks/Temporal/README.md) compares motion against supersampled reference frames from the Sundial scene. Its timings apply to that workload and hardware. Epic's renderer was outside this comparison.
