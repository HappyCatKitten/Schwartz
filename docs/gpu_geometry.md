# WebGPU virtual geometry

`gpu_geometry` lets a compute shader choose the visible mesh pages for each instance and write indexed draw arguments on the device. It includes `webgpu` and `virtual_geometry`. The ordinary [streaming renderer](virtual_geometry.md) remains available in the same game. WebGL 2 and native players use direct indexed draws.

Use this feature to experiment with GPU detail selection on static meshes and rigid actors. It keeps downloads, decompression, cache admission and eviction in Rust. It still pays for CPU planning plus a draw command for every candidate batch, including batches where the shader selects zero instances. Measure it with the target scene and adapter.

## Try it

Run from the repository root. This module list uses Windward's level, actors and two real mesh archives with a WebGPU-compatible subset of its effects. It omits the water surface.

```sh
mkdir -p dist/gpu
printf '%s\n' '<!doctype html><meta charset="utf-8"><title>Windward QA</title>' > dist/gpu/index.html
features=gpu_geometry,jobs,shadows,bloom,skies,textures
python3 build.py --game games/windward/game.toml --modules "$features" \
    --sdk-only --compact --sdk dist/gpu/offline.mjs
python3 build.py --game games/windward/game.toml --modules "$features" \
    --sdk-only --compact --stream --sdk dist/gpu/stream.mjs
python3 tools/serve.py . --port 8000
```

Open [the local test page](http://127.0.0.1:8000/dist/gpu/index.html). In its browser console, create an engine with a canvas and run a frame. Serve the HTTP archives next to the SDK. See [WebGPU device selection](webgpu.md) for automatic fallback and device loss.

```js
const sdk = await import("/dist/gpu/stream.mjs")
const canvas = document.body.appendChild(document.createElement("canvas"))
canvas.width = 1024
canvas.height = 576
const game = await sdk.createEngine(canvas, 0, {backend: "webgpu"})
game.quality = 2
game.taa = false
game.setGeometryBudget({pages: 384, errorPx: 12, uploads: 16})
for (let frame = 0; frame < 300; frame++) {
    game.draw(0)
    const cache = game.geometryStats()
    if (!cache.pending && !cache.requested && !cache.fallbacks) break
    await new Promise(requestAnimationFrame)
}
console.log(game.gpuGeometryStats())
const report = await game.readGpuGeometry()
if (report) console.log(report.triangles, report.nonempty, report.culled)
game.setGpuGeometry(false)
game.draw(0)
game.dispose()
```

* `setGpuGeometry(enabled)` chooses indirect or direct draws for the next primary view. It defaults to enabled in a supported build. Turning it off keeps the same mounted archives. `setGeometryMode(false)` is the separate control that disables streaming and flushes optional detail.
* `gpuGeometryStats()` is synchronous. `active` indicates a recorded dispatch. `candidates` counts page and placement pairs, `indirectCalls` counts the issued indexed commands, and `triangleLimit` bounds the possible geometry work. `uploadBytes` counts this frame's job tables. `workspaceBytes` counts reusable compute buffers, separate from the page cache. `rejected` and `reason` help diagnose a direct fallback. A WebGL host reports `{enabled:false}`.
* `await readGpuGeometry()` explicitly copies the last submitted commands and selections for inspection. It returns `null` when the last draw used no indirect pass. `pages`, `triangles` and `nonempty` count the selected instances, submitted triangles before raster clipping and nonempty commands. `nodes` records parent links, visibility, splits, history and selected bits. `commands` includes per-batch masks. The result belongs to its reported frame even if another frame has since been drawn. Only one inspection may be pending. Dispose cancels it.

Normal rendering never maps these buffers or waits for GPU completion. While indirect draws are active, synchronous `geometryStats()` page, triangle and error values describe conservative planning limits. Its instance count includes the admission margin. The frame profiler likewise reports the triangle upper bound. Draw counts include empty indirect calls. Cache statistics and I/O counts always come from the actual CPU cache.

## How a cut reaches the GPU

1. The [Rust planner](../src/virtual_geometry/draw.rs) keeps the existing page, memory, triangle and I/O budgets. It scales horizontal and vertical clip coordinates by 0.94 for page admission and requests candidates down to 75% of the requested error threshold. This small margin gives the device alternatives near a view edge or a detail transition. Occlusion checks and actor admission still run on the CPU.
2. The [job builder](../src/virtual_geometry/jobs.rs) starts with the complete ready cover and adds its resident ancestors. A missing visible sibling keeps its parent terminal. A page is eligible only when its placement and complete chain are pinned. The upper bound starts at the roots and reserves every positive increase in triangle count. Keeping a parent instead of its cheaper partially visible children therefore fits. A budget below the cost of the visible roots still draws the roots.
3. [Classification](../web/gpu/geometry-jobs.wgsl) tests each transformed local box against all six actual clip planes without dividing by the homogeneous coordinate. A numerical margin accounts for large translations. It projects the page's geometric deviation at the nearest point of the box and compares that with the target in pixels. An expanded node stays expanded above 85% of the target. Previous decisions are matched by logical page, actor and mount generation. Physical cache-slot reuse cannot transfer a decision to a different object.
4. A second dispatch selects the first visible unsplit node along each branch. It checks all ancestors, up to the archive's limit of 48 edges. Disjoint groups of at most 32 placements sharing a page compact their full 80-byte instance records, including motion IDs. Each group writes a 20-byte `drawIndexedIndirect` command and a 4-byte selection mask. The instance stream starts at the group's own offset. The indirect `firstInstance` remains zero, so the optional `indirect-first-instance` device feature is unnecessary.
5. The [WebGPU host](../web/gpu-geometry.js) encodes both dispatches and all draws into the normal frame submission. It restores the original instance stream before ordinary draws resume. Secondary views retain the coarse geometry. A missing backend, an oversized plan or a synchronous staging failure uses an ordinary direct draw list. A lost device during execution still requires the host's normal restart path.

Each plan is bounded to 8,192 candidates. The three uploaded tables use 32 bytes per placement, 48 per candidate and 16 per batch. Persistent GPU work buffers grow geometrically and stay below 2 MiB at the cap, excluding the existing scene and geometry buffers. An explicit diagnostic copy can add up to 320 KiB until its map completes. No geometry work buffers are allocated for a level without mounted virtual meshes.

## Reproduce the checks

```sh
cargo test --locked --lib --features gpu_geometry virtual_geometry
```

After building both SDKs above, run the browser checks from the same origin. The [test suite](../tests/gpu_geometry.mjs) copies the final attachment while it is current. The [independent oracle](../tests/gpu_geometry_oracle.mjs) evaluates all eight transformed box corners in double precision, compares each shader decision and verifies marked pixels written by real indirect draws. It covers negative and nonuniform scales, all six clip boundaries, eye and near-plane crossings, interleaved coarse and fine placements, replacement generations, hysteresis and the deepest legal path.

```js
const tests = await import("/tests/gpu_geometry.mjs")
const embedded = await import("/dist/gpu/offline.mjs")
const streamed = await import("/dist/gpu/stream.mjs")
console.log(await tests.testGpuGeometry(embedded, streamed))
console.log(await tests.benchmarkGpuGeometry(embedded))
```

The additional `testGpuGeometryVariants(profile, plain, empty)` checks moving geometry at 75% resolution, optional asynchronous frame timers, an ordinary build without the module and a level with no attached archives. Build the three SDKs with the same `features` variable, then pass the imported modules to the test in this order.

```sh
python3 build.py --game games/windward/game.toml --modules "$features,occlusion,profiling,taa,upscale" \
    --sdk-only --compact --stream --sdk dist/gpu/profile.mjs
python3 build.py --game games/windward/game.toml --modules webgpu,jobs,shadows,bloom,skies,textures \
    --sdk-only --compact --stream --sdk dist/gpu/plain.mjs
python3 build.py --game games/highline/game.toml --modules gpu_geometry,gameplay \
    --sdk-only --compact --sdk dist/gpu/empty.mjs
```

```js
console.log(await tests.testGpuGeometryVariants(
    await import("/dist/gpu/profile.mjs"), await import("/dist/gpu/plain.mjs"),
    await import("/dist/gpu/empty.mjs")))
```

## Local observations

On the AMD RDNA 2 WebGPU adapter, the embedded and HTTP Windward builds produced identical RGBA bytes at 1024 × 576 and quality 2. At 1.75 px the direct and indirect captures also matched. Both paths preserved coverage during camera changes. A forced staging rejection reverted to complete direct draws and the next frame used compute again. The shader tests checked the actual rasterized instances, including a direct draw immediately after the indirect sequence.

| Windward target | Candidates | Indirect calls | Nonempty | Triangle bound | Selected triangles |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1.75 px | 395 | 159 | 121 | 166,766 | 166,131 |
| 12 px | 295 | 97 | 52 | 136,960 | 106,535 |

At 1.75 px the page budget controlled most detail decisions. The cache held 158 unique pages using 6,985,140 mesh bytes and read 1,629,460 archive bytes. The device used 94,224 bytes of work buffers and received 23,456 bytes of job tables that frame. At 12 px the device chose 25 resident parents over finer alternatives. The second row starts with the cache already warmed at 1.75 px. The two rows represent different target errors.

### Steady-state cost

Each timing used a fresh engine for one target and one path. The embedded Windward build ran at 1024 × 576, quality 2, TAA off and the default camera. Each cache settled before 24 warm-up frames. Each browser launch measured 12 alternating pairs of 24-frame batches per target. The medians below pool three launches, 36 batches per row and 3,456 timed frames overall. Submit time covers the CPU draw loop. Elapsed time also includes waiting once per batch for the GPU queue to finish. Both are divided by 24. This measures throughput on the local headless browser, excluding presentation and download stalls.

| Target | Path | Resident pages | Commands | Triangles | Submit ms/frame | Elapsed ms/frame |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1.75 px | Direct | 158 | 120 | 165,490 | 0.177 | 1.042 |
| 1.75 px | Compute + indirect | 158 | 159 | 166,131 | 0.254 | 1.069 |
| 12 px | Direct | 58 | 51 | 106,516 | 0.117 | 0.992 |
| 12 px | Compute + indirect | 74 | 75 | 106,535 | 0.171 | 1.012 |

The direct path was slightly faster here. The compute path submitted more batches and retained more alternatives at 12 px, reading 1,025,211 archive bytes against 877,322 for direct. Its admission margin can also keep an extra edge placement without changing any visible pixel. At 12 px the fresh engine issued 75 commands, compared with 97 after switching down from a finer view. Both selected the same 106,535 triangles. Keep the module opt-in and measure with the actual game.

Adding the feature to the compact streaming SDK increased its size by 24,919 bytes in this build. The uncompressed Wasm increased by 13,936 bytes. The separate moving-actor check recorded 24 asynchronous GPU samples and 23 frames of object motion in the 24-frame sequence. The Highline test allocated zero geometry workspace bytes.
