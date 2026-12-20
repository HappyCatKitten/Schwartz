# Observe an UnrealGame frame

Use this check with the locally staged Linux Development game. It reads engine CPU timers, graphics-queue GPU timings, draw categories and RHI totals from an uncompressed Unreal CSV. It does not launch a game, require Unreal headers or contact a service.

## Capture

Record the executable, project, quality settings and adapter in the [input manifest](manifest.md). Add these arguments to the real game command for a fixed-clock replay. Keep the existing map and camera setup.

```sh
-UseFixedTimeStep -FixedSeed -FPS=60 \
-csvGpuStats -csvCompression=0 -csvCategories=RHI,DrawCall \
-csvCaptureFrames=300 -ExitAfterCsvProfiling
```

With a fixed step, every simulation tick advances the world by 1/60 s regardless of how long the machine spends drawing it. Ensure both engines use the same poses, cut frames, clock and sample count. Set the display limiter and frame cap independently, for example `r.VSync 0` and `t.MaxFPS 0` in the existing command list. Record any forced texture residency. Verify observed settings and camera transforms at checkpoints. A fixed seed does not force identical GPU sampling across engines.

* `-csvCaptureFrames` starts the capture at boot. Reserve enough lead-in and trailing rows to separate loading from steady rendering and let the rendering queue drain. For a manually triggered capture, omit the boot frame count and issue `CsvProfile Frames=300` once the view is ready.
* A diagnostic run can include `-csvExecCmds="70:getall PlayerCameraManager CameraCachePrivate,80:shot"`. Commands are keyed to the capture frame counter. Image readback, file writing and actor queries affect timing. Record pass costs on a separate replay without those commands. Remove any competing early quit.
* `-csvGpuStats` requests GPU scopes. The local Development run reported GPU scope timings and RHI counts. Some builds and drivers omit particular scopes. Keep async compute in its normal mode when reporting throughput. If a separate diagnostic disables it, label the difference.
* Wait for **Capture Ended** in the game log. Look for the new file under `Saved/Profiling/CSV`. The standalone staged binary here writes under `Engine/Saved/Profiling/CSV`. Keep the raw file private because its events and metadata can contain command lines and local paths.

## Summarise

From the repository root, provide one completed CSV and choose the range before inspecting the measured costs. This example analyses 180 rows, skipping 90 warm-up rows and leaving 30 trailing rows in a 300-row recording.

```sh
python3 -m unittest discover -s benchmarks/Parity -p test_ue_csv.py
python3 benchmarks/Parity/ue_csv.py "$PROFILE" --start 90 --stop 270 --hz 60 > timing.json
```

Rows are numbered from zero. The end is exclusive. The reader rejects an incomplete interval and a changing column order. It reads the final header for late-introduced stats, ignores metadata and event payloads, and stores a SHA-256 digest of the input. Summaries retain approved timing and draw-category names. Inspect the result before publishing. Retain all runs, including regressions and missing evidence.

## Read the evidence

| Field | Meaning |
| --- | --- |
| `frameMs` | Engine frame duration, worst row, p95, p99, frames over the selected budget, and frames above 50 ms. Throughput is 1,000 divided by the mean duration in milliseconds. Use a separate presentation trace to evaluate missed refreshes. |
| `timersMs` | Recorded game, render, RHI and GPU timers. Threads and queues overlap. Never add their durations. |
| `gpuMs` | Individual GPU scope measurements in milliseconds on the primary graphics queue. Other queues, overlap, timing resolution and unaccounted work limit coverage. Do not sum these or infer a pass was absent from a zero. |
| `drawCounts` | Draw calls attributed to each instrumented category. Compute dispatches and repeated passes are different units. |
| `rhiCounts` | Totals for reported draws and primitives. A triangle can contribute to multiple views or passes. |
| `featureEvidence` | Actual nonzero named scope or draw-category records for selected feature families. An empty list means no matching evidence. General shadow timings do not identify virtual shadow pages. A GPU label alone cannot establish per-mesh Nanite coverage or image quality. |

The reader includes explicit zeroes for scope timings and counts. Empty cells stay missing. A zero frame duration is treated as missing and a negative duration is rejected. Inspect the warning list and per-column coverage, especially close to capture boundaries. A nonzero timing on 30 rows establishes activity on those rows. It cannot count how many times a pass executed inside each row.

The 105-row private smoke profile exercised the parser on real data, including a large startup event, repeated header and trailing metadata. That run included screenshot commands and is excluded from throughput comparisons.
