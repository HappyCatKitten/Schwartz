# Streaming Meridian in Schwartz

See also [Crosswind](Crosswind.md) for a 12 km flight with independently streamed geometry and texture layers.

[Browser results and frame samples](browser.json) · [Native measurements](native.md) · [World partition API](../../docs/partition.md) · [City generator](../../examples/meridian.rs)

![Meridian harbor rendered by Schwartz in WebGL2 using HTTP range requests](Harbor.jpg)

The city spans **575 cells** at a 64 m pitch. Its 5,127,208-byte world pack describes 57,629 detail instances and 2,949 proxies. The separate 3,980,956-byte level holds the camera, lighting settings and 56 shared meshes. The browser downloaded **286,372 bytes** of the pack before the first frame and **316,528 bytes** in total to resolve the opening harbor view.

For the separate WebGPU tide clock run, see [shared streaming budgets](../../docs/stream_budget.md) and [the measured report](stream-budget.json).

## Browser results

| Test | Result |
| --- | --- |
| Embedded and HTTP harbor at 640 × 360 | All 230,400 RGBA pixels identical |
| Harbor, canal cuts, return | 542,320 bytes in 24 HTTP responses, 27 evictions |
| Continuous 1,280 m canal route at 854 × 480 | 796,756 bytes in 62 HTTP responses, 54 evictions |
| Peak detail residency along the route | 10 cells, 995 actors, 135,320 decoded bytes |
| Peak active proxy count along the route | 684 |
| Wasm frame call, median and p95 | 0.4 ms and 0.6 ms |
| Wasm linear memory after warm-up and at the end | 9,109,504 bytes at both checkpoints |

The numbers count successful world-pack response bodies, including the directory. They exclude HTTP headers, the SDK, the persistent level and test fixtures. An actual streamed deployment uses the streamed SDK and its companion pack. This benchmark also loads the complete offline SDK for comparison and separately fetches the whole pack for corruption tests.

The measured build produced a 288,215-byte WebAssembly module. The compact SDK bundled with the level, sky and world pack was 8,280,966 bytes. The SDK with an external pack was 1,444,810 bytes before fetching any cells.

The harbor image above is a separate 1280 × 720 engine capture saved as JPEG. The comparison uses raw RGBA bytes read directly from WebGL. The comparison and flythrough used headless Chromium 155 on Linux, with ANGLE over Vulkan on integrated AMD Radeon graphics. The tighter budget illustrates resource limits on this system. Actual mobile performance remains unmeasured.

## Native results

The [native harness](native.md) checks the embedded, file-backed and command-line paths independently. All three 960 × 540 captures matched byte for byte. It also measures CPU time for world updates across a separate 2,642 m route. The [native measurements](native.json) and browser results use different camera paths and timing boundaries.

## Reproduce

From the repository root, use Python 3.11 or newer, stable Rust with the `wasm32-unknown-unknown` target, and a WebGL2 browser.

```sh
python3 benchmarks/Partition/prepare.py target/partition-web
python3 tools/serve.py target/partition-web --port 8000
```

Open [the local benchmark](http://127.0.0.1:8000/), choose **Start benchmark** and keep the tab visible. Use **Save results** to download a fresh JSON report. Rerun by refreshing the page. The [build helper](prepare.py) cooks the original city, then builds two release SDKs from the same Wasm with SIMD and compact packaging. Only the second uses `--stream`. Every generated report records compiler, modules, file sizes and SHA-256 digests.

### What the checks cover

- [Parity and readers](../../tests/partition_web.mjs) require coarse geometry while detail requests are pending. Once the harbor settles, each run rewinds the renderer and draws eight frames. The test compares every RGBA channel, hides the tram in the distant view, brings it back at close range and checks that saved edits survive eviction. It cuts along the canal to z = −256, −704 and −1152 m before returning to z = 64 m. The final budget holds six cells, so some nearby cells intentionally remain proxies.
- Separate reader checks mount a Uint8Array, a Blob and custom asynchronous readers. They reject a damaged catalog, corrupt save and invalid edits. An overtaken mount and three late transfers cannot replace the active world. One deliberately truncated read and one damaged cell each trigger a retry. The ordinary comparison and flight require zero faults.
- [Flythrough](measure.mjs) starts a separate HTTP-backed instance and warms it up for 20 draws. The next 201 frames move from z = 128 to −1152 m in 6.4 m steps, at y = 5.8 m, with a 3 m lateral sway. One draw runs per animation frame with fixed 1/60 s simulation steps. The test checks limits every frame and waits for pending cells to resolve at the end.

The flight uses a 74 m detail radius, 384 m proxy radius, 16 m hysteresis and caps of ten resident or reserved cells, 1,800 detail actors, 384 KiB decoded detail records and 900 proxies. It allows three new requests and 48 KiB of payload per update with six outstanding requests. Adjacent ranges may share a single HTTP transaction. Network latency and browser scheduling can change request counts and temporary proxy use.

The percentiles use nearest ranks on all 201 submissions. The JSON pairs `flight.columns` with `flight.samples` for the full camera path. `submitMs` measures browser time spent inside the Wasm frame call. It includes simulation, streaming selection and graphics submission. GPU completion, the JavaScript request pump and asynchronous transfers fall outside that timer. The wall duration includes browser frame pacing. Memory checkpoints cover Wasm linear memory only, excluding JavaScript storage and GPU resources.

See the [asset credits](../../docs/assets.md) for the sky.
