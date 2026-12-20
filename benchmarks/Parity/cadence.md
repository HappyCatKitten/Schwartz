# Browser throughput and animation cadence

Use the [same two routes](route.md), lamp commands, quality settings and fixed 1/60 s simulation steps in separate browser processes. Every run inspects its actual hardware adapter, warms the initial pose, checks every camera and draw, then validates the final scene. The script excludes both RGBA validation probes, one before and one after the route, from its clocks.

## Reproduce

From the repository root, set `SITE` to a trusted local copy of the hosted showcase. Supply absolute `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` paths as in the [replay guide](route.md). Use one empty output directory per trial. Keep the hardware idle and alternate run order across repeats.

```bash
P=benchmarks/Parity
RUN=$(mktemp -d)
node --test "$P/test_cadence.mjs"
for route in street bridge
do
  for mode in queued raf
  do
    node "$P/replay.mjs" --site "$SITE/scenes/lower-sector" --out "$RUN" \
      --route "$route" --sustained "$mode"
  done
done
```

Defaults are WebGPU, Full, 1920 × 1080, 32 warm-up frames and 1,200 measured frames. For a smoke test append `--width 960 --until 23`. Never incorporate that shorter trial into an HD summary. The existing `--timings` collects deliberately serialized frame latency. Record it separately. The optional `--headed` launches a window for the selected sustained mode when a desktop is available. Label windowed and headless results separately.

## Read the results

Each file includes the source player and camera route SHA-256 values, browser version, adapter, settings, per-frame measurements in milliseconds and per-run summaries. The before probe reads the last warm-up draw. The after probe refreshes the last camera with one zero-delta draw outside the timed interval. Both have SHA-256 and colour-distribution checks. They detect blank output and are not matched before/after feature images. The first and last poses can be different.

| Measurement | Interpretation |
| --- | --- |
| `submitMs` | Host wall time around one full engine submission, including camera changes, actor updates, WebAssembly and browser calls. It can include driver back-pressure. |
| `queued.json` | The real canvas is detached before warm-up. The script submits eight draws per batch and waits for queue completion once per batch. Set `--batch 2` through `--batch 32` to test other depths. A short tail is included. |
| `queuedFramesPerSecond` | Number of draws divided by wall time, including submission, cheap integrity checks and all batch waits, with no animation callbacks in the measured interval. This measures throughput. |
| `batchMeanMsPerFrame` | Distribution of batch averages, one sample per batch. The last batch can be shorter. Its percentiles cannot quantify individual-frame hitches. |
| `raf.json` | The visible canvas remains attached at the requested size. The script issues one draw per requestAnimationFrame callback, without waiting between frames. The final callback closes the last interval. |
| `rafIntervalMs` and `callbackIntervalMs` | Spacing of browser animation timestamps and spacing of actual callback execution respectively. `callbackHz` is based on observed callback execution. |
| `estimatedSkippedCallbacks` | Estimated skipped animation slots from gaps compared with the median of 24 idle intervals. The estimate is withheld if the idle p95 exceeds the stability bound. It does not measure physical display refreshes. |
| `frameCompletionMs` | WebGPU only. Time from submission start until JavaScript observes asynchronous queue completion. This includes earlier work and browser scheduling. It cannot isolate GPU execution. |
| `elapsedMs` | Wall time through the final queue drain. In callback mode it also includes the trailing animation callback. |

Percentiles use nearest ranks. Worst indices are zero-based in the respective series. Keep cold load, compilation, media encoding and screenshot comparisons separate. Do not equate browser callback rates with presentation or infer a speed advantage over another engine from different workloads.
