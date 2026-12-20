# WebGPU render graph

The optional `render_graph` module reuses WebGPU render textures after their last consumer. A four-layer glass scene at 1920 × 1080 freed **32.63 MiB** of nominal render-target storage on AMD RDNA 2. Memory savings depend on resolution, enabled effects, active materials and capture pins. The module is off by default. WebGL 2 and native rendering keep their existing allocations.

## Use it

Build with `python3 build.py --compact --modules render_graph,transmission,cinematic,volumetrics,exposure,reflections,indirect` plus the modules your game uses. The graph requires only `webgpu` and its normal dependencies.

```js
const e = await createEngine(canvas, 0, {backend: "webgpu"})
e.setRenderGraph(true)
e.draw(0)
console.log(e.renderGraphStats())

// Keep this frame's main lighting for a capture.
e.setRenderGraph(true, [11])
e.draw(0)
// Read t11 now, then release the pin before the next ordinary frame.
e.setRenderGraph(true)
```

Call `setRenderGraph(false)` to restore one allocation per logical target. On a WebGL fallback the setter has no effect and `renderGraphStats().supported` is false. Use the counters **after** drawing. A change to the pin list affects the next draw. It cannot recover an intermediate from an earlier frame.

## Early passes and resource versions

The frame starts with the submitted frame and instance buffers and any pending texture, mesh or surface uploads. Updates to a single destination are grouped, with byte counts for the supplied top-level data. A replacement texture is recorded when the material set becomes available. These counts exclude generated mip levels, queue padding and driver copies. A visible-page table update can include GPU copies.

Geometry classification, indirect draw construction, early depth, occlusion and visibility IDs are ordered before the opaque draws that consume them. The graph records shadow tile uniforms, partial atlas loads, probe faces, mirrored geometry and lighting, horizon AO, surface relighting and transport replay. Atlas loads can import the previous frame. The main G-buffer and current mirror, indirect and depth resources require this frame's producers. A duplicate atlas tile could overwrite a dynamic offset even in two separate passes. The host rejects that update. It also checks for stale G-buffer inputs after horizon AO, invalid transport iterations and overlapping live images.

`renderGraphStats().prefix` lists these stages. Each `reads`, `loads` and `writes` list names a numeric texture slot or a logical buffer. A load consumes the preceding version of an output, including read-modify-write storage bindings. The `inputs` and `outputs` lists expose `{slot,version}` identifiers. Zero identifies an imported value. Positive versions increase within the current frame. The two lists have separate node indices. The lighting entry at the end of the prefix describes the same operation as program 3 at the start of the delayed list. Each delayed node's `prefixDeps` points into this frame's prefix. Its `prefixInputs` contains the corresponding resource versions, including zero for persistent data such as an unchanged shadow atlas. These external bindings are conservative when a shader can skip an optional sample. Reports are copies. Inspecting one does not change a cached plan.

Use `node tests/render_graph_unit.mjs` to inject malformed commands without a browser. `node tests/render_graph.mjs --hardware --prefix` compares the original and enabled paths for shadows, current and stored probe faces, virtual geometry, visibility resolve, a resize and disabled effects. Set `SCHWARTZ_GRAPH_EVIDENCE` to a private directory for presentation PNGs and a JSON report. Both previews show the same camera. The complete comparison includes motion, temporal colour, exposure and other inspectable attachments read from the GPU before PNG encoding.

## Batching consecutive writes

Enable pass batching separately from texture pooling. Both settings are off by default. This lets a game retain texture reuse on a device where combining passes takes longer.

```js
e.setRenderGraph(true)
e.setRenderGraphBatching(true)
e.draw(0)
const { merged, mergedAtlas, attachmentBytes } = e.renderGraphStats()
```

Adjacent tiles in one panel shadow atlas, directional shadow atlas or reflection probe can share a render pass. The primary terrain and plant continuations can also share the preceding opaque pass. Every tile retains its viewport, scissor, clear, dynamic uniform offset, bindings and draw order. A target change or independent clear closes the pass. There is still a single queue submission for the scene.

`merged` counts omitted pass boundaries. `mergedAtlas` counts the subset from atlas updates. The engine already counts the main G-buffer as one logical pass, so only atlas merges reduce its pass counter. `attachmentBytes` estimates one full store and one reload per omitted boundary, at four nominal bytes per pixel per attachment. This is separate from allocated storage. Tiling, compression and cache behaviour determine the actual external bandwidth.

### Choosing a mode on the target device

```sh
node tests/render_graph_unit.mjs
node tests/render_graph.mjs --hardware --prefix --timings
node tests/local_lighting_webgpu.mjs --hardware --graph --sector "$LOWER" --timings
node tests/geometry_residency.mjs --hardware --timings
```

Supply an unpacked Lower Sector scene containing `index.html` and `chunks/`. Its test requires all nine moving panel tiles in one pass and no updates on the static second draw. It checks presentation, resolved HDR and both temporal targets byte for byte, including four moving viewpoints. The optional `SCHWARTZ_GRAPH_EVIDENCE` directory receives matched PNGs of the initial street and a later route frame.

The 576 × 324 timing run moves the street camera on a closed loop. All nine panels alternate between positions 2 cm apart to dirty every tile. After 32 warm-up frames, the test measures four pairs of 64-frame loops, reversing order on every other pair. Both modes use the same graph, allocations and poses. Queue waits sit outside the synchronous CPU interval. No image readback occurs inside those loops.

The [comparison helper](../tests/render_policy.mjs) reports the median of each mode's per-loop CPU and GPU p95 times. The larger value is a bottleneck estimate. It does not measure end-to-end latency. For each adjacent pair it also subtracts the original loop’s larger p95 from the trial loop’s larger p95. A negative `paired.medianDeltaMs` favours the trial. A recommendation requires a lower overall estimate and wins in a strict majority of paired loops. A tie, unpaired loop, missing GPU timing or unequal sample count keeps the original path. Use the resulting `recommendation.enabled` on the tested device and workload. The [retained geometry table](gpu_geometry.md#retained-page-tables) is independently selectable.

## Lifetimes and inspection

The host records the submitted passes from main lighting through presentation. Opaque geometry, directional shadow pages, mirrors, probes, card relighting and radiosity updates execute earlier as usual. The host snapshots the borrowed Wasm draw lists for glass. It encodes the retained passes in their original order in the existing command buffer, without a GPU readback or a second queue submission.

Each write creates a new version of its attachment. Sampled inputs and loads refer to their latest earlier producers. The compiler checks those edges before removing any pass, including inactive diagnostic work. A pin requests the final version and all its dependencies. Pinning an effect that Rust did not submit reserves storage without synthesizing a result.

The reverse walk starts at presentation, final HDR, main lighting, explicit captures and every temporal, exposure or probe history write. Main lighting can also drive shadow feedback. Glass copies, auxiliary depth, particle draws and geometry stay in submission order. Relighting and radiosity always finish their submitted work before the graph. The graph imports the selected completed bounce atlas. Filtered probe histories can be wider than raw input when adaptive probes store extra metadata.

* Actor-ID and most other diagnostics use the exact lighting texel. If the sizes agree and no later blend writes HDR, WebGPU can expose t11 as read-only t19 and omit resolve. An explicit pin on either slot retains distinct images. Ambient occlusion and screen-space bounce still use resolve. The local radiance bounce view can use t11 directly.
* In a build without screen effects the simple resolve can return its input at low quality or while temporal history is active. The graph preserves the spatial filter on other frames.
* The diffuse, card coverage and relit-card diagnostics drop world gloss unless t58 is pinned. The reflection diagnostic keeps it. Every submitted probe history update survives the switch.
* Underwater the reflection shader cannot run. The graph can release the private reflection hierarchy and skip the world gloss pass. Pinning t58 retains its producer.

Only an explicit list of RGBA16F targets can share storage. Both dimensions must match. A sampled image remains live through its last consumer, so that consumer cannot write the same texture. Loading an attachment for blending is a separate dependency. Each transmissive layer also includes the copy from t19 to t45. Sampling the output, consuming a transient image before its first write or requesting stale exposure or filtered probes raises an error. Unfamiliar programs, unsupported flags and unknown history pairs select one allocation per logical target and replay all submitted work.

| Target | Post-frame readback |
| --- | --- |
| G-buffer t6–9, optional material t39 | Dedicated. No pin needed. The SDK's ordinary texture usage flags still apply. t8 supports readback, and `visibility_buffer` enables copies of t6 and t7. |
| Main lighting t11 | Pin for lighting comparisons. A nonzero debug view also retains t11. |
| HDR t19 | Preserved through the end of the frame. A read-only identity may share t11. |
| Temporal history t17, t18 | Both preserved after drawing. Only the current frame's write destination may host earlier data. The previous history remains readable until temporal resolve. |
| Indirect t10, fog t13, bloom t14–16, glass t45, meter t46, raw probes t55 and gloss t58 | Pin any that will be inspected. Unpinned slots may contain a later pass's result or a shared 1 × 1 placeholder. |
| Persistent mirrors, shadows, atlas textures, exposure t47–48, filtered probes t56–57 and radiosity t59–61 | Dedicated. Never assigned as temporary storage. |

At display resolution, t11 and t45 can successively occupy the current temporal destination. At reduced internal resolution they can share with each other while both display histories remain separate. The first bloom pass can use the completed fog texture. Up to eight compiled layouts retain compatible views and bind groups. Resizes, pin changes and host resource replacement invalidate affected state.

## Shared depth storage and per-pass memory

When virtual geometry occlusion and hierarchical reflections run together, they can use the same storage buffer. Occlusion builds maximum depths and consumes them before the opaque pass. Reflections then replace the contents with minima of the completed opaque depth. The bound geometry range has its exact byte length, even when the allocation is larger. A late hierarchy traversal can read the original maxima after presentation, so enabling that traversal keeps the buffers separate. A diagnostic can also request `setRenderGraph(true, ["pyramid"])` to retain the early workspace through the frame.

Disabling either feature, changing resolution or adding a pin releases the corresponding borrowed references. The reflection workspace has one owner. Only that owner destroys it. No reflection workspace is needed when the frame omits its consumer. Temporal, exposure and filtered probe pairs remain separate. Selected write destinations can still hold an earlier temporary value before the first history write. This reuse never extends across that write.

Read `renderGraphStats().memory` after a draw. The scope is render targets and these two depth workspaces only.

* `targetBytes` is the established deduplicated nominal render-target count. `buffers` lists the geometry and reflection workspace sizes, the allocation total, the savings and whether they shared storage.
* `allocatedBytes` combines target and workspace descriptors. `measuredDeviceBytes` is null. The host cannot measure the driver's private heaps or physical memory pressure from those descriptors.
* Each entry in `passes` lists the retained target bytes plus the physical sizes of active workspaces. Logical intervals include both endpoints. Persistent targets count throughout the frame. The first matching maximum is `peakPass`, with byte count `peakLiveBytes`. This peak describes simultaneous use. Allocations can survive after their contents expire.
* `culled` reports each omitted command and indicates whether it had no consumer or forwarded an earlier result. The browser test independently tracks buffer and texture creation and destruction.

Use `node tests/render_graph_unit.mjs` to test 128 combinations of histories, pins, glass and unused work, plus a simulated late traversal, resize and disposal. Run `node tests/render_graph.mjs --hardware --prefix` to compare pinned and pooled depth on hardware. Run `node tests/render_graph.mjs --hardware --extended` for four glass layers and a camera cut. Both runs can write matched PNGs and a per-pass report under `SCHWARTZ_GRAPH_EVIDENCE`. The timing, readback and memory instrumentation in the browser fixture is separate from the renderer.

## Measurements

`logicalBytes` counts target descriptors at their requested dimensions. `allocatedBytes` counts each distinct live target texture once, including private glass depth. The accounting uses 8 bytes per RGBA16F pixel and 4 for RGBA8 and nominal Depth24Plus. The totals exclude driver padding, pending destruction, swapchain, streamed textures, separate compute buffers and heaps. The browser test independently tracks `createTexture` and `destroy` calls.

| AMD RDNA 2, Vulkan | Separate bytes | Graph bytes | Saved bytes |
| --- | ---: | ---: | ---: |
| 1920 × 1080, glass, TAA, volumetrics and bloom | 145,156,624 | 110,942,224 | 34,214,400 |
| 384 × 216, same effects at 67% render scale | 3,337,360 | 3,021,712 | 315,648 |
| 576 × 324, Lower Sector street, nine panels and radiosity | 65,043,328 | 61,959,432 | 3,083,896 |

### Diagnostic and shaded frames

The Lightwell fixture runs at 640 × 360 on High with temporal reconstruction, adaptive probes and two diffuse transfers. Each row gives the median of three AMD RDNA 2 browser runs. Each run warmed both renderers for 16 frames and alternated their order over 64 measured pairs. CPU times cover synchronous frame submission. GPU timestamps span the frame from the first render pass through presentation. The arrow shows separate targets followed by the enabled graph.

| Lightwell view | Draws removed | Saved bytes | CPU ms | GPU ms |
| --- | ---: | ---: | ---: | ---: |
| Diffuse, gloss pinned for capture | 1 | 1,589,752 | 0.115 → 0.125 | 1.660 → 1.529 |
| Diffuse | 2 | 2,050,552 | 0.115 → 0.125 | 1.662 → 1.353 |
| Gloss | 1 | 1,589,752 | 0.130 → 0.135 | 1.664 → 1.531 |
| Shaded | 0 | 2,972,152 | 0.125 → 0.130 | 1.969 → 1.968 |

The diffuse diagnostic saved 18.6% GPU time in this scene. Pinning gloss restores its 320 × 180 RGBA16F image and its draw. The shaded view needed every pass. Its GPU time was effectively unchanged, with 0.005 ms additional median CPU time. Byte counts include allocated targets retained from the preceding glass fixture. The lean temporal test at 384 × 216 removed one resolve draw while preserving both temporal histories.

The four-layer glass test at 384 × 216 used 128 pairs per run. Median CPU time went from 0.185 to 0.210 ms with cached layouts and from 0.185 to 0.320 ms when forcing recompilation every frame. Steady GPU medians were 0.581 and 0.572 ms. These timings depend on workload and hardware.

`renderGraphStats()` also reports logical and physical target counts, `savedBytes`, compiled and reused plans, copied draw-list bytes, submitted tail `passes`, `pruned` passes, inactive slots and inclusive per-slot lifetimes. `physical` identifies the logical slot that owns a shared allocation in this plan. The main engine and profiler counters exclude pruned draws and passes.

`dependencies` lists the validated nodes in execution order. Each node contains the submitted command index `i`, program number, output `out`, sampled slots `reads`, attachment `load`, predecessor node indices `deps` and whether the result is needed (`keep`). The implicit t19 → t45 copies have index −1 and a null program. The list includes dropped work, so it can also explain why a pinned producer ran. `forwarded` lists read-only aliases. These keep their logical result without issuing a draw and share one lifetime with the source.

## Repeat the checks

Use a Chromium installation with Playwright, Cargo and the Wasm target available. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` for installations outside the normal search path.

```sh
node tests/render_graph.mjs
node tests/render_graph.mjs --lean
node tests/render_graph.mjs --hardware --timings --lightwell
node tests/render_graph.mjs --hardware --extended
node tests/local_lighting_webgpu.mjs --hardware --graph --sector /path/to/lower-sector
```

The first command uses SwiftShader. The hardware run checks byte-identical presentation, HDR, exposure, temporal histories and pinned captures across moving views, debug modes, toggles, odd sizes, quality changes, render scales and fallback. It also checks alias hazards, deliberately invalid commands, resource release and browser allocation counts. Timings alternate renderer order and wait for each queue outside the CPU interval. The lean build switches temporal accumulation and quality to check the spatial filter. The Lightwell option verifies both filtered histories, adaptive layouts, radiosity, diagnostics, optional gloss captures and the underwater branch on the real room. It also runs the [surface cache tests](card_gpu.md) with t11 and t55 pinned.

The extended run adds visibility-buffer rendering, radiosity, probes and other material and lighting modules. It switches hierarchical reflections and shadow feedback at a constant resolution to catch stale references to retired GPU buffers.

The optional Lower Sector check uses an unpacked showcase scene containing `index.html` and `chunks/`. It verifies every byte of t17, t18 and t19 against standalone allocations across six views and settings, including a camera cut and live changes to the light and reflection configuration.
