# Meridian scale measurements

One WebGPU adapter handled **132 distinct airborne meshes under the constrained budget and 200 under both larger budgets**, with all of them visible over the streamed city. The largest steps that reported zero mesh admission limits were 24, 112 and 200 respectively. The 4,096-instance stress case reused one balloon and has a separate result.

[Plot data](scale-web.json) · [Per-launch counters and frame samples](scale-results.json) · [Full-resolution comparison](scale-gallery.json) · [Shared budgets](../../docs/stream_budget.md)

## Last measured step

Three Brave launches used WebGPU on AMD RDNA 2 integrated graphics, browser engine 155.0.8059.40. Every timing uses the same fixed 960 × 540 aerial view at quality 2. Streaming profiles change resource admission. They do not change output resolution. The table shows cumulative range responses and primary-view virtual triangles. Timing columns use milliseconds per held frame. Worst includes every late frame at that step across all launches.

| Profile | Workload | Visible balloons | Source triangles | Drawn triangles | Range bytes | Resident pages | Submit | Serial median | Serial p95 | Worst |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Constrained | District | 132 | 424,404 | 113,106 | 8,204,600 | 132 | 0.6 | 4.8 | 5.6 | 8.0 |
| Balanced | District | 200 | 644,284 | 221,810 | 18,058,571 | 464 | 0.7 | 5.1 | 7.3 | 16.6 |
| Quality | District | 200 | 644,284 | 463,018 | 24,916,980 | 638 | 1.0 | 7.1 | 9.2 | 14.6 |
| Constrained | Repeated prop | 4,096 | 10,141,696 | 2,768,896 | 428,078 | 3 | 1.8 | 8.3 | 9.7 | 30.7 |
| Balanced | Repeated prop | 4,096 | 10,141,696 | 2,768,896 | 428,078 | 3 | 2.0 | 8.7 | 10.9 | 30.2 |
| Quality | Repeated prop | 4,096 | 10,141,696 | 2,768,896 | 428,078 | 3 | 2.1 | 10.5 | 17.6 | 28.8 |

**District.** The original [Meridian world](../Partition/README.md) contains 575 cells, 57,629 detail placements and 2,949 proxies. Its 56 custom meshes contain 40,952 triangles across their unique slots. Summing those meshes over every source detail placement gives 32,230,664 triangles across the world. The engine requests only nearby cells. The test widens the detail radius from 96.8 m to 256 m while adding independently cooked [festival models](../../examples/meridian/scale.rs). The geometric test compares vertex positions without colour. The full city remains available through the same range source at every step.

- Constrained admitted 132 roots using 6,244,920 GPU bytes. The next root needed 52,224 bytes, exceeding the 6,291,456-byte limit. Its 40,200 response bytes are included. The previous 132 objects retained coverage. At 48 models this profile had already begun reducing requested detail.
- Balanced and Quality reached all 200 models. With 56 district slots, the fixture fills the runtime's 256 custom slots. This is the largest tested bank. Balanced first showed budget-limited refinement at 128 models. At 200, Balanced held 23,747,640 GPU mesh bytes and Quality held 33,403,992. Both held 30 detail cells with 3,045 actors and 1,261 proxies. Primary triangle totals including the world were 1,145,018 and 1,386,226. The highest constrained step drew 783,960 primary triangles.
- A zero admission-limit count means the renderer could execute the chosen screen-error policy. Coarser levels can still be appropriate. No frame-rate guarantee follows from an accepted root count.

**Repeated prop.** One 2,476-triangle source stays in three physical pages. The test grows a regular grid to the runtime's 4,096 actor capacity while the city's detail radius stays at 96 m. All three profiles drew the 676-triangle root per prop at the largest step. The three profiles shared that geometry workload. Changes in system load and scheduling can affect their times. The worst Quality median-of-launches p95 reached 17.6 ms at 4,096. The previous tested step, 2,048, measured 9.4 ms. This test exercises instance submission and coverage.

## How to read the measurements

**Frames.** The [browser workload](scale-run.mjs) creates a fresh engine and browser context per series. Cache contents persist as that series grows. The renderer waits for five consecutive quiet ticks before timing. Each step then records three rounds of 32 complete serial frames. It rejects growth in received asset bytes during the held rounds. Across 50 steps and three launches this gives 14,400 measured held draws. Median and nearest-rank p95 are calculated over 96 samples per launch, then the median is taken across launches. The sample arrays store integer microseconds. The browser clock is coarser than one microsecond. First and final stations can have different delays under shared-machine load.

**Time boundaries.** CPU submission covers the synchronous engine call, including JavaScript, Wasm and encoding. Serial time starts at the same instant and ends when the GPU queue drains. It includes CPU submission, browser scheduling and queue waits. Do not add these columns. The benchmark excludes display refresh and separate image and geometry readbacks. It provides no isolated GPU timestamp or worker latency. The tested SDK predates the optional delivery worker path.

**Loading.** Setup time covers incremental root mounts and actor creation at that step. The level and world directory were mounted before the first step. Settling time includes frame submission, closed-tick budget checks, asynchronous loopback HTTP delivery, page decoding and scheduling gaps. Loading-frame samples include the telemetry check and queue fence. The worst loading draw was 51.5 ms on Balanced repeated. Across the district steps the worst loading draws were 19.0, 29.6 and 39.9 ms. Across all held district steps the worst draws were 17.7, 16.6 and 24.1 ms. The raw report retains those observations even when they fall outside the final station.

**Bytes.** HTTP counters cover successful 206 body bytes including partition metadata, pinned mesh roots and detail. The Node server checks the independent reader totals. The 896,252-byte SDK, 3,980,956-byte level, harness and headers are excluded. The gallery is a separate run. Residency tracks cache payloads from the shared policy. GPU framebuffers, the ordinary district meshes and other runtime allocations are outside that policy. The report lists traversal workspace, peak streaming allocations and Wasm heap size separately.

**Visibility.** Each station checks the final object-ID attachment and the grouped GPU traversal readback. The selected virtual count comes from the actual indirect command counts. The total primary count replaces the planner's virtual triangle limit with those actual triangles. Final frames had no active traversal fallback. The cumulative fallback counter reached one in each repeated series during growth. The plot's traversal byte field measures the cumulative readback delta during that step, including loading ticks. The raw evidence retains the counts, masks summary, proposals, fallbacks and timings. It does not time the traversal shader separately.

**Images.** The measured 24-balloon pair compares pinned roots with the tier's normal streaming policy. Each matched capture and each largest-step frame had the same hash across launches. A separate gallery pass uses quality 3, 1920 × 1080, 24 temporal draws and the same camera. The two images retain all 24 IDs and increase virtual triangles from 20,226 to 75,780. Gallery image paths refer to the reproduction output.

## Reproduce

Use the repository's Rust and Wasm build environment with Python 3.11 or newer, modern Node, Playwright and a hardware WebGPU browser. Set `SCHWARTZ_PLAYWRIGHT` and `CHROME_BIN` if needed. Start from the repository root with new output directories. Run each browser in isolation.

```bash
cargo test --release --no-default-features --features partition,levels,clusters --example meridian
node --test tests/scale.mjs
bash benchmarks/Hierarchy/scale-build.sh /tmp/meridian-scale
runner=(node benchmarks/Hierarchy/scale.mjs --dir /tmp/meridian-scale --sdk /tmp/meridian-scale/scale-sdk.mjs)
"${runner[@]}" --cpu --out /tmp/scale-preflight
for n in 1 2 3; do
  "${runner[@]}" --hardware --out "/tmp/scale-run-$n"
done
"${runner[@]}" --hardware --gallery --out /tmp/scale-gallery
python3 benchmarks/Hierarchy/scale_results.py /tmp/scale-run-{1,2,3} \
    --gallery /tmp/scale-gallery --out /tmp/scale-reports
```

The measured SDK came from the integrated engine at `cd21456`. The builds and frame hashes in the files identify that run. Newer engine revisions can change the results. The untimed CPU preflight runs Wasm with inert GPU imports and real HTTP ranges. The optional `--quick --profile balanced` hardware run checks four stations. Neither qualifies for the published aggregate. Run `python3 benchmarks/Hierarchy/scale_results.py` without arguments to verify the checked-in plot against the per-launch evidence.
