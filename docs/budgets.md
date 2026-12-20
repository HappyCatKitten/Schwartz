# Profiling and game budgets

A game can limit its resolved modules, packaged sizes and runtime work in a `[budget]` table. The packager checks what it can measure and records the result in its JSON report. The optional `profiling` module adds a browser recorder. A separate command checks both reports against the original manifest, so changing a limit in a browser session cannot relax a release check.

To limit how much each cache can admit during a frame, enable [shared streaming budgets](stream_budget.md).

## Run the Highline example

Start at the repository root with Python 3.11+, Rust and the Wasm target installed. The [example manifest](../tests/budgets_highline.toml) sets a 260,000-byte SDK limit and records 90 frames of a moving camera.

```sh
python3 build.py --game tests/budgets_highline.toml --plan
python3 build.py --game tests/budgets_highline.toml --compact --sdk-only \
  --sdk dist/profile/highline.mjs --report dist/profile/build.json
cp tests/profile_web.mjs dist/profile/
printf '<!doctype html><title>Highline profile</title>\n' > dist/profile/index.html
python3 tools/serve.py dist/profile --port 8000
```

Open [the test host](http://127.0.0.1:8000/) in a WebGL 2 browser. In its developer console run the following. The test warms up eight draws, renders 96 at 640 × 360, checks the most recent 90 against live engine counters and returns a report. It also checks timer cleanup, disabled GPU timing and a deliberate budget failure in a separate recording.

```js
const sdk = await import("./highline.mjs");
const {verifyProfile} = await import("./profile_web.mjs");
const report = await verifyProfile(sdk);
console.table(report.metrics);
console.table(report.budget.checks);
function downloadProfile(result) {
    const file = new Blob([JSON.stringify(result)], {type:"application/json"});
    const link = document.createElement("a");
    link.href = URL.createObjectURL(file);
    link.download = "profile.json";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
downloadProfile(report);
```

Save the download as `dist/profile/profile.json` or substitute its path below. The checker recomputes percentiles and peaks from raw retained frames. It compares module lists, checks frame numbering and rejects incomplete windows. It uses the manifest as its source of limits, ignoring cached verdicts.

```sh
python3 tools/budgets.py --game tests/budgets_highline.toml \
  --build dist/profile/build.json --profile dist/profile/profile.json
```

The strict checker exits **0** for a pass, **1** for an exceeded or unavailable measurement, and **2** for malformed input. Use only `--build` if the manifest has just build limits, or only `--profile` if it has just runtime limits. Use reports from the same package and run the same scene, camera path, quality and resolution for comparisons. Matching module lists alone cannot identify a game or device uniquely.

## Choose a budget

A small manifest may use just a few limits. Paths are relative to the manifest.

```toml
[game]
level = "mini.scw"

[engine]
modules = ["gameplay", "profiling"]

[budget]
modules = 8
forbid_modules = ["worlds"]
embedded_wasm_bytes = 120000
sdk_bytes = 260000
min_frames = 90
cpu_ms_p95 = 16.67
triangles = 70000
wasm_memory_bytes = 8388608
```

All numeric limits are inclusive maxima except `min_frames` and `min_gpu_samples`, which are inclusive minima. Durations accept fractional milliseconds. Counts and bytes use nonnegative integers. Unknown names, duplicate module names, contradictory requirements and non-finite numbers are errors. An absent or empty table adds no budget to the build report.

| Build key | Measurement |
| --- | --- |
| `modules` | Count of unique modules after dependency resolution, including feature groups. The native `desktop` adapter is separate. |
| `require_modules`, `forbid_modules` | Lists of module names checked against that same resolved set. These checks do not select modules. |
| `wasm_bytes` | Compiled Wasm file size. |
| `embedded_wasm_bytes` | Wasm payload before base64 encoding, after optional `--compact` gzip. |
| `host_js_bytes`, `sdk_host_js_bytes` | UTF-8 bytes in the selected runtime scripts before embedding the payload. `host_js_bytes` follows the SDK host for `--sdk-only`. |
| `sdk_bytes`, `html_bytes`, `native_bytes` | Size of the corresponding output file including embedded payloads. External page files are counted separately. |
| `webp_layers`, `webp_bytes` | Layer count and total encoded WebP size. |
| `paged_bytes`, `initial_bytes` | Sum of all attached mesh, texture and partition payload sizes, or just the initial directories, roots and proxies respectively. Counted once per attachment. These describe logical assets. An inline build carries the entire asset even if little detail is immediately resident. |

`build.py --plan` and `--explain` enforce all known limits before compilation. `--plan` includes the check table. Both accept `--report`. A build writes its report before exiting with an error on exceeded limits. Generated files may already exist, so deploy only after a successful exit. Unbuilt targets and runtime limits show `deferred`. The strict checker treats missing evidence as `unavailable`. A native build can enforce size and module limits. The browser recorder supports WebGL 2 and WebGPU.

The build step never turns on profiling implicitly. Include `profiling` in the modules used for capture. Remove it to omit the browser recorder, SDK methods and draw hooks. The existing dashboard and [CPU-only Wasm benchmark](../tools/profile.mjs) remain independent.

## Record your own game

Create a normal SDK instance and drive your existing draw loop. The defaults are 240 retained frames and GPU timing enabled when available. Start after warm-up if steady-state costs are the target. For startup and streaming peaks, start before the camera moves or before mounting new assets.

```js
engine.startProfile({
    capacity: 300,
    gpu: true,
    budget: {min_frames: 300, draw_calls: 160}
});
// Run the game's normal draw loop here.
const snapshot = engine.profileReport();
console.table(snapshot.budget.checks);
const result = engine.stopProfile();
downloadProfile(result);
```

`budget` overrides individual runtime limits for this recording. It cannot change the manifest used by the command-line checker. A second start during a recording throws. `profileReport()` returns an independent snapshot. `stopProfile()` returns a final snapshot and releases outstanding queries. Both return `null` when idle. Disposing the engine also releases the recorder.

A version 1 report carries `device`, `modules`, `capacity`, total `recorded`, retained `frames`, a `gpu` status object, chronological `samples`, aggregate `metrics` and `budget.checks`. Each frame has a sequence number, render dimensions and quality. Capacity is 1–2,048. The oldest frames are overwritten, so a long session can lose startup peaks. Only retained frames enter the verdict. Metrics include count, minimum, maximum, arithmetic mean and nearest-rank p50 and p95. Snapshots sort their copied samples. Request them occasionally or at the end of a capture.

### What the timings measure

* `cpu_ms_p95` measures wall time inside the SDK's `api.frame(dt)` call. It includes game simulation, rendering work in Wasm and synchronous command encoding and submission. It excludes the external game loop, asynchronous page replies and the recorder's counter collection. Browser timer precision can round short samples to zero.
* `gpu_ms_p95` measures GPU execution for a frame. On WebGL 2 the recorder temporarily takes over `EXT_disjoint_timer_query_webgl2` from the dashboard. On WebGPU it measures the interval from the beginning of the first render pass, including any shadow passes, to the end of the presentation pass. It excludes earlier uploads and display scanout. CPU and GPU work overlap, so adding the two timings cannot predict displayed FPS.
* `frame_interval_ms_p95` covers elapsed time between consecutive draw starts, including work outside the renderer and time waiting for the browser. The very first draw has no prior interval. A retained window starting later still includes the interval leading to its first draw. Older captures without this field return an unavailable verdict for interval limits.
* `cpu_ms_max`, `gpu_ms_max` and `frame_interval_ms_max` catch isolated stalls that p95 can miss. For each requested maximum, `report.spikes` lists the original frame numbers exceeding it, grouped by timing field. `gpu.states` counts retained rows by status. `gpu.availability` is `available` for all ready, `partial` for some ready, and `unavailable` for none.
* `min_frames` requires enough retained draws. `min_gpu_samples` requires enough completed GPU timings within those draws. On a known supported device, pair `gpu_ms_p95` with `min_gpu_samples`. A missing GPU timing never becomes a zero. Without any valid results the timing limit is unavailable.
* At most eight frames have outstanding GPU measurements. The recorder tags results to the source frame, reads only available data and skips timing when all slots are busy. It never waits on a GPU fence or reads pixels. A frame's `gpu_ms` stays `null` when its `gpu_state` is `pending`, `busy`, `disabled`, `unsupported`, `invalid`, `quantized` or `disjoint`. The final report records pending queries as they stood at stop time.

To collect late replies, pause drawing and yield briefly to the browser before stopping. Keep a bound on the number of waits.

```js
for (let i=0; i<12 && engine.profileReport().gpu.pending; i++) {
    await new Promise(requestAnimationFrame);
}
const finalReport = engine.stopProfile();
```

### WebGPU timestamps

The packager includes the timestamp code only for builds with both `profiling` and usable WebGPU shaders. The device requests the optional `timestamp-query` feature when advertised. Without it, rendering and CPU profiling continue with `gpu.supported` set to `false`. With it, starting a recording allocates one query pair and eight 16-byte readback buffers. The pair is resolved and copied in the frame's existing command buffer. Mapping happens asynchronously after submission. Finishing a recording or disposing the engine releases the resources and ignores late replies.

The browser may round timestamps for privacy. Equal nonzero GPU timestamps and zero WebGL timer results are labelled `quantized` and excluded from the duration statistics. Two missing timestamps, reversed clocks and failed readbacks are excluded. Compare like devices and backends, and check `metrics.gpu_ms.count` alongside the percentile.

To try this path, use the standard Highline manifest and package a second SDK in the test host from the first example. The extra module changes the resolved module count and packaged size. Set appropriate limits for a WebGPU build in your own game manifest.

```sh
python3 build.py --game games/highline/game.toml --modules gameplay,webgpu,profiling \
  --compact --sdk-only --sdk dist/profile/highline-gpu.mjs --report dist/profile/gpu-build.json
cp tests/profile_gpu.mjs dist/profile/
```

In the browser console, use the [WebGPU integration test](../tests/profile_gpu.mjs). It selects WebGPU explicitly, checks the timer status against the device and starts another recording with timing disabled. This makes unsupported adapters and missing timestamps visible during testing. The regular SDK's automatic backend choice may select WebGL 2 instead.

```js
const gpuSdk = await import("./highline-gpu.mjs");
const {verifyWebGpuProfile} = await import("./profile_gpu.mjs");
const gpuReport = await verifyWebGpuProfile(gpuSdk);
console.table(gpuReport.gpu);
console.table(gpuReport.metrics.gpu_ms);
```

For slower software adapters, pass `{width:128, height:72, frames:24, capacity:20, spacingMs:50}` as the second test argument. The extra time between submitted draws is outside the measurement. Busy frames remain in the report with a missing GPU sample.

### Runtime peak limits

These keys use the maximum over retained draws. The recorder reads only counters from compiled modules. A limit for an absent module is unavailable. An enabled module can report zero when its asset is unmounted or an effect is off.

| Module | Keys |
| --- | --- |
| Renderer | `draw_calls`, `triangles`, `main_triangles`, `passes`, `visible`, `objects`, `wasm_memory_bytes` |
| [Virtual geometry](virtual_geometry.md) | `geometry_pages`, `geometry_bytes`, `geometry_uploads`, `geometry_uploaded_bytes`, `geometry_pending`, `geometry_fallbacks`, `geometry_faults` |
| [Texture streaming](texture_stream.md) | `texture_pages`, `texture_bytes`, `texture_uploads`, `texture_read_bytes`, `texture_pending`, `texture_fallbacks`, `texture_faults` |
| [World partition](partition.md) | `partition_cells`, `partition_bytes`, `partition_actors`, `partition_proxies`, `partition_read_bytes`, `partition_pending`, `partition_fallbacks`, `partition_faults` |
| [Shadow pages](shadow_pages.md) | `shadow_pages`, `shadow_requested`, `shadow_drawn`, `shadow_hits`, `shadow_refreshed`, `shadow_evicted` |
| [Radiance](radiance.md) | `radiance_bytes`, `radiance_active`, `radiance_occupied`, `radiance_updates` |

`wasm_memory_bytes` measures the allocated linear memory buffer. The process, JS heap and GPU driver can consume additional memory. `triangles` includes auxiliary draws, while `main_triangles` isolates the main pass. Mesh bytes estimate resident GPU buffers. Texture bytes count resident decoded tile payloads. Partition bytes cover resident detail records. Radiance bytes describe the light atlas. These counts can overlap memory already accounted for elsewhere. Keep separate limits instead of adding them into an estimated process total.

Mesh replies arrive between calls to `draw`. Upload count and encoded payload bytes are sampled just before the visibility pass clears those events. Mesh faults are cumulative for the cache lifetime. The other page systems expose read and fault events per update. Resident counts are sampled after drawing. Page transfer counters describe the individual caches, so HTTP headers, retries and compression can make actual network traffic differ.

## Regression checks

```sh
python3 tests/budgets.py
node tests/profile.mjs
node tests/profile_gpu.mjs
```

The Python suite checks planning, packaging, strict evidence handling and failure reports. The Node suite drives controlled delayed, disjoint, unavailable and over-capacity timer queries and compares all runtime limits with the Python checker. The [browser test](../tests/profile_web.mjs) exercises the real SDK. Its optional `beforeFrame(engine, i)` callback can load another scene or move the camera between draws.

In one hardware validation on AMD Radeon Graphics with ANGLE/Vulkan, the Highline example returned 90 GPU results for 90 retained frames. The peak was 14 draw calls, 61,300 triangles and 4,587,520 bytes of Wasm memory. The p95 times were 0.20 ms for CPU submission and 1.33 ms on the GPU. A separate 120-frame pass through a tiled panel, Meridian and a cliff mesh peaked at 17 texture tiles, four detailed cells, 115 mesh pages and 44 shadow pages. Those are observations for the tested device and scenes. Repeat on each target platform before choosing shipping limits.

The WebGPU integration checks on AMD RDNA 2 at 384 × 216 retained 44 of 48 frames. All 44 returned GPU durations in both the basic player and a build with shadows, spotlights, skies and bloom. A paced SwiftShader test at 128 × 72 returned 20 of 20 retained timings in the basic player and 18 of 20 with the extra effects. The two remaining frames reported `busy`. A device created without timestamp support still recorded all 20 CPU samples and marked its GPU limit `unavailable`.
