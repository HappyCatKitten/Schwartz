# When fewer passes help

In Lower Sector nine rectangular lights wrote their shadow tiles in **one WebGPU pass**. The previous loop opened a pass per light. Each tile still gets the same viewport, clipping rectangle and clear. The queue receives one scene submission in either case. All ten camera and lighting checks matched, byte for byte, in the final image, resolved HDR colour and both temporal targets. On the unchanged second draw neither mode regenerated any tiles.

At 1920 × 1080, pooling saved 34,219,000 nominal bytes for the checked frames. Removing eight pass boundaries avoids up to 150,994,944 nominal bytes of attachment stores and loads per complete refresh. These figures describe the descriptors and command sequence. We did not measure physical VRAM or memory traffic.

## Moving lights in Lower Sector

A 64-pose loop moves the camera and offsets all nine lights by one centimetre on alternating sides of their resting heights. Every timed draw must refresh all nine tiles. After 32 warm-ups, four balanced pairs run the loop with batching on and off in alternating order. Both timed paths have pooling enabled. We also compare pixels with the entire graph disabled outside the timed interval. Each row gives the median of four per-loop 95th percentiles in milliseconds. One GPU queue wait follows each timed draw, outside the CPU submission interval. These are isolated stage timings, not display frame rates.

| Render size | CPU separate → batched | GPU separate → batched | Pairs won |
| --- | ---: | ---: | ---: |
| 1920 × 1080 | 9.25 → 9.80 | 72.62 → 72.47 | 2 / 4 |
| 1920 × 1080 repeat | 8.20 → 8.30 | 70.01 → 69.49 | 3 / 4 |
| 576 × 324 | 5.95 → 5.85 | 11.88 → 12.42 | 0 / 4 |

The repeat gains about half a millisecond on the GPU at full resolution. The effect reverses at the smaller size. Keep the default separate passes on this machine. A preliminary 576 × 324 run during other GPU activity reported 30.08 → 25.58 ms and is retained in the [data](batching.json) for transparency. It was excluded from the decision.

## Geometry uploads

The Rust planner can now retain the admitted pages, node hierarchy and batches. The browser only updates changed placement ranges. Camera, visibility, indirect dispatch and final drawing still use the current frame. The test measures actual writes to the three geometry tables. It also checks the final colour, selection, draw commands and, when available, motion and triangle IDs against a full rebuild on each frame. It compared 62,668,800 bytes per run without a mismatch.

| Workload, 640 × 360 | Frames checked | Upload bytes, rebuilt → retained | GPU p95 in first run | GPU p95 in repeat | Pairs won |
| --- | ---: | ---: | ---: | ---: | ---: |
| Windward | 5 | 117,280 → 0 | 1.38 → 1.41 | 3.55 → 2.49 | 3 / 4 |
| 512 repeated placements | 8 | 1,521,664 → 114,688 | 2.93 → 1.80 | 5.19 → 2.26 | 4 / 4 |
| Same grid, visibility shading | 5 | 951,040 → 65,536 | 2.62 → 2.46 | 2.52 → 2.56 | 2 / 4 |

Each timing run contains two pairs of 48 measured frames with 12 warm-ups per block. The repeated grid with ordinary shading won every pair. Its CPU p95 fell from 1.27 to 0.86 ms in the first run and from 1.51 to 0.94 ms in the repeat. Retention helps here. The other results justify keeping it opt-in and testing a representative scene on the intended device. The grid is a stress test with an opaque blue wall occluding part of the grid. It does not represent a full city.

## Reproduce

Use a WebGPU browser with hardware timestamps. These captures used Linux, Chromium, Vulkan and an AMD RDNA 2 integrated GPU. Run the tests from the project root. Supply the unpacked Lower Sector scene, including its chunks.

```sh
export SCHWARTZ_GRAPH_EVIDENCE="$PWD/dist/measurements"
node tests/render_graph_unit.mjs
node tests/render_graph.mjs --hardware --prefix --timings
node tests/local_lighting_webgpu.mjs --hardware --graph --sector "$LOWER" --timings --hd
node tests/geometry_residency.mjs --hardware --timings
```

Choose a separate evidence folder and omit `--hd` to measure the smaller size. [Pair selection](../../tests/render_policy.mjs) compares the larger of CPU and GPU p95 for each loop. Incomplete timestamps, ties and minority wins leave the original mode selected. We require repeatable results before recommending a new default. The [graph](../../docs/render_graph.md) and [geometry](../../docs/gpu_geometry.md) options are independent.
