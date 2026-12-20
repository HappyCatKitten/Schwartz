# Which passes actually ran

[WebGPU observer](webgpu_passes.md) · [Unreal CSV reader](ue_csv.md) · [Camera checks](motion.md) · [Colour controls](colour-check.md)

Each route used 1,200 fixed simulation ticks at 1920 × 1080 on one Linux computer with AMD integrated graphics. The browser and the packaged game were run separately. The host was shared and other work could contend for CPU, RAM, storage and graphics resources. Each number below describes a single run.

## Packaged game

| Measured interval | [Street](street-ue-timing.json) | [Bridge](bridge-ue-timing.json) |
| --- | ---: | ---: |
| Median engine frame time | 45.35 ms | 43.99 ms |
| 95th percentile engine frame time | 56.01 ms | 50.33 ms |
| Longest frame | 105.78 ms | 128.50 ms |
| Median GPU time | 44.19 ms | 42.64 ms |
| Frames above the 60 Hz budget | 1,199 | 1,200 |

The game was a Development runtime in Vulkan offscreen mode with texture streaming on. The timing runs omit screenshots and actor queries. Each report includes rows 91 through 1,290 and retains null values for any missing timing samples. Simulation advances 1/60 s per tick regardless of wall time. Neither run measures monitor presentation.

Named GPU scopes with positive times include Lumen scene updates, screen probes, reflections, shadow depths, shadow projection and temporal super resolution. The Lumen scene lighting scope reports zero on this graphics queue. Other queues and asynchronous work can be absent. The profiler did not isolate virtual shadow work, and none of the 90 original level meshes enable Nanite. Generic shadow scopes alone cannot establish virtual shadow page activity. No missing shader errors appeared in the two verified runs. Each camera verification run logged three Vulkan unfreed-buffer warnings on shutdown.

## Browser

| Submitted work | [Street](street-passes.json) | [Bridge](bridge-passes.json) |
| --- | ---: | ---: |
| Render passes | 20,720 | 18,547 |
| Compute passes | 1,200 | 1,200 |
| Draw calls | 156,765 | 134,936 |
| Dispatches | 1,200 | 1,200 |
| Median mesh time | 8.55 ms | 10.18 ms |
| Median screen probe time | 5.30 ms | 5.83 ms |
| Median resolve time | 4.59 ms | 5.74 ms |

All 41,667 pass timestamps were available. Each instrumented run matched its own uninstrumented control and the independent replay in final-frame bytes. Per-pass medians are conditional on that pass running. Do not add them or equate them to the Unreal GPU scopes. The instrumentation adds work. The separate [serial run](route.md#timing) waits for every draw to complete. Its results cannot be ranked against the pipelined game.

## Reproduction

Run the [packaged sequences](sequences.md) in timed mode with no screenshots, then use the CSV path printed by the tool. A separate [WebGPU run](webgpu_passes.md) collects pass observations. Keep both sets of raw captures private. The public reports omit filenames, hardware serials and console events.

```sh
python3 benchmarks/Parity/ue_csv.py "$PROFILE" --start 91 --stop 1291 --trace
```
