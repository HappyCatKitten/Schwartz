# Lower Sector surface lighting

See [asynchronous surface loading](async.md) for controlled stalls, profiling and pixel comparisons during a scene change.

See [renderer recovery](recovery.md) for restoring a Lightwell view after WebGPU device loss and WebGL 2 context loss.

See the [follow-up trial](transfers.md) for additional light bounces, moving lamps, adaptive probes and render-target reuse on WebGPU and WebGL 2.

This run switches [screen probes and off-camera reflection rays](../../docs/surface_cache.md) together in an imported scene. The camera, lights, materials, weather, CPU radiance field and baked maps stay fixed. All numbers below come from [one local run](lower.json) on AMD Radeon integrated graphics, RADV Rembrandt with ANGLE Vulkan, in a headless Chromium browser. Times are milliseconds per frame, excluding display and network time.

| Profile | Camera | Size | Previous | With cache | Extra | Changed pixels |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Compact | Street, day | 960 × 540 | 5.878 | 7.428 | 1.550 | 20.35% |
| Compact | Bridge, day | 960 × 540 | 6.075 | 7.859 | 1.784 | 25.18% |
| Compact | Tour, night | 960 × 450 | 5.803 | 7.269 | 1.466 | 3.93% |
| Full | Street, day | 960 × 540 | 6.856 | 9.000 | 2.144 | 20.93% |
| Full | Bridge, day | 960 × 540 | 7.119 | 9.934 | 2.815 | 25.77% |
| Full | Tour, night | 960 × 450 | 7.622 | 9.931 | 2.309 | 3.91% |

Changed pixels have an absolute difference of at least three 8-bit levels in one RGB channel. The test checks that mean absolute change exceeds repeated capture noise in both configurations. A larger change is not a quality score.

[Build a hosted Lower Sector](../../examples/showcase/REBUILD.md), set up [Playwright](../../tests/showcase/README.md) and run the following command at the repository root.

```sh
node tests/showcase/check.mjs --site dist/site --profile both --out dist/lighting \
  --mode baseline --cards --batches 6 --checkpoint 16 --png --no-isolation
```

The [harness](../../tests/showcase/cards.mjs) warms for 16 frames after each switch. Six paired rounds alternate the order. The table uses the median of six batches for each path. Each batch draws 16 fixed-clock frames then drains GPU work with one pixel readback. The night tour stops at 1.2 s. The test also checks each diagnostic, verifies that steady frames reuse the cache and counts one relight for a lamp edit and one for its removal.

The timing measures throughput for settled frames, including CPU submission and the GPU wait. Startup, the first light update, large lighting edits and presentation can change the cost. These measurements do not establish frame rates on other hardware.
