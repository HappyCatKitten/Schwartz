# Loading surfaces during an animation

The [hardware run](async-results.json) compares two compact SDKs built from 36c9e62 with identical Wasm and module lists, before and after the staging changes. Each animated Highline camera runs at 960 × 540 while a real Lower Sector pack loads. The runner holds the first layer for 16 draws and on WebGPU delays delivery of shadow and timer maps. No frame-capture reads occur during the measured loop.

| API | Files complete at draw 16 | p95 interval (ms) | Longest interval (ms) | Capture span (ms) |
| --- | ---: | ---: | ---: | ---: |
| WebGPU before | 0 | 22.9 | 141.4 | 1,449.3 |
| WebGPU after | 14 | 17.5 | 39.5 | 1,232.1 |
| WebGL 2 before | 0 | 21.5 | 236.6 | 1,558.4 |
| WebGL 2 after | 12 | 18.1 | 36.5 | 1,749.1 |

On this Radeon integrated GPU, pacing the large WebGL 2 lightmaps took longer overall and reduced the longest interruption. The new loaders issued 119 copies for 89 images, covering 205,783,040 RGBA8 bytes per API. The largest burst was 4 MiB. Both APIs used two workers. On each backend, before and after **every byte** of both final Street and Bridge RGBA8 images matched, including alpha.

WebGPU kept submitting draws while three receiver slots and eight timestamp slots were held. The recorder labelled eight samples busy. The receiver skipped 13 submissions. Of 74 candidate draws, 66 had valid GPU durations. After the measured interval, the test drained the ring between draws to confirm that fresh receiver packets were accepted. WebGL 2 returned 105 valid durations for 105 candidate draws. A separate two-draw recording with the timer disabled detected a deliberate 70 ms gap on draw 2 and marked the GPU budget unavailable.

These are single runs in headless Chromium 155 over Vulkan. The jitter, scheduling and capture duration depend on the machine. The runner measures intervals at draw entry on both builds, independent of the SDK recorder. It includes local asset delivery, stalls, driver work and browser scheduling. It does not measure scanout. Capture spans end after loading and a minimum of eight post-release draws. The disabled-timer calibration, fresh receiver probe and still-image readbacks are excluded. The summary records the SDK hashes, input digest, per-draw intervals, timing states and per-camera RGBA checksums.

## Reproduce

From the repository root, use Node 24, Python 3 and the normal WebAssembly build tools. CPU-only checks are available without Playwright or a GPU.

```sh
node tests/async_jobs.mjs
node tests/profile.mjs
node tests/profile_gpu.mjs
python3 tests/budgets.py
```

For the hardware test, build matching SDKs with and without the staging change. Run the build once per source tree with a distinct output path. The current source can be compared against an earlier SDK from the same feature set.

```sh
mods=webgpu,levels,surfaces,jobs,profiling,shadow_feedback,bloom,skies,spotlights,volumetrics,reflection_maps
python3 build.py --compact --modules "$mods" --sdk-only --sdk /tmp/after.mjs
```

Use a [cooked Lower Sector](../../examples/showcase/REBUILD.md) directory containing `cooked/{pack.json,meta.json,stage.scw}`, `materials/compact/*.webp` and `bake/{atlas,local}.webp`. Set `CHROME_BIN` to a hardware-capable Chromium executable and optionally point `SCHWARTZ_PLAYWRIGHT` to Playwright's `index.mjs`. Choose a new output directory per run.

```sh
node tests/async_transfers.mjs --check-inputs --work "$WORK" --before /tmp/before.mjs --sdk /tmp/after.mjs
node tests/async_transfers.mjs --hardware --work "$WORK" --before /tmp/before.mjs --sdk /tmp/after.mjs --out /tmp/transfer-proof
node tests/async_transfers.mjs --summary /tmp/transfer-proof
```

Use `--backend webgpu` or `--backend webgl2` to isolate one API. Without `--hardware` the runner requests software rendering. The real-device test requires worker bitmap support. Unsupported GPU timestamps remain labelled, and WebGL 2 has no shadow receiver maps. The runner writes its raw profiles and lossless PNG pairs locally, checks the packed material output and exits with an error on mismatched pixels. It holds already-submitted map completions and an already-fetched layer to control downstream scheduling. Network throughput and storage speed require separate measurements.
