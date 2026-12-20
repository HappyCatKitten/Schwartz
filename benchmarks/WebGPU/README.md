# Browser rendering checks

Linux x86-64, Brave with Vulkan on AMD RDNA 2. The tests used real hardware adapters for both WebGPU and WebGL 2. Tests that challenge adapter selection separately use controlled failures. Timing results apply to the specified workload on this device.

## Dyson Sphere

The [live tour](https://happycatkitten.github.io/Schwartz/#run/dyson-sphere) offers both renderers in the player bar. These runs used the full 32-second tour package from [178078f](https://github.com/HappyCatKitten/Schwartz/commit/178078f) and sampled all eight camera moves. Both renderers submitted the same geometry. The preferred API depends on the device and workload.

| Tested size | WebGL 2 ms/frame | WebGPU ms/frame | Largest frame mean absolute RGB error, out of 255 |
|---|---:|---:|---:|
| [960 × 450](dyson.json) | 3.30 | 3.15 | 0.39 |
| [1920 × 900](dyson-1920.json) | 7.98 | 8.37 | 0.38 |

Each timing is the mean of the per-shot medians. Each median uses six batches of 16 frames at a fixed 1/60 s simulation interval, alternating API order. The clock starts after a camera seek, 16 warm frames and a GPU wait. One wait at the end of each batch is included. WebGL uses a one-pixel read, WebGPU waits on the queue. These numbers include CPU submission and GPU execution. They omit loading, shader compilation, presentation, audio and full image readback. They measure batch throughput. The browser's refresh rate still limits visible playback.

Each shot also has two separate image comparisons, stationary and moving. The JSON reports their mean absolute and RMS errors and the percentage of pixels with any channel more than 12 levels apart. Most differences occur around bright stars, plasma and fine edges. This check compares Schwartz's two browser renderers.

To reproduce, [pack the demo](../../examples/dyson/README.md) and run with Playwright and a hardware Vulkan adapter.

```sh
node tests/showcase/backends.mjs --site 'dist/dyson/Dyson Sphere.html' --frames 16 --batches 6 --out dist/compare-960
node tests/showcase/backends.mjs --site 'dist/dyson/Dyson Sphere.html' --frames 16 --batches 6 --width 1920 --out dist/compare-1920
```

Add `--png` for paired, full-size captures. For an imported tour, point `--site` at its hosting directory and use `--query 'quality=full'` to select the full material pack. A local HTTP server is started only if given a directory. Set `CHROME_BIN` to select a browser and `SCHWARTZ_PLAYWRIGHT` to supply a Playwright module path.

## Imported tours and Neon Run

These are the same six-batch tests on the [live tours](https://happycatkitten.github.io/Schwartz/), using locally served assets. All 56 paired shots submitted matching triangle counts. The imported scenes use their standard lighting and resident geometry. The Cove streaming selector is covered [separately](../Hierarchy/README.md). Neon Run seeks the same car and tyre spray history before each test.

| Recording and raw results | Size | WebGL 2 ms/frame | WebGPU ms/frame | Change in frame time | Largest frame mean absolute RGB error, out of 255 |
|---|---:|---:|---:|---:|---:|
| [Lower Sector Compact](lower-compact.json) | 960 × 450 | 6.76 | 6.97 | +3.2% | 0.08 |
| [Lower Sector Full](lower-full.json) | 960 × 450 | 8.43 | 9.26 | +9.9% | 0.09 |
| [Namaqualand Compact](nama-compact.json) | 960 × 450 | 5.70 | 5.39 | −5.5% | 0.72 |
| [Namaqualand Full](nama-full.json) | 960 × 450 | 7.66 | 7.06 | −7.8% | 0.85 |
| [Smugglers Cove Compact](cove-compact.json) | 960 × 450 | 7.59 | 7.58 | −0.2% | 0.27 |
| [Smugglers Cove Full](cove-full.json) | 960 × 450 | 9.48 | 8.90 | −6.1% | 0.30 |
| [Neon Run](neon.json) | 960 × 436 | 4.49 | 3.90 | −13.1% | 0.06 |

Negative changes mean fewer milliseconds on WebGPU. The two backends are effectively tied on Cove Compact in this run. Individual shots can differ from their scene average. Small timings fluctuate with device clocks and background load. A low frame-average colour error can also hide larger differences on individual pixels.

To reproduce, [build the imported SDKs with `--webgpu`](../../examples/showcase/REBUILD.md), [pack Neon Run](../../examples/neon/README.md) and run the test for each profile.

```sh
for scene in lower-sector namaqualand smugglers-cove; do
  for quality in compact full; do
    node tests/showcase/backends.mjs --site "dist/site/scenes/$scene" --query "quality=$quality" \
      --width 960 --frames 16 --batches 6 --out "dist/compare-$scene-$quality"
  done
done
node tests/showcase/backends.mjs --site dist/Neon-Run.html --width 960 --frames 16 --batches 6 --out dist/compare-neon
```

## Built-in worlds

The [preset test](../../tests/worlds_webgpu.mjs) compares Relay, Canyon, Range and Aurora at 768 × 432, quality 2. Each scene has five paired views covering default lighting, three diagnostic outputs and a camera move. All 20 pairs matched triangle counts in each build. These checks cover initialization and rendering with the selected modules. Some optional effects also need game-specific input or an explicit switch before they contribute to a frame.

| Build and results | Wasm bytes | Gzip Wasm bytes | Self-contained SDK bytes | Largest frame mean absolute RGB error, out of 255 |
|---|---:|---:|---:|---:|
| [Showcase + WebGPU, 27 modules](presets.json) | 1,025,751 | 516,922 | 5,818,208 | 0.43 |
| [All 64 browser modules at time of test](presets-64.json) | 1,953,865 | 842,732 | 6,593,260 | 0.48 |

Each SDK includes the same 3,750,314 bytes of WebP textures before base64 encoding, plus the game host, shaders and embedded Wasm. The JSON files list the exact build selections. Repeat with the current browser module set using

```sh
node tests/worlds_webgpu.mjs --hardware
node tests/worlds_webgpu.mjs --hardware --all
```

Omit `--hardware` to test software WebGPU at 384 × 216. Test output is JSON on stdout.

## Component tests

* [Highline](results.json) at 640 × 360. Six display modes, 72 moving frames, internal resolution changes, four quality settings and a resize to 517 × 301. Checkpoints matched across the two devices at 12-frame intervals. The lit image differed by a mean 2.57 of 255 per RGB channel in the initial view. 5.65% of pixels had a channel more than 16 apart. The largest single-channel difference was 217. The WebGPU backend filters edges in HDR and the rasterizers can disagree on triangle boundaries. Each diagnostic view stayed under 0.37 mean error.
* [Geometry](geometry.json) at 1024 × 576. Two streamed mesh archives, 60 instances. The WebGPU builds loaded 1,629,460 bytes of geometry data and settled at 158 resident pages. The final 589,824 pixels matched exactly between offline and HTTP. Reducing the cache to its two root pages produced a visibly different, valid coarse frame.
* [Shadow pages](shadow.json) covers 16 paired views, from the first coarse fallback to warm fine shadows, camera motion, a teleport, resizing and static edits. Both renderers resolved 17 full light and dark cycles across a floor patch. [Run the comparison](../../docs/shadow_pages.md#compare-the-browser-backends).
* [GPU-driven geometry](compute.json) verifies the page selections, raster output and moving camera cases with the [indirect draw path](../../docs/gpu_geometry.md). Across [3,456 timed frames](compute-timing.json), the additional compute work cost a median 0.020–0.027 ms per frame on this scene. The direct path remains the default.
* [Local light transport](radiance.json) samples light from a source behind the camera and checks removal and restoration. [Screen lighting](indirect.json) compares HDR colour before and after the [indirect lighting and reflection passes](../../docs/reflections.md).
* [Temporal reconstruction](temporal.json) records camera cuts, scale changes, object identity and motion across the [disocclusion fixture](../../docs/upscale.md#verification). Both backends restored the old and new object regions within the same frame.
* [Texture streaming](texture.json) compares [resident and HTTP tile data](../../docs/texture_stream.md#compare-delivery-paths). The nine WebGPU views matched exactly. An additional packing test exercises 385 resident slots.
* [Fallback](fallback.json) covers missing API, absent adapter, rejected adapter request, fallback adapter, denied device and cancellation during startup. The browser also drew Highline through WebGL 2 on an actual run without a WebGPU adapter. The cinematic lens used in the original fallback check has since gained a WebGPU implementation.

## Repeat the checks

```sh
python3 build.py --compact --game games/highline/game.toml \
  --modules webgpu,gameplay,checkpoint,shadows,bloom,occlusion,jobs \
  --out dist/play.html --sdk dist/play.mjs --report dist/play.json
features=webgpu,terrain,shadows,skies,textures,occlusion,jobs,virtual_geometry,bloom
python3 build.py --compact --game games/windward/game.toml \
  --modules "$features" --sdk-only --sdk dist/pages.mjs
python3 build.py --compact --game games/windward/game.toml \
  --modules "$features" --stream --sdk-only --sdk dist/streamed.mjs
cp tests/webgpu_web.mjs dist/
printf '<!doctype html><title>Renderer checks</title>' > dist/index.html
python3 tools/serve.py dist --port 8000
```

On [the local server](http://127.0.0.1:8000), open the browser console and run

```js
const checks = await import("./webgpu_web.mjs");
const sdk = await import("./play.mjs");
console.log(await checks.testRendering(sdk));
// Run separately in a browser with WebGPU disabled and WebGL 2 enabled.
// console.log(await checks.testFallback(sdk));
console.log(await checks.testPages(await import("./pages.mjs"), await import("./streamed.mjs"), 1024, 576));
```

On a browser without hardware WebGPU, run `await checks.testFallback(sdk)` instead of requiring a hardware render. Run `node tools/audit.mjs dist/play` for a separate ABI and fallback check. The graphical tests require working acceleration, a supported browser and a secure context such as localhost. Network scheduling can vary the number of HTTP requests.
