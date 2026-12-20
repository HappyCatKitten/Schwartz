# WebGPU virtual geometry

`gpu_geometry` lets a compute shader choose the visible mesh pages for each instance and write indexed draw arguments on the device. It includes `webgpu` and `virtual_geometry`. The ordinary [streaming renderer](virtual_geometry.md) remains available in the same game. WebGL 2 and native players use direct indexed draws.

Use this feature to experiment with GPU detail selection on static meshes and rigid actors. It keeps downloads, decompression, cache admission and eviction in Rust. It still pays for CPU planning plus a draw command for every candidate batch, including batches where the shader selects zero instances. Measure it with the target scene and adapter.

The optional [visibility buffer](visibility_buffer.md) consumes the same selected commands and resolves the material of the winning streamed triangle at each pixel. It can reduce the cost of heavy opaque overdraw. The indexed path remains the default.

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

* `setGpuGeometry(enabled = true, hierarchicalZ = false)` chooses indirect or direct draws for the next primary view. The optional second argument enables [current-frame depth culling](#current-frame-depth-culling). Turning off indirect draws keeps the same mounted archives. `setGeometryMode(false)` is the separate control that disables streaming and flushes optional detail.
* `gpuGeometryStats()` is synchronous. `active` indicates a recorded dispatch. `candidates` counts page and placement pairs, `indirectCalls` counts the issued indexed commands, and `triangleLimit` bounds the possible geometry work. `uploadBytes` counts this frame's job tables. `workspaceBytes` counts reusable compute buffers, separate from the page cache. `rejected` and `reason` help diagnose a direct fallback. A WebGL host reports `{enabled:false}`.
* `await readGpuGeometry()` explicitly copies the last submitted commands and selections for inspection. It returns `null` when the last draw used no indirect pass. `pages`, `triangles` and `nonempty` count the selected instances, submitted triangles before raster clipping and nonempty commands. `nodes` records parent links, visibility, splits, history and selected bits. `commands` includes per-batch masks. The result belongs to its reported frame even if another frame has since been drawn. Only one inspection may be pending. Dispose cancels it.

The default path never maps these buffers or waits for GPU completion. While indirect draws are active, synchronous `geometryStats()` page, triangle and error values describe conservative planning limits. Its instance count includes the admission margin. The frame profiler likewise reports the triangle upper bound. Draw counts include empty indirect calls. Cache statistics and I/O counts always come from the actual CPU cache.

## Retained page tables

The optional `geometry_residency` module includes `gpu_geometry`. Request retention after enabling the GPU geometry path.

```js
game.setGpuGeometry(true, true)
game.setGeometryResidency(true)
game.draw(0)
const { residency, uploadBytes } = game.gpuGeometryStats()
```

The [Rust table](../src/virtual_geometry/jobs/residency.rs) compares every admitted terminal page, placement index and physical handle in order. It also checks the error threshold, object IDs, mount generations and eviction counter. An exact match avoids rebuilding and sorting the ancestor closure and reuses GPU node and batch buffers. The planner still evaluates the current budget. The instance stream, selection dispatch, depth culling, visibility and rendering still run with the current camera. For 8,192 admitted nodes the additional key storage is bounded by 96 KiB.

A changed placement uploads one contiguous span from the first through the last modified row. Unchanged rows between the two endpoints count toward `changedViews`. Stationary views need no write. The graph records a cold `tableUpload`, a partial `viewUpdate` or imported tables before the next indirect dispatch. `uploadBytes` counts view, node and batch writes only. `residency.reused` describes this frame. `hits` and `misses` count accepted retained and full stages while enabled.

An eviction, asset replacement or revised page buffer invalidates reuse. Dynamic feedback labels get fresh indices. A rejected retained table immediately retries full staging. A declined full stage falls back to ordinary geometry. Large changes of viewpoint can miss every frame. Disable retention with `setGeometryResidency(false)` when the target device or scene benefits from ordinary staging.

```sh
cargo test --lib --features geometry_residency,geometry_traversal,visibility_buffer virtual_geometry
node tests/geometry_residency.mjs --hardware --timings
```

The hardware test uses Windward and a moving 512-placement outcrop grid. It compares final colour, motion tags, visibility IDs, page selections, GPU commands and observed queue writes. It exercises a single moving placement, camera reversals, remounting, rejected staging, allocation failure, feedback and traversal. Each timing case runs four blocks in off, on, on, off order. Each block warms 12 frames and measures 48 frames. The test waits every four draws to keep the timer ring available. These waits are outside the measured CPU submission time. Each case produces its own [device recommendation](render_graph.md#choosing-a-mode-on-the-target-device).

Set `SCHWARTZ_GRAPH_EVIDENCE` to an output folder to save the last checked frame of the Windward, grid and visibility runs with retention off and on. These reads are outside the timed interval. The [paired results](../benchmarks/Frame/batching.md) include CPU and GPU timings at the same camera positions.

Optional `--cove "$COVE" --full` needs a six-scan Cove build with `geometry_residency,render_graph,profiling` in its WebGPU SDK. It tests a small camera motion near two imported views. Omit `--full` for the compact profile.

## Feedback for missing detail

Add `geometry_feedback` to an SDK to let the GPU prioritize the next page reads. It includes `gpu_geometry`. Feedback starts disabled. With WebGL 2 or native rendering the CPU continues to choose all reads.

```js
game.setGpuGeometry(true, true) // Optional current-frame depth culling
game.setGeometryFeedback(true)
game.draw(0)
console.log(game.gpuGeometryStats().feedback)
```

The [Rust planner](../src/virtual_geometry/jobs/feedback.rs) groups missing, budget-admissible children by logical parent and mount generation. It labels the terminal draw for each incomplete split. Parents stay drawable until all required siblings are ready. The [GPU pass](../web/gpu/geometry-jobs.wgsl) runs after selection and any depth culling. A selected parent exceeding the requested pixel error writes a positive priority weighted by apparent size. The maximum over all instances wins. A zero score defers the refinement. An explicit `errorPx: 0` requests all visible splits allowed by the budgets.

The [host](../web/geometry-feedback.js) copies one 32-bit score per unique incomplete split into a three-slot asynchronous ring. It never waits on the render thread. A frame with no eligible requests submits no feedback work. The extra GPU storage is at most 64 KiB for 4,096 scores and three readbacks. Rust matches scores only to current requests and still owns the archive offsets, validation, eviction, uploads and transfer limits. Camera resets, mode changes, budget changes and new mount generations discard stale advice. A full ring skips the copy. A mapping error or more than eight frames without a fresh answer restores CPU scheduling. Disable with `setGeometryFeedback(false)` to release the buffers.

* `feedback.parents`, `visible` and `waiting` count eligible parents, those with positive priority, and those awaiting their first answer. A pending answer keeps `geometryStats().requested` positive. A fully suppressed list can settle without reading its children.
* `feedback.bytes` and `totalBytes` count the current and cumulative readback payload. `workspaceBytes` includes the storage and map buffers. `inFlight`, `completed`, `dropped`, `fallbacks` and `error` diagnose delay or failure.
* The planning and depth costs remain. A refinement can arrive a frame or more later at each level. Test open views and camera cuts before enabling feedback for a whole game.

### Transfer checks

Run `node tests/geometry_feedback.mjs --hardware` with Playwright available, or omit `--hardware` for SwiftShader. The test uses Windward's real outcrop archive and a moving viewpoint. With 256 page slots, 8 uploads per frame and exact detail, the same 20,336-byte directory and root loaded in each case. Both adapters reproduced these results.

| View | Ordinary detail bytes | Feedback detail bytes | Frames off → on |
| --- | ---: | ---: | ---: |
| Fully behind an opaque wall | 932,917 | 0 | 36 → 4 |
| Revealed by a 180° cut | 932,917 | 932,917 | 36 → 40 |
| Root within a 9.6 px target | 10,739 | 0 | 4 → 4 |

The reveal starts with only the root available. The final images matched byte for byte. The readback cost was 16 bytes in the hidden case and 4,128 bytes during the reveal. The test also saturates the ring and remounts the same slot.

In a local Smuggler’s Cove run on AMD RDNA 2 with current-frame depth culling at 900 × 506, the hosted page reader transferred 8,275,852 → 7,494,524 bytes in Compact and 11,667,046 → 11,419,857 bytes in Full. These counts include the four compressed roots and exclude the rest of the scene. The camera sampled seconds 5, 9, 13, 17, 21, 1, 25 and 29 with a shared cache and 16 extra still frames after each stable cut. All 16 paired renders had mean absolute RGB differences below 0.001 on a 0–255 scale. The first detailed shot took 12 → 14 frames to settle in Compact and 9 → 16 in Full. Savings depend on the visible materials, viewpoint, tolerance and prior cache contents.

## GPU traversal of the full hierarchy

Build with `geometry_traversal` for an alternative to CPU fine-detail planning. It includes `geometry_feedback`. Both modes start off. Traversal takes priority while enabled, then disabling it restores the prior feedback preference.

```js
game.setGpuGeometry(true, true) // Include current-frame depth
game.setGeometryTraversal(true)
game.draw(0)
console.log(game.gpuGeometryStats().traversal)
```

* Rust admits placements, reserves coarse coverage and assigns each placement a share of the page, triangle and byte budgets. It uploads a [catalog](../src/virtual_geometry/jobs/traversal.rs) of bounds, errors, child indices and costs when the mounted set changes. No extra vertex or index data is needed.
* One [compute invocation](../web/gpu/geometry-traversal.wgsl) per placement walks that catalog, including absent pages. A bounded priority queue favors the largest projected errors and retains expanded nodes above 85% of the target. It can reject branches behind current opaque depth. The depth test is skipped when the pyramid contains coarse virtual surfaces that could hide their own detail.
* Three [asynchronous slots](../web/geometry-traversal.js) return ancestor-first split proposals. Rust checks the parent chain, scores and current quotas before scheduling reads. It can ask for grandchildren before their parents arrive. Shallower pairs take priority and each parent stays drawable until all visible children are resident. The final GPU selection pass uses the current camera and the resulting complete cover.
* Each proposal uses two spare index bits for offscreen child hints. Rust verifies those hints against the current placement with the same padded frustum as the ordinary planner. If the view changed during readback it rechecks both sides and drops demand for subtrees that left the view. A returning sibling immediately restores the parent if necessary. Budgeting still charges both children. Depth can defer a whole split when both children are hidden, but a delayed occlusion result never authorizes drawing only one side of an otherwise visible pair.
* A reset discards prior demand. An already resident pair can still contribute to the first temporal sample without causing stale reads. New placements start at their root. With depth culling off, an unchanged camera and placements can reuse a finished traversal across cache fills. With depth culling on, moving occluders may change demand every frame.
* `traversal.proposed` counts candidate splits, `waiting` counts placements awaiting fresh results, `depth` reports use of opaque depth and `reused` indicates a stationary view. `catalogBytes` counts the 48-byte records, `uploadBytes` counts placement parameters, and `bytes` counts the current readback. The extra GPU workspace stays below 8 MiB, including up to 131,072 catalog nodes, 8,192 placements and 128 KiB per readback. Oversized catalogs, rejected proposals or stalled readbacks revert to the regular planner. WebGL and native builds keep CPU planning.

### Grouped visibility and direction changes

For the optional grouped path, build with `geometry_traversal` and call both methods.

```js
game.setGpuGeometry(true, true)
game.setGeometryTraversal(true, true)
```

The second argument to `setGeometryTraversal` enables two kernels. It defaults to false. Calling `setGeometryTraversal(true)` keeps the original scalar assembly and page-by-page depth filter.

* When a batch averages at least four placement candidates, one group of 32 lanes processes each indirect command. Lanes evaluate the entire resident ancestor chain. A shared mask and a population count give each survivor its original draw order. The command keeps a zero first-instance index. Smaller batches use scalar assembly.
* With at least two candidates per placement on average and a current depth pyramid, one writer checks each expanded root against early opaque depth. The SCMESH decoder verifies nested child bounds. A fully hidden root can therefore reject its selected descendants together. Other pages still receive individual conservative depth tests. A clipped near plane, uncovered sample or ambiguous projection keeps the regular test.
* The pass writes a fresh mask for every participating root. The [render graph](render_graph.md) orders this after current selection and depth generation, before compaction of unoccluded pages. A reused placement table never supplies a visibility result. The mask costs at most 32 KiB for 8,192 placements and is released on disabling grouping.
* Old traversal proposals can guide detail streaming. They cannot hide a currently visible page. A changed view rechecks both siblings, and the closest complete resident parent covers missing children. When the budget holds only the attached roots, those roots remain drawable even below the triangle target.

`gpuGeometryStats().traversal` reports `grouped`, `parallelAssembly`, `instanceDepth` and `rootMaskBytes`. The explicit `await readGpuGeometry()` adds `traversal.blockedInstances` and `traversal.skippedDepthTests`. The first counts placements with at least one selected descendant rejected by its root. The second counts individual page depth tests avoided. An open scene can have zero rejections and still pay for the extra dispatch. Measure before enabling it in a game.

### Verify a full camera route

See the [measured Cove and Windward comparisons](../benchmarks/Hierarchy/gpu-route.md) for per-profile results and the exact capture settings.

Use an unpacked six-scan Smuggler’s Cove site with the `--sand` package. Include `geometry_traversal,geometry_residency,render_graph` in the WebGPU SDK. To run both profiles with the same samples, set `SITE` to the scene folder containing `index.html` and `chunks/`.

```sh
node tests/showcase/cove_route_unit.mjs
node tests/render_graph_unit.mjs
cargo test --lib --features geometry_residency,geometry_traversal,instancing virtual_geometry
node tests/geometry_residency.mjs --groups --hardware
node tests/showcase/cove_route.mjs --hardware --site "$SITE" --profile full \
    --width 960 --hz 8 --out full.json --save full-frames
node tests/showcase/cove_route.mjs --hardware --site "$SITE" --profile compact \
    --width 960 --hz 8 --out compact.json --save compact-frames
```

The [route runner](../tests/showcase/cove_route.mjs) uses all eight authored shots, pans across the beach and reverses direction. It then jumps between four distant cameras with history intact and repeats the jumps with explicit cuts. Each pose has a single draw and no convergence delay. The first run allows only six roots. The second starts cold with the page, byte and projected-error limits the player selected from the hosted scene. `--hz` determines samples per tour second, up to 60. The two final PNG pairs use fixed root residency and equal camera and effect times.

The [probe](../tests/showcase/cove_route_probe.mjs) replays the same primary solid list twice inside the frame encoder using private targets. Under root pressure the reference draws every admitted root, bypassing page visibility and relying on hardware clipping. With streaming it runs scalar assembly on the admitted LOD before occlusion. The candidate draws with the actual post-cull commands. A compute shader compares depth and every solid colour attachment at every pixel. The test also checks command masks, ancestor chains, generation keys and attachment dependencies. Frames with no admitted virtual objects are counted separately. The check covers the primary solid pass. It cannot detect an object omitted by both CPU admission lists or assess geometric similarity to the original full-resolution scans. Extra raster passes and readbacks make this unsuitable for frame-time measurements.

The independent Windward challenge uses 151 repeated placements and shifts a wall into and out of view. It checks full and partial 32-lane groups, whole-root rejection, first-frame recovery, and two teleports with only two mounted roots in the cache.

### Traversal checks

Run `node tests/geometry_feedback.mjs --traversal --hardware` or omit `--hardware` for SwiftShader. With the same Windward outcrop and wall, traversal avoided all 932,917 hidden bytes. On reveal, the GPU requested all 127 splits while only the root was resident. The 8-upload limit still applied. The final 128 pages matched ordinary rendering byte for byte after 36 frames. The test also covers stationary reuse, camera motion, full readback slots and replacing an archive.

These earlier AMD RDNA 2 runs compare the same camera, budgets and WebGPU renderer. The table counts archive bytes including roots. Windward uses the default 1024 × 576 view, 384 slots, 16 uploads and frustum culling. The four-scan Cove build uses the eight shots and current depth from the transfer check above.

| View | Ordinary | Feedback | Traversal | Frames to first settled view, in order |
| --- | ---: | ---: | ---: | ---: |
| Windward at 1.75 px | 1,629,460 | 1,629,460 | 1,629,460 | 14 / 20 / 14 |
| Windward at 12 px | 1,025,211 | 877,322 | 877,322 | 10 / 14 / 8 |
| Cove Compact | 8,275,852 | 7,494,524 | 7,494,524 | 9 / 14 / 8 |
| Cove Full | 11,667,046 | 11,419,857 | 11,505,206 | 9 / 14 / 9 |

Windward’s first settled images matched byte for byte at both tolerances. Each static traversal used one 2,312-byte readback. Turning left, then right and returning can select different pairs. The largest mean absolute RGB difference from ordinary rendering stayed below 0.395 on a 0–255 scale over those turns and below 0.012 across 16 settled Cove shots. During convergence, traversal read back 17,936 bytes in Compact and 28,728 in Full. Feedback alone used 788 and 928 bytes and transferred less geometry in Full. These are transfer and convergence measurements. Profile moving cameras separately before choosing a mode.

### Offscreen siblings in the six-scan Cove

The [six-scan package](../benchmarks/Hierarchy/README.md#dense-seams-in-sand) exposed a costly detail in the original traversal. The view at 21 seconds needs only one side of Sand 04. Requesting the other side added 762,711 compressed bytes. These measurements use the same staged inputs, 864 × 486, WebGPU with depth culling on AMD RDNA 2 and the same eight stops. Counts include roots and exclude textures and other scene data.

| Profile | CPU bytes | Feedback bytes | Prior traversal bytes | Current traversal bytes |
|---|---:|---:|---:|---:|
| Compact | 8,144,816 | 7,514,800 | 8,277,511 | 7,514,800 |
| Full | 10,565,487 | 10,336,098 | 11,155,720 | 10,336,098 |

In the [eight-stop recording](../benchmarks/Hierarchy/sand-tour.json), traversal settled the first pose in eight frames in both profiles. Feedback needed 15 and 14 frames here. Across the tour, traversal read back 19,048 and 28,936 bytes against 832 and 888 with feedback. Readback totals can vary with asynchronous arrival order. Maximum settled mean absolute RGB error against the CPU planner stayed below 0.023 on an 8-bit scale. These tests read raw pixels directly.

The [camera sweep](../benchmarks/Hierarchy/sand-sweep.json) starts at 21 seconds, then turns left and down over 32 draws without a cut. The test checks the selected Sand 04 pages at each step. The new planner deferred the missing side until the turn, drew its whole root during loading, then selected both leaves. Final Full pixels matched the CPU planner. In one Full run the traversal fetched 5,441,320 bytes before turning and 8,354,794 in total. The original fetched 6,375,082 and 8,621,334. Feedback used 7,503,929 in total. Moving totals vary with asynchronous arrival order.

```sh
scene=dist/site/scenes/smugglers-cove
node tests/showcase/cove_demand.mjs --site "$scene" --hardware --profile both --width 864 --tour
node tests/showcase/cove_demand.mjs --site "$scene" --hardware --profile both --width 864 --sweep
```

## How a cut reaches the GPU

1. The [Rust planner](../src/virtual_geometry/draw.rs) keeps the existing page, memory, triangle and I/O budgets. It scales horizontal and vertical clip coordinates by 0.94 for page admission and requests candidates down to 75% of the requested error threshold. This small margin gives the device alternatives near a view edge or a detail transition. Occlusion checks and actor admission still run on the CPU.
2. The [job builder](../src/virtual_geometry/jobs.rs) starts with the complete ready cover and adds its resident ancestors. A missing visible sibling keeps its parent terminal. A page is eligible only when its placement and complete chain are pinned. The upper bound starts at the roots and reserves every positive increase in triangle count. Keeping a parent instead of its cheaper partially visible children therefore fits. A budget below the cost of the visible roots still draws the roots.
3. [Classification](../web/gpu/geometry-jobs.wgsl) tests each transformed local box against all six actual clip planes without dividing by the homogeneous coordinate. A numerical margin accounts for large translations. It projects the page's geometric deviation at the nearest point of the box and compares that with the target in pixels. An expanded node stays expanded above 85% of the target. Previous decisions are matched by logical page, actor and mount generation. Physical cache-slot reuse cannot transfer a decision to a different object.
4. A second dispatch selects the first visible unsplit node along each branch. It checks all ancestors, up to the archive's limit of 48 edges. Disjoint groups of at most 32 placements sharing a page compact their full 80-byte instance records, including motion IDs. Each group writes a 20-byte `drawIndexedIndirect` command and a 4-byte selection mask. The instance stream starts at the group's own offset. The indirect `firstInstance` remains zero, so the optional `indirect-first-instance` device feature is unnecessary.
5. The [WebGPU host](../web/gpu-geometry.js) encodes both dispatches and all draws into the normal frame submission. It restores the original instance stream before ordinary draws resume. Secondary views retain the coarse geometry. A missing backend, an oversized plan or a synchronous staging failure uses an ordinary direct draw list. A lost device during execution still requires the host's normal restart path.

Each plan is bounded to 8,192 candidates. The three uploaded tables use 32 bytes per placement, 48 per candidate and 16 per batch. Persistent page-selection buffers grow geometrically and stay below 2 MiB at the cap, excluding the optional depth hierarchy and existing scene and geometry buffers. An explicit diagnostic copy can add up to 320 KiB until its map completes. No geometry work buffers are allocated for a level without mounted virtual meshes.

## Current-frame depth culling

On WebGPU, enable hierarchical Z for dense views with substantial opaque cover. Measure the cost in open areas before enabling it for a whole game. It uses the existing `gpu_geometry` module, with no extra device feature, archive data or CPU readback.

```js
game.setGpuGeometry(true, true)
game.draw(0)
const s = game.gpuGeometryStats()
console.log(s.depthActive, s.depthSkip, s.earlyCalls, s.depthBytes)
const cut = await game.readGpuGeometry()
if (cut) console.log(cut.occluded, cut.occludedTriangles, cut.triangles)
game.setGpuGeometry(true) // keep indirect selection and release the depth hierarchy
```

The [host](../web/gpu-geometry.js) first computes the ordinary resident cut. Before drawing materials it renders a bounded subset of the primary opaque list into the existing full-resolution depth attachment. Both passes use the same invariant vertex positions, current transforms, jittered camera and `depth24plus` precision. The material pass clears this scratch depth and draws in its original order, preserving equal-depth ties. There is no visibility history to invalidate on a camera cut. Detail hysteresis stays independent.

The early pass accepts ordinary batches first, then up to eight already-selected indirect batches costing at most 1,024 triangles each. It caps the total at 64 calls and one quarter of the planned triangle bound, with a 12-triangle minimum and a 32,768-triangle ceiling. A single indirect batch by itself cannot seed a virtual-only view. Unavailable depth, no affordable occluders, an unbounded wind deformation in the page set, or a synchronous scratch allocation failure leaves the ordinary GPU cut intact. Only opaque mesh draws can seed depth. Later terrain, shadow, and transparent passes do not participate.

The [compute kernels](../web/gpu/geometry-jobs.wgsl) take the farthest depth over each block of 4, 8, 16, 32, 64, 128 and 256 pixels per side. Partial blocks repeat the final row and column. Clear samples contribute depth 1, so a hole anywhere in the tested region keeps the page. A projected page uses all eight transformed box corners, a floating-point error allowance and an extra pixel on each side. Eye or near-plane crossings and footprints needing more than 4 × 4 samples at the coarsest level remain eligible. Rejection requires every touched block to be strictly nearer than the nearest possible page depth, including a depth margin.

One 32-lane workgroup per batch checks the selected placements. A shared mask determines the surviving rank of each transform. The shader updates the indirect counts and compacts in place while preserving order, debug colors and motion IDs. It never substitutes a coarse parent for a hidden child. CPU streaming, cache admission and shadow views are unchanged.

* `gpuGeometryStats()` reports `hierarchicalZ` for the requested mode, `depthActive` for an encoded early pass and `depthSkip` for a bypass. `earlyCalls` and `earlyTriangleLimit` account separately for the extra depth work. The original primary draw and triangle counters retain their existing meaning.
* `depthBytes`, included in `workspaceBytes`, reports the reusable high-water allocation. Each 32 × 32 and 256 × 256 tile costs 85 floats. At 1,024 × 576 this takes 199,920 bytes. Storage is allocated on first use and released on disable or disposal.
* `readGpuGeometry()` reports `occluded` and `occludedTriangles` for rejections after detail selection. `visible` on a node still means that it intersects the frustum. A selected node removed by depth has `occluded: true` and `selected: false`. Add the two page or triangle counts to recover the pre-depth workload.

## Reproduce the checks

```sh
cargo test --locked --lib --features gpu_geometry virtual_geometry
```

The [hierarchical Z browser regression](../tests/gpu_geometry_hiz.mjs) builds a temporary Windward SDK with `gpu_geometry,upscale`. It runs two independent engines and compares every byte of the presentation and object/motion attachments. It checks per-candidate identity, parentage, hysteresis, masks and workload conservation. It covers ordinary and streamed occluders, a 180° cut, moving geometry, render-scale changes, temporal jitter, equal depth, an eye crossing, missing and refined pages, debug colors, and depth allocation refusal. One test exposes only the bottom-right pixel at 1,034 × 582.

```sh
node tests/gpu_geometry_hiz.mjs --hardware
node tests/gpu_geometry_hiz.mjs --hardware --benchmark
```

These commands use Playwright. Set `SCHWARTZ_PLAYWRIGHT` to its module entry and `CHROME_BIN` to a Chromium executable when using a nonstandard installation. Omit `--hardware` for software WebGPU. A positional path can supply an equivalent embedded SDK.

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

## Hierarchical Z measurements

The browser regression matched both attachments byte for byte in all 36 comparisons on an AMD RDNA 2 WebGPU adapter. A one-pixel slit kept 46 of 512 outcrop instances and preserved 386 exposed pixels. At the partially filled bottom-right tile, one visible pixel survived while the other 511 instances were rejected. A separate scene used one streamed outcrop to occlude 64 streamed headlands, then moved it behind them. All 64 returned on the next frame.

The timings below compare the same indirect renderer with depth culling off and on. These are controlled synthetic layouts using the real Windward archives. Each places 512 pinned roots in a 32 × 16 grid and moves a 12-triangle wall. Holding the resident set fixed isolates geometry work. Both paths use 1,024 × 576, quality 2 and no temporal jitter. Each browser launch warms up for 24 frames per case and measures 12 alternating pairs of 24-frame batches. Each entry is the median of three launch medians. Time includes CPU submission and draining the queue once per batch, divided by frame count. It excludes presentation and diagnostic readback.

| Fixture | Wall | Page triangles before | Page triangles after | Off, ms/frame | On, ms/frame | Change |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Outcrop | Full coverage | 326,656 | 0 | 1.348 | 1.227 | −9.0% |
| Outcrop | Partial coverage | 326,656 | 80,388 | 1.331 | 1.256 | −5.6% |
| Outcrop | Behind the grid | 326,656 | 326,656 | 1.383 | 1.429 | +3.3% |
| Outcrop | Outside the view | 326,656 | 326,656 | 1.375 | 1.371 | −0.3% |
| Headland | Full coverage | 1,389,568 | 0 | 1.583 | 1.244 | −21.4% |
| Headland | Partial coverage | 1,389,568 | 317,538 | 1.688 | 1.390 | −17.7% |
| Headland | Behind the grid | 1,389,568 | 1,389,568 | 1.781 | 1.867 | +4.8% |

With the wall in view, the early pass added one 12-triangle draw. When the wall left the view, the host skipped the prepass and all three extra compute dispatches. Open views with a wall behind the grid still paid for building the pyramid. This trade-off is why the extra pass defaults to off.

## Earlier frustum-only measurements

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
