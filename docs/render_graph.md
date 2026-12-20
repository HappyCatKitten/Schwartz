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

## Lifetimes and inspection

The host records the submitted passes from main lighting through presentation. Opaque geometry, directional shadow pages, mirrors, probes, card relighting and radiosity updates execute earlier as usual. The host snapshots the borrowed Wasm draw lists for glass. It encodes the retained passes in their original order in the existing command buffer, without a GPU readback or a second queue submission.

The compiler walks backward from the final image, every persistent write, main lighting and any requested captures. For example, an actor-ID view needs neither three bloom passes nor atmospheric scattering or indirect light. An AO diagnostic still needs the indirect pass. A pin retains its requested producer and upstream dependencies. A pin on a disabled effect cannot cause the renderer to submit a missing pass.

Only an explicit list of RGBA16F targets can share storage. Both dimensions must match. A sampled image remains live through its last consumer, so that consumer cannot write the same texture. Loading an attachment for blending is a separate dependency. Each transmissive layer also includes the copy from t19 to t45. Invalid self-reads and missing transient producers raise an error. An unfamiliar tail program or an unsupported history layout selects one allocation per logical target and replays all submitted work.

| Target | Post-frame readback |
| --- | --- |
| G-buffer t6–9, optional material t39 | Dedicated. No pin needed. The SDK's ordinary texture usage flags still apply. t8 supports readback, and `visibility_buffer` enables copies of t6 and t7. |
| Main lighting t11 | Pin for lighting comparisons. A nonzero debug view also retains t11. |
| HDR t19 | Preserved through the end of the frame. |
| Temporal history t17, t18 | Both preserved after drawing. Only the current frame's write destination may host earlier data. The previous history remains readable until temporal resolve. |
| Indirect t10, fog t13, bloom t14–16, glass t45, meter t46, raw probes t55 and gloss t58 | Pin any that will be inspected. Unpinned slots may contain a later pass's result or a shared 1 × 1 placeholder. |
| Persistent mirrors, shadows, atlas textures, exposure t47–48, filtered probes t56–57 and radiosity t59–61 | Dedicated. Never assigned as temporary storage. |

At display resolution, t11 and t45 can successively occupy the current temporal destination. At reduced internal resolution they can share with each other while both display histories remain separate. The first bloom pass can use the completed fog texture. Up to eight compiled layouts retain compatible views and bind groups. Resizes, pin changes and host resource replacement invalidate affected state.

## Measurements

`logicalBytes` counts target descriptors at their requested dimensions. `allocatedBytes` counts each distinct live target texture once, including private glass depth. The accounting uses 8 bytes per RGBA16F pixel and 4 for RGBA8 and nominal Depth24Plus. The totals exclude driver padding, pending destruction, swapchain, streamed textures, separate compute buffers and heaps. The browser test independently tracks `createTexture` and `destroy` calls.

| AMD RDNA 2, Vulkan | Separate bytes | Graph bytes | Saved bytes |
| --- | ---: | ---: | ---: |
| 1920 × 1080, glass, TAA, volumetrics and bloom | 145,156,624 | 110,942,224 | 34,214,400 |
| 384 × 216, same effects at 67% render scale | 3,337,360 | 3,021,712 | 315,648 |
| 576 × 324, Lower Sector street, nine panels and radiosity | 65,043,328 | 61,959,432 | 3,083,896 |

In one 128-pair run at 384 × 216 with four overlapping glass layers, median CPU submission went from 0.190 to 0.205 ms. Both p95 values were 0.255 ms. Forcing a fresh compilation every frame moved median CPU time from 0.175 to 0.275 ms and p95 from 0.210 to 0.375 ms. GPU timestamp medians in the steady run were 0.568 and 0.554 ms, respectively. Timing varies with workload and device. Enable the graph for memory savings.

`renderGraphStats()` also reports logical and physical target counts, `savedBytes`, compiled and reused plans, copied draw-list bytes, submitted tail `passes`, `pruned` passes, inactive slots and inclusive per-slot lifetimes. `physical` identifies the logical slot that owns a shared allocation in this plan. The main engine and profiler counters exclude pruned draws and passes.

## Repeat the checks

Use a Chromium installation with Playwright, Cargo and the Wasm target available. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` for installations outside the normal search path.

```sh
node tests/render_graph.mjs
node tests/render_graph.mjs --hardware --timings --lightwell
node tests/render_graph.mjs --hardware --extended
node tests/local_lighting_webgpu.mjs --hardware --graph --sector /path/to/lower-sector
```

The first command uses SwiftShader. The hardware run checks byte-identical presentation, HDR, exposure, temporal histories and pinned captures across moving views, debug modes, toggles, odd sizes, quality changes, render scales and fallback. It also checks alias hazards, deliberately invalid commands, resource release and browser allocation counts. Timings alternate renderer order and wait for each queue outside the CPU interval. The Lightwell option cooks and runs the [surface cache tests](card_gpu.md) with t11 and t55 pinned.

The extended run adds visibility-buffer rendering, radiosity, probes and other material and lighting modules. It switches hierarchical reflections and shadow feedback at a constant resolution to catch stale references to retired GPU buffers.

The optional Lower Sector check uses an unpacked showcase scene containing `index.html` and `chunks/`. It verifies every byte of t17, t18 and t19 against standalone allocations across six views and settings, including a camera cut and live changes to the light and reflection configuration.
