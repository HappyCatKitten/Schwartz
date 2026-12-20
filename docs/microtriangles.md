# Hybrid WebGPU rasterization

`microtriangles` is an experimental path for rigid, opaque [virtual geometry](gpu_geometry.md). It uses compute to decide coverage for very small triangles, hardware triangle rasterization for other cases, and the same [visibility-buffer material resolve](visibility_buffer.md) for both. It defaults to off. Use the indexed path or hardware visibility for ordinary games unless measurements on the target device support enabling it.

## Running it

```sh
python3 build.py --game games/windward/game.toml \
    --modules microtriangles,upscale,textures,texture_stream,shadows \
    --sdk-only --compact --sdk dist/micro.mjs
```

Once the engine has mounted mesh archives, enable both optional stages. Hierarchical Z remains an independent choice.

```js
game.setGpuGeometry(true, true)
game.setVisibilityBuffer(true)
game.setMicroTriangles(true)
game.draw(0)
console.log(game.microTriangleStats())
const report = await game.readMicroTriangles()
if (report) console.log(report.triangles, report.hardware, report.pixels)
game.setMicroTriangles(false)
```

* `microTriangleStats()` synchronously reports the mode, whether this frame used it, the bypass reason, additional GPU workspace, triangle upper bound and depth-pass costs. `indirectCalls` counts the two final ID draws, which can include empty lists. The normal engine counters continue to describe the original submitted page commands. `depthCalls` includes the extra streamed depth draw and any replayed direct batches.
* `readMicroTriangles()` copies 80 bytes on explicit request. It returns `null` for an inactive pass. The submitted `triangles` total equals `hardware + uncovered + hidden + pixels`. Hardware triangles include clipped, large, uncertain and multi-sample cases plus `depthFallback` triangles. `uncovered` counts proven empty triangles. `hidden` counts accepted software candidates that lost the depth test, and `pixels` counts winning software samples. Normal rendering does not wait for these counters.
* Disabling either visibility or compute releases its compute workspace. The module depends on `visibility_buffer`. Builds with imported `surfaces` omit the compute shaders and controller because alpha-tested coverage needs the material pass. Hardware visibility remains available there. WebGL and native builds keep their ordinary paths.

## What runs on the GPU

The [controller](../web/microtriangles.js) submits five [compute kernels](../web/gpu/microtriangles.wgsl) and a depth check. The CPU never expands the triangles or reads the selected list during rendering.

1. The planner consumes the indirect arguments **after** detail selection and any hierarchical Z rejections. A prefix scan allocates spans of up to 64 triangles per compacted instance. The GPU writes its own workgroup count for later dispatches.
2. Each lane projects one triangle. Clip-plane crossings, very small clip W, extents above 2.5 pixels along either axis, uncertain edges and triangles covering multiple samples remain conventional. The coverage test expands each projected coordinate by a sixteenth of a pixel plus a projection margin. It bounds the perturbation of both endpoints in each edge determinant. A center is accepted only when all three signs agree outside those bounds. Opposing signs prove a miss. Ambiguous cases retain the device's edge rules.
3. For single covered samples, compute interpolates projected depth and uses two 32-bit atomic maxima on reversed float bits to find the closest and second-closest depths. Positive normalized depth has a monotonic bit representation. Every displaced winner competes for second place. The eventual owner comes from an immutable triangle record, so there is no race between writing a depth and its ID.
4. A temporary hardware depth pass covers retained triangles and the direct solids due later. Accepted triangles span at most 0.000030 in normalized depth. A hardware overlap within 0.000035 or a second software depth within 0.000070 sends the contenders back to hardware. With direct draws present, candidates behind the scratch depth also return to hardware to preserve the underlying streamed IDs. Two final kernels scan the remaining masks and scatter the hardware triangles in original order for exact depth ties.
5. The hardware list draws triangles. A point-list draw copies the unique software winners to their pixel centers with the computed depth and original page, row and triangle IDs. Both use the same depth and identity attachment, followed by one material resolve. This keeps lighting, temporal motion IDs, debug coloring and texture gradients on the regular path.

The host caps each of the planned and direct depth workloads at 2,097,152 triangles, direct batches at 4,096 and compute workspace at 96 MiB. A device with insufficient storage bindings, vertex animation, a limit overrun or synchronous setup failure keeps hardware visibility. Failure of visibility setup itself retains the indexed path. These limits apply to single-sample primary depth. Shadow passes and other views are unchanged.

## Regression and timings

The [three-path raster comparison](../benchmarks/Hierarchy/raster.md) includes cutout foliage, controls for material cost and draw order, and a conservative opt-in game policy. No measured workload justified enabling hybrid compute. SwiftShader verified the indexed fallback as a software adapter.

The [offline browser harness](../tests/visibility_buffer.mjs) builds a temporary Windward SDK when no path is supplied. See [the visibility test setup](visibility_buffer.md#reproduce-the-checks) for browser options. Run each comparison from the repository root.

```sh
node tests/visibility_buffer.mjs --microtriangles
node tests/visibility_buffer.mjs --microtriangles --hardware --benchmark dist/micro.mjs
node tests/visibility_buffer.mjs --microtriangles --classic --hardware --benchmark dist/micro.mjs
```

All 34 paired captures passed with both AMD RDNA 2 and SwiftShader against hardware visibility. The hybrid stage ran in 29 pairs, with five intentional bypass checks. The tests compared every raw ID word and all three material, normal and motion attachment bytes on active frames. They also copied the generated point list and verified every software winner reached the correct pixel exactly once. Cases included moving subpixel geometry, identical-depth instances, near-plane crossings, occlusion, camera cuts, streamed UV shading, page replacement and changing resolution.

The AMD run matched all IDs and G-buffer bytes, including 15,687 software samples across the active frames. Computed and hardware depth interpolation can round differently. The largest frame RMS difference in the final RGB image was 0.042 on the 0–255 scale on AMD and 0.064 on SwiftShader. Peak channel differences reached 28 and 30 respectively. A separate set of 34 comparisons against classic indexed rendering passed on AMD with exact object and motion tags. Maximum frame RGB RMS was 0.418, including the [visibility resolve's interpolation error](visibility_buffer.md#reproduce-the-checks).

The table uses headless AMD WebGPU at 768 × 432, quality 2, shadows on, no jitter, and no depth hierarchy during timing. Each comparison took the median of three browser launches. Each launch warmed both paths for 12 frames and measured eight alternating pairs of 12-frame batches. Time per frame includes CPU submission and waiting for the GPU once per batch. Diagnostic reads and display refresh are excluded. The two hybrid columns come from separate paired runs.

| Scene | Indexed ms | Hybrid ms | Hardware visibility ms | Hybrid ms | Change from hardware visibility |
| --- | ---: | ---: | ---: | ---: | ---: |
| Windward roots | 0.608 | 1.000 | 0.708 | 0.963 | +35.9% |
| Windward streamed | 0.833 | 1.392 | 0.892 | 1.404 | +57.5% |
| 220 exposed outcrops | 0.892 | 1.383 | 0.979 | 1.404 | +43.4% |
| 16 textured layers | 1.142 | 0.888 | 0.654 | 0.875 | +33.8% |
| 512 small outcrops | 1.188 | 1.929 | 1.317 | 1.938 | +47.2% |
| 512 small headlands | 0.983 | 1.983 | 1.275 | 1.975 | +54.9% |

In the densest headland case the GPU classified 1,389,568 submitted triangles. It proved 1,173,989 empty and 167 hidden, exported 2,914 winning pixels and retained 212,498 triangles for hardware. The compute workspace reached 36,831,328 bytes. Even here, the extra depth pass, classification and list construction cost more than hardware visibility alone. Heavy overdraw benefited from deferred material shading, with the hardware-only visibility path fastest in that case.
