# Observe Lower Sector WebGPU passes

This diagnostic replays the [route](route.md) in the trusted release player. It runs separately from [the Unreal capture](ue_csv.md) and from frame-cadence measurements. No recompilation is required. Input, browser, adapter and output hashes identify each run.

## Archived baseline

Both 1,200-frame routes completed on the same AMD RDNA 2 WebGPU adapter under Chromium 155.0.8059.40. Each instrumented run matched its control's engine totals. All three raw end-frame hashes agreed per route across the control, observer and [independent replay](route.md). The observer recorded 41,667 timestamp pairs with 0 missing or invalid and 0 zero-duration. A concurrent CPU workload could affect scheduling. Treat this as a single diagnostic sample per route.

| Route and evidence | Render passes | Compute passes | Draw calls | Dispatch calls | Triangles reported by player |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Street](street-passes.json) · [control](street-control.json) | 20,720 | 1,200 | 156,765 | 1,200 | 245,347,663 |
| [Bridge](bridge-passes.json) · [control](bridge-control.json) | 18,547 | 1,200 | 134,936 | 1,200 | 238,642,071 |

The player includes each dispatch in its draw total. Its logical pass counts exactly match the number of submitted WebGPU render and compute passes on both paths. The table shows selected medians in milliseconds per active frame. The linked JSON reports every pass, including those that ran only on a few frames.

| Pass | Street median | Bridge median |
| --- | ---: | ---: |
| `mesh` | 8.546 | 10.182 |
| `screenProbe` | 5.295 | 5.834 |
| `resolve` | 4.591 | 5.737 |
| `lighting` | 3.542 | 4.713 |
| `probeFilter` | 2.606 | 2.527 |
| `indirect` | 1.979 | 2.446 |
| `worldGloss` | 1.308 | 1.479 |
| `temporal` | 1.306 | 1.771 |

## Reproduce

From the repository root, set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` as in the [input manifest](manifest.md). Stage the hosted Lower Sector scene directory, including its index, size table and chunks. The script starts a private loopback server and requests the Full material pack at 1920 × 1080 with WebGPU.

```sh
node benchmarks/Parity/test_pass_observer.mjs
RUN=$(mktemp -d)
scene=dist/site/scenes/lower-sector
runner=benchmarks/Parity/webgpu_passes.mjs
node "$runner" --site "$scene" --route street --control --out "$RUN/street-control.json"
node "$runner" --site "$scene" --route street --reference "$RUN/street-control.json" --out "$RUN/street-passes.json"
node "$runner" --site "$scene" --route street --counts-only --reference "$RUN/street-control.json" --out "$RUN/street-counts.json"
```

Use new output filenames outside the repository. Choose `--route bridge` for the held-out path. The default `--warmup 32` precedes the 1,200-frame route. An optional interval, for example `--start 400 --stop 480`, replays the full prefix, then measures frames 400 through 479. Use identical arguments in the control. The route steps at a fixed 1/60 s simulation interval, which makes no claim about display rate.

* **Control** uses ordinary device creation and no pass hooks. The runner validates camera poses, dimensions, draw statistics and the last image. A control contains only player counters and the image hash, with `passData` set to null. The observer compares the complete interval’s logical draw, triangle and pass totals plus the final texture hash when given `--reference`. Both runs use the independent replay's `readFrame` utility from `tests/webgpu_web.mjs` to copy the last GPU texture into a buffer. This final copy adds one submission outside the instrumented frame. This checks the end image, leaving the intervening pixels unchecked. A separate Canvas 2D pilot produced different hashes and was excluded. All four reports here hash direct texture bytes.
* **Counts** observes calls to command encoders in an isolated browser context. Every measured frame must submit exactly the one command buffer being tracked. Launch fails on an opaque render bundle, conflicting query writes or an exceeded pass budget. Counts describe API calls, including indirect commands whose eventual GPU argument can be zero.
* **Timestamps** additionally requests `timestamp-query` from the hardware adapter if available. Each existing pass receives two timestamp writes. A query resolve and a buffer copy are appended to the same encoder. Observation itself issues no additional render or compute passes or queue submissions. Four readback slots let queries drain at the replay’s regular queue waits. All timing resources are outside the shipped player.

Compare the observer report with its control and with the independent replay’s settings, input hashes and matching end frame if captured. Use your own replay telemetry for a different build, browser or device.

```sh
node benchmarks/Parity/check_passes.mjs "$RUN/street-control.json" "$RUN/street-passes.json" benchmarks/Parity/street-replay.json
# Check the archived pairs without running WebGPU
P=benchmarks/Parity
for route in street bridge
do
  node "$P/check_passes.mjs" "$P/$route-control.json" "$P/$route-passes.json" "$P/$route-replay.json"
done
```

## Interpretation

`count` reports render and compute pass invocations, draw calls and dispatch calls. Each group records the browser pass label and kind, number of frames with this label, total invocations, counts by API method and timestamp availability. The engine’s logical pass and draw counters may differ from actual WebGPU calls.

`activeFrameMs` describes the combined duration of a given label’s invocations on each frame **where it ran**. All invocations on a frame must have valid timestamps to include it in that timing distribution. The mean is arithmetic. Percentiles use nearest rank. Absolute ticks stay in 64-bit integers until subtraction. Equal nonzero endpoints yield a valid zero after clock quantisation. Missing or invalid ticks count as missing and never become zero. Without timestamps the command counts remain available and duration fields are null.

Observe the top-level timestamp status, the number of timed frames and counts of zero-duration samples before drawing conclusions. A pass can issue commands without changing the final image. Timing queries can change scheduling and CPU cost. Pass intervals exclude work outside the passes, and browser and Unreal labels cover different parts of their pipelines. Do not infer frame rate from their sum or compare individual durations between engines as if the work were identical.
