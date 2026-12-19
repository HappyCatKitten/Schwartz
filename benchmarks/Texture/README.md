# Tiled texture streaming

[Browser samples](browser.json) · [Native results](native.json) · [Raw cache timings](updates.csv) · [Texture API](../../docs/texture_stream.md)

Schwartz read **70,100 bytes at startup** and **1,185,236 bytes to resolve the opening view** from a 5,924,564-byte texture. The WebGL 2 player rendered identical pixels from the embedded archive and from HTTP ranges. The Linux player also matched across all three delivery modes.

This test isolates one 4 m square panel carrying a 1024 × 1024 diagnostic checker. The [fixture generator](../../tools/texture_fixture.rs) uses the engine's RGBA8 cooker and primary UV coordinates. The image has 85 tiles across four mip levels. Each 128 × 128 tile carries a two-pixel border on each side, so a physical page occupies 69,696 bytes. A 404-byte directory plus the root tile covers the entire image before any detail arrives.

## Results

| At 640 × 360 | Recorded result |
| --- | ---: |
| Embedded vs HTTP, root and resolved WebGL frames | 230,400 identical RGBA pixels each |
| Embedded vs file vs explicit CLI, resolved native frames | 691,200 identical RGB bytes each |
| Opening view after detail arrived | 17 resident tiles, 20.01% of archive read |
| Browser requests to resolve that view | 10 HTTP 206 responses |
| Peak pan residency | 10 tiles, 696,960 bytes |
| Pan transfer including startup | 1,673,108 bytes, 28.24% of archive |
| Pan evictions | 14 |
| Pan requests rejected for lack of slots | 0 |
| Browser Wasm frame call, median / p95 | 0.1 / 0.2 ms |

The browser ran headless Chromium 155 over ANGLE and Vulkan on integrated AMD Radeon graphics. The native run used the same Linux machine with an AMD Ryzen 7 PRO 6850U and the Radeon OpenGL driver. Pixel checks compare delivery paths **within** each renderer. Driver, compiler, timer precision and transfer latency can change results on other machines.

### What changes with delivery

| Release product | Embedded | External | Separate archive |
| --- | ---: | ---: | ---: |
| Compact browser SDK | 8,053,560 B | 154,261 B | 5,924,564 B |
| Native executable | 6,544,848 B | 620,880 B | 5,924,564 B |

The SDK embeds a 236,888-byte Wasm module and a 556-byte level using gzip and base64. Inline texture data uses raw base64 so the browser can decode individual ranges. With `--stream`, the SDK resolves a content-named sidecar relative to the module URL. Native builds resolve the same file beside the executable. The decoder keeps the root pinned in either case.

The table's archive-read percentages count texture bytes only. They exclude the SDK, level, protocol overhead and the separate full-file fetch used to inject corruption in the reader tests. Resident bytes count CPU tile pixels. Atlas storage, metadata, transport buffers, Wasm heap and other resources cost extra. File-backed native runs benefit from a warm operating-system cache.

## Reproduce

Use Python 3.11+, stable Rust with `wasm32-unknown-unknown`, and a WebGL 2 browser. The native captures also require the Linux EGL, OpenGL, WebP and X11 development libraries. Run from the repository root with a fresh destination.

```sh
python3 benchmarks/Texture/run.py target/texture-study
python3 tools/serve.py target/texture-study/web --port 8000
```

Open [the local benchmark](http://127.0.0.1:8000/), click **Start benchmark** and keep the tab visible. Use **Save results** and put the downloaded `browser.json` in `target/texture-study/`. Run `python3 benchmarks/Texture/verify.py target/texture-study` to compare the browser's page demand with the independent native calculation. With no arguments the verifier checks the recorded results here.

`run.py --web-only DIRECTORY` skips native measurements. `run.py --native-only DIRECTORY` skips Wasm and browser packaging. The [runner](run.py) builds the same TOML project twice, with `[game]` values `level="panel.scw"` and `texture="panel.sctex"`, plus `[engine]` with `modules=[]`. The two attachments select `levels` and `texture_stream` automatically. The CLI equivalent uses `--modules "" --level panel.scw --texture panel.sctex`. Add `--stream` for separate files.

## Method

The [reader tests](../../tests/texture_web.mjs) first limit the cache to one tile and capture the coarse view. They raise the limit to 96 slots, request two pages per update and compare every channel after the view settles. Five stationary frames must trigger no additional reads. Shrinking back to one slot must recover the original coarse image. A separate set of tests covers invalid budgets, damaged headers, directories and root tiles, cancellation during replacement, late transfers and binary readers. One corrupt detail response triggered exactly one extra 69,696-byte transfer after the retry delay.

Native captures use quality 2 after 24 offscreen frames. A control with `--texture-pages 1` resolves all 16 visible detail tiles through the root. A second control replaces the level without attaching a texture. Both must produce images distinct from the resolved view. The optional `--texture-requests` flag limits new tile requests and uploads per update and adjusts the corresponding byte allowance.

The [browser pan](measure.mjs) moves from x = −1.24 m to +1.24 m and back at a 72 cm distance from the panel. It uses 129 poses, a 54° vertical field of view, ten physical slots, two uploads and up to four outstanding transfers or staged replies. Up to eight visible tiles were needed at a time. Fourteen frames used temporary fallbacks while transfers completed. All visible tiles were available at the final pose. The browser reports wall time inside the Wasm frame call, including CPU submission. JS request handling, network waits and GPU completion fall outside that timer. The reported sub-millisecond values are sensitive to browser timer granularity.

The [native probe](probe.rs) computes the same visible UV rectangle from the panel dimensions, camera position and field of view. Its demand matched the browser renderer's clipped triangles at all 129 poses. Four rounds alternate memory and file order with a fresh cache on every pass. The timer surrounds only `Cache::update`, including synchronous reads, CRC checks, selection, eviction and table rebuilds. It excludes opening the archive, initial root loading, GPU submission, rendering and CSV output.

| Cache source | Updates | Median with reads | p95 with reads |
| --- | ---: | ---: | ---: |
| Local file | 516 | 69.16 µs | 126.97 µs |
| In memory | 516 | 62.05 µs | 89.31 µs |

Each source had 48 updates with reads. Percentiles use nearest ranks. The static panel, loopback transfers and warm file cache make this a controlled streaming check. These measurements do not establish frame rates for a full game or performance on mobile networks.
