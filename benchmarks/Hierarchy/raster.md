# Selecting a raster path

On the measured AMD RDNA 2 adapter, **hardware visibility first passed the release test at four overlapping textured layers and eight foliage cards**. The indexed path stayed faster with tiny opaque triangles. Hybrid compute did not win a workload. Compute remains off by default.

These are the first successful points in two controlled sweeps at 768 × 432. A layer count is a count of submitted overlapping instances. It does not imply that every pixel sees that many fragments. The selector only changes modes for an exact profiled workload. No global scene threshold was added.

## Results

The [hardware measurements](raster-amd.json) contain three independent Brave launches with WebGPU, AMD RDNA 2, browser engine 155.0.8059.40. Each cell below is the median of three launch medians, in milliseconds per frame. Lower is faster. Indexed uses ordinary hardware triangles and fragment shading. Visibility uses hardware triangles, an identity attachment and a material resolve. Hybrid also uses compute coverage for eligible opaque triangles.

| Stationary view | Indexed | Visibility | Hybrid | Selected |
| --- | ---: | ---: | ---: | --- |
| Windward, 166,131 triangles | 1.044 | 1.056 | 1.663 | Indexed |
| 512 tiny outcrops, 326,656 triangles | 1.419 | 1.563 | 2.319 | Indexed |
| 512 tiny headlands, 1,389,568 triangles | 1.112 | 1.431 | 2.306 | Indexed |
| 16 plain layers | 0.675 | 0.688 | 1.013 | Indexed |
| 16 textured layers, nearest first | 0.675 | 0.694 | 0.975 | Indexed |
| 1 textured layer | 0.619 | 0.606 | 0.900 | Indexed |
| 2 textured layers | 0.706 | 0.669 | 0.931 | Indexed |
| 4 textured layers | 0.794 | 0.675 | 0.950 | Visibility |
| 8 textured layers | 1.069 | 0.675 | 0.938 | Visibility |
| 16 textured layers | 1.331 | 0.813 | 1.100 | Visibility |
| 24 textured layers | 1.488 | 0.850 | 1.119 | Visibility |
| 1 foliage card | 0.781 | 0.856 | Bypassed | Indexed |
| 2 foliage cards | 0.900 | 0.981 | Bypassed | Indexed |
| 4 foliage cards | 1.069 | 1.106 | Bypassed | Indexed |
| 8 foliage cards | 1.675 | 1.512 | Bypassed | Visibility |
| 16 foliage cards | 2.019 | 1.731 | Bypassed | Visibility |

**Material evaluation.** At 16 back-to-front textured layers the first primary mesh pass measured 0.721 ms indexed versus 0.086 ms with visibility, plus 0.099 ms for hardware IDs. Reversing the order reduced the indexed mesh pass to 0.119 ms. Plain materials reduced it to 0.159 ms. The same 145,502 samples were covered in all three views. These separate timestamp batches include direct solids and the corresponding mesh work. They do not isolate shader ALU. Hybrid ID timestamps exclude the preceding compute and depth passes. Only queue-drained wall time selects a mode.

**Coverage.** With 512 tiny headlands, the classifier rejected 1,173,989 empty triangles and produced 2,914 winning point samples. The complete hybrid frame took more than twice as long as indexed. For foliage, the WebGPU build deliberately omits the compute shader. The test requests it and verifies a cutout-specific bypass with zero compute workspace. The real alpha test samples a generated leaf mask on an archive produced by the Rust cooker. The identity pass still evaluates coverage. More expensive surface work happens in the resolve.

**Fallback.** A separate [Google SwiftShader run](raster-software.json) used software WebGPU on the same machine and the same SDK and fixture hashes. This checks a second adapter implementation. Only one physical GPU was measured. Five cases supplied the hardware profile to the software adapter, disabled visibility and compute, checked that their workspaces were released, and compared the resulting indexed draw against a fresh indexed reference on that adapter. All returned identical display, base, normal and identity bytes, plus identical auxiliary bytes where present. The software run contributes no speed observations.

## What qualifies

- The [runner](raster.mjs) starts a separate browser for each hardware launch. Within a launch, independent engines use the same mounted geometry, pose and quality 2. Render scale is 100%, shadows are on, temporal jitter and hierarchical depth rejection are off. The scene settles before measurement. Timing uses a held pose and zero time step.
- The [readback checks](../../tests/visibility_readback.mjs) compare selected nodes and commands, exact object and motion tags, and every compute point against its final pixel owner. Hardware visibility and hybrid must match every visibility ID, base byte and packed normal byte. Against indexed, bounds are RGB RMS below 1.5, base and optional auxiliary RMS below 1.2 and packed normal RMS below 6, all in 8-bit units. The highest RGB RMS was 0.441 on AMD and 0.747 on SwiftShader. Depth rounding changed a few displayed channels by as much as 36 between AMD visibility and hybrid despite identical IDs and material bytes.
- Each path warms up for 12 frames. Six timing rounds rotate through all three-path orders or both two-path orders. Each sample submits eight complete frames, waits for the queue once, and divides elapsed time by eight. The 6,192 timed hardware frames include CPU draw preparation and GPU completion. They exclude loading, diagnostics, mode transitions and display refresh. Raw samples retain submission time separately. The GPU clock measurements use an extra batch.
- The [host policy](../../web/raster-policy.mjs) requires matching, correct observations from at least three distinct launches. An alternative must beat **each** other eligible path by at least 5% on median queue time and win at least two thirds of paired rounds in every launch. Two textured layers failed that rule even though their aggregate visibility median was lower. Failed comparisons, incomplete records, changed workloads and unknown adapters keep ordinary indexed rendering.

## Reproduce

Use the repository build environment with Rust, the Wasm target, Python, Node and Playwright. Set `CHROME_BIN` to a WebGPU-capable browser executable and `SCHWARTZ_PLAYWRIGHT` to the Playwright module entry point when needed. Run from the repository root with the GPU otherwise idle and use new output directories.

```sh
node --test tests/raster_policy.mjs
node benchmarks/Hierarchy/raster.mjs --hardware --out /tmp/amd-raster
node benchmarks/Hierarchy/raster.mjs --reference /tmp/amd-raster/raster.json --out /tmp/software-raster
```

The runner cooks two SDKs unless supplied with `--sdk windward.mjs --leaves leaves.mjs`. Reuse the same binaries across adapters when comparing custom builds. The [browser workload](raster-run.mjs) requires profiling, WebGPU virtual geometry and the visibility and microtriangle modules. `--hardware --quick` makes a five-case smoke test. Its shortened timing sequence cannot approve a mode. Without `--hardware`, the runner requires a software adapter.

Each output directory receives `raster.json` and matched 768 × 432 PNGs from the actual readback. For example, compare `foliage-8-indexed.png` with `foliage-8-visibility.png` or `tiny-outcrops-indexed.png` with `tiny-outcrops-hybrid.png`. The image paths in the published measurements refer to those reproduced directories. Input hashes identify SDKs, fixture files and browser modules. The published JSON keeps all measurements and omits machine paths.

## Applying the selector in another game

Keep the selector outside the rendering loop. Import the small ES module with the game host. Build the game with `microtriangles` for eligible opaque scenes and use the actual shipping material modules. Record the game's held views and exact content revisions with the same three-engine procedure. Replace the benchmark's setup and layout functions with the game's own mounts and poses, always comparing the same input across modes. Keep unsuccessful trials. Save the verified rows with the game release.

A profile row in `raster-amd.json` illustrates the schema. Each row needs its adapter name, browser build, game build key, workload key, backing width and height, quality, boolean hardware and cutout flags, unique launch ID, correctness result, compute activity, batch size and the ordered timing rounds. Build and workload keys should change whenever geometry, pose, view controls, shaders or quality settings affecting the run change. Supply live identifiers from the game and adapter qualification process. If identification is unavailable, pass no evidence or set `hardware` false. Browser adapter names alone may cover multiple devices.

```js
import {applyRaster} from "./web/raster-policy.mjs";

function configureView(engine, report, live) {
    engine.setGpuGeometry(true, false);
    const rows = report.runs.filter(row => row.workload === live.workload);
    return applyRaster(engine, rows, {
        build: live.build,
        browser: live.browser,
        workload: live.workload,
        hardware: live.verifiedHardware === true
    });
}
```

The helper reads the current adapter name, canvas size, quality and cutout modules from the engine. Call it when loading a qualified view, changing size or settings, or recreating a device. For unmeasured moving views, call `applyRaster(engine, [], {})` to release both optional paths. Use `visibilityBufferStats()` and `microTriangleStats()` after the next draw to confirm actual activity and any lower-level resource or coverage bypass. The bundled results cover only these benchmark scenes.
