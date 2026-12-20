# Virtual directional shadow pages

Add `shadow_pages` to a game to keep fine shadows near the viewer. Thin railing bars, roof slats and small branches are good test cases. The feature pulls in `shadows` and its renderer prerequisites. A game built with just `shadows` uses the two static cascades and moving shadow map alone.

## Try it

In [Sundial](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Sundial.html), select the **Pergola** camera. Compare **Fine tiles** and **Cascades**. The first preserves separate slat shadows. Open **Coverage** to locate the cached areas in teal, with amber showing the fallback. Change the sun elevation or refill the atlas to see it recover over several frames. **Turn dial** exercises the separate moving shadow pass.

```sh
mkdir -p dist
cargo run --release --example sundial --features levels -- dist/court.scw
python3 build.py --compact --modules finishes,shadow_pages,indirect,taa,bloom,skies,reflections \
    --level dist/court.scw --sdk-only --sdk dist/court.mjs
python3 examples/lab/pack.py shadow dist/court.mjs dist/Sundial.html
```

Run from the Schwartz directory. The first command builds the existing Highline level with the additional shadow feature.

```sh
python3 build.py --game games/highline/game.toml --modules gameplay,shadow_pages --compact --out dist/roof.html
cargo run --release --features desktop,worlds,shadow_pages --bin schwartz-player -- --headless --quality 2 --frames 28 --capture pages.ppm
cargo run --release --features desktop,worlds,shadow_pages --bin schwartz-player -- --headless --quality 2 --frames 28 --no-pages --capture cascades.ppm
```

For the browser SDK, use `--modules shadow_pages --sdk-only --sdk dist/shadows.mjs`. The [browser SDK guide](web.md) shows how to run an ES module over HTTP. After creating the engine, sample the same pose without advancing the simulation clock.

```js
engine.quality = 2;
engine.taa = false;
engine.setShadowPages(false);
engine.draw(0);
engine.setShadowPages(true);
for (let frame = 0; frame < 28; frame++) {
    engine.draw(0);
    console.log(engine.lightingStats().shadowPages);
}
```

A runtime toggle lets a game compare both paths. Omit the feature at build time to remove its shader, CPU planner, page table and depth allocation. The module needs no sparse texture extension, compute shader or GPU readback.

## WebGPU and WebGL 2

The same Rust planner supplies both browser backends. Build a dual-backend SDK from the court file generated above.

```sh
python3 build.py --compact --modules webgpu,shadow_pages --level dist/court.scw \
    --sdk-only --sdk dist/court-gpu.mjs
python3 tools/serve.py .
```

In the browser console on that localhost origin, use `createEngine(canvas, 0, {backend: "webgpu"})` to require WebGPU or `{backend: "webgl2"}` to require WebGL 2. Passing just the canvas allows automatic selection. Each canvas keeps its original graphics context. Use a fresh canvas for the other backend.

WebGPU keeps the atlas contents between depth passes. Each updated tile gets a matching viewport and scissor. A single triangle writes the far depth to that rectangle, even for an empty caster list. A pass-wide depth clear would erase every neighbour. The [WGSL filter](../web/gpu/shadow_pages.wgsl) converts the planner's bottom-up rows to top-down texture coordinates at sampling time. The virtual table keeps the same orientation and shared edge weights as WebGL 2. Use `engine.debug = 6` for direct shadow visibility or `engine.debug = 8` for tile coverage.

## Resource budget

An 8 × 8 atlas holds 64 physical tiles. Each tile covers a 3 × 3 metre square in the sun's projection. A four-pixel overlap on all sides gives the depth filter space to read within the same tile. The pitches below exclude the overlap. Atlas storage assumes a four-byte depth allocation per pixel. Actual driver storage can vary.

| Quality | Atlas side | Additional depth memory | Fine texel pitch | Maximum demand | Maximum redraws per frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 | 1,024 px | 4 MiB | 25.0 mm | 20 | 1 |
| 1 | 1,536 px | 9 MiB | 16.3 mm | 32 | 2 |
| 2 | 2,048 px | 16 MiB | 12.1 mm | 44 | 3 |
| 3 | 3,072 px | 36 MiB | 8.0 mm | 52 | 4 |

The page table adds 1,104 bytes to the frame uniform buffer. Each redrawn tile costs one local depth clear, one narrow visibility query and the visible caster draws. A warm static view can need zero tile redraws. Reading and filtering the atlas still takes GPU work. At quality 2 the base near cascade covers 76 metres over 2,048 pixels, about 37.1 mm per texel.

## How pages are selected

The [planner](../src/shadow_pages.rs) projects an unjittered grid of camera rays at eight depths onto a fixed light plane. It distributes demand across neighbouring tiles, gives a small preference to previously visible pages and ranks the results. A sliding 16 × 16 table uses integer light-space coordinates so one step of the table can keep overlapping physical tiles. The atlas discards unused slots by least recent use. A snapped depth origin, sun direction or atlas resolution change invalidates old mappings. Schwartz compares the current fixed casters and their actual transforms with the last frame. A change to fixed geometry, visibility, model data or shadow casting invalidates the static maps. Moving a dynamic caster or changing colour leaves fixed pages intact. After custom changes outside the scene APIs, call `engine.renderer.invalidate()`.

A missing tile shows the existing cascade until its slot is ready. Adjacent tiles share blend weights along their edges. The [filter](../shaders/shadow_pages.glsl) takes four rotated depth comparison taps inside each allocation. The ordinary moving shadow pass still handles moving bodies and pickups. When wind moves vegetation, one spare job per frame can update a resident foliage tile. Rigid pages do not need this refresh.

The default prediction uses camera rays alone. It can cache empty tiles or miss visible surfaces near the viewport edges. Fast travel or a constantly rotating sun can keep the system on the lower-resolution fallback. This implementation addresses one directional light, with one additional fine resolution. It does not virtualize point-light shadows or provide ray-traced penumbrae.

## Optional WebGPU receiver feedback

Adding `shadow_feedback` includes `webgpu` and `shadow_pages`. Enable it on a WebGPU canvas when visible receivers are hard to predict. A distant façade seen across an empty courtyard is a good example. It starts off. WebGL 2 keeps the ordinary planner and allocates no feedback buffers.

```sh
python3 build.py --compact --modules shadow_feedback --sdk-only --sdk dist/shadows-gpu.mjs
```

```js
const engine = await createEngine(canvas, 0, {backend: "webgpu"});
engine.setShadowFeedback(true);
function nextFrame() {
    engine.draw(1 / 60);
    const {shadowFeedback} = engine.lightingStats();
    if (shadowFeedback.active) console.log(shadowFeedback.coverage);
    requestAnimationFrame(nextFrame);
}
requestAnimationFrame(nextFrame);
```

The [compute pass](../web/gpu/shadow_feedback.wgsl) reconstructs visible opaque points from the main camera's depth buffer and normals. It omits sky, regions served exclusively by the far cascade and, in ordinary lighting mode, surfaces with their own baked sun visibility. The same normal offset as the shadow filter determines each receiver's light-space cell. An 8 × 8 workgroup reduces counts locally before accumulating the sample count and quantized fine-shadow weight for each of the 256 cells. The stride in both axes is the longer internal image dimension divided by 512, rounded up. This bounds the pass to 262,144 samples even at 4K. Small features between these samples may go unseen.

The [host](../web/shadow-feedback.js) submits that work with the frame. It copies at most 2 KiB into one of three asynchronous read slots. All four GPU buffers together occupy 8 KiB. When all slots are busy, the next capture is skipped. A completed read is delivered only at the beginning of a later draw. A synchronous loop of many draws cannot deliver new data until JavaScript yields. Disabling pages or feedback releases the buffers and cancels outstanding reads.

The [planner](../src/shadow_pages/feedback.rs) translates the measured grid into current whole-tile coordinates and adds a score proportional to the square root of the projected sample count. Neighbouring cells get a small boost to preserve smooth edges. The original prediction remains in the score and keeps its normal redraw limit. Influence decreases with age and camera motion. Fewer than 16 samples, an age over six frames, a change of size or atlas, a large move (over 1.5 m), turn (about 11°) or field-of-view change (over 1.5°) leaves prediction in charge. Static caster invalidation and a changed sun direction also clear the history. Dynamic silhouettes can move between capture and use. A missed prediction still receives ordinary cascade shadows.

| `engine.lightingStats().shadowFeedback` | Meaning |
| --- | --- |
| `supported`, `enabled`, `active` | WebGPU path exists, requested on it, measurement influenced the current plan |
| `samples`, `observed`, `missing` | Receiver samples inside the window, distinct cells sampled, samples with no mapped fine page |
| `coverage` | Mean fine contribution from 0 to 1 after the page, edge and near-cascade fades |
| `age` | Frames since the measurement, zero if none is usable |
| `pending`, `bytes` | Outstanding reads and allocated GPU buffer bytes |
| `submitted`, `received` | Cumulative captures and packets accepted by Rust before checking the new camera pose |
| `dropped`, `rejected`, `errors` | Skips or superseded packets, packets refused on delivery and read failures |

Coverage describes the sampled frame. Even when every receiver has a page, the fade can keep this value below one. It measures the blend with the fine atlas, independent of how much direct sunlight or shadow reaches that surface.

## Read the counters

Use `engine.renderer.pages.stats` in Rust or `engine.lightingStats().shadowPages` in the web SDK.

| Counter | Meaning during the current frame |
| --- | --- |
| `requested` | Distinct fine tiles chosen for the view |
| `resident` | Physical slots containing valid data, including recently seen areas |
| `hits` | Requested tiles already cached before new allocations |
| `drawn` | Tiles cleared and rasterized, including foliage updates |
| `evicted` | Previously occupied slots reassigned to other tiles |
| `refreshed` | Already resident wind-sensitive tiles redrawn, at most one |

## Verification

The [browser test](../tests/shadows_web.mjs) compares the centre of a moving block's shadow with the calculated intersection of the sun ray and the floor. In the [recorded run](../benchmarks/Geometry/shadows-browser.json) the red channel in two 11 × 11 pixel patches changed from 0 and 255 to 255 and 0 as the block moved. All 21 movement frames reused the 44 warm tiles. A fixed caster edit forced new pages. Teleporting 100 m and returning yielded an identical image once the cache settled.

Serve the engine directory for a local development test with `python3 tools/serve.py .`. Open the hosted lab and run this in the console after building `dist/court.mjs`.

```js
const {verifyShadowTiles} = await import("/tests/shadows_web.mjs")
await verifyShadowTiles(await import("/dist/court.mjs"))
```

```sh
cargo test --lib --features shadow_pages,flora shadow_pages::
```

These tests exercise all four budgets, projection agreement, filter overlap, stable table scrolling, shared edge weights, invalidation, wind updates and repeated camera jumps. For a visual test, use a row of 36 mm wide roof slats on 120 mm centres above a flat floor and a sun elevation near 43 degrees. At 1,024 × 576 with quality 2, the WebGL 2 test scene requested 44 pages. The first frame drew three. The warm view hit all 44 and drew zero. After a 100 metre camera jump and return the warmed frame matched the original capture. The default cascades remained visible during the transition.

### Check receiver feedback

Install Playwright with Chromium, or point `SCHWARTZ_PLAYWRIGHT` to its module and `CHROME_BIN` to a Chromium browser. The [standalone regression](../tests/shadow_feedback.mjs) builds its own temporary SDK.

```sh
cargo test --lib --features shadow_feedback,flora shadow_pages::
node tests/shadow_feedback.mjs --hardware --timings
```

Omit `--hardware` for SwiftShader. The test deliberately waits between individual draws to measure one-frame-old data. It first captures the GPU histogram while withholding it from the planner, then repeats the same view with feedback. It also reads the HDR shadow and coverage diagnostics directly from the lighting pass. The scene has nine louvers in front of a wall 24 m away, with most of the near field empty. This stresses a known weakness of frustum prediction. Results depend on scene layout and delivery latency.

On AMD RDNA 2 in Brave, 512 × 288 pixels at quality 1 generated 147,456 samples across 48 cells. Both runs drew two tiles on the first frame and zero once stationary. Motion translates the camera 25 cm per frame over 24 frames.

| Measurement | Frustum prediction | With feedback |
| --- | ---: | ---: |
| Settled fine shadow weight | 13.31% | 71.78% |
| Settled samples missing a page | 123,138 | 30,198 |
| Pixels shaded teal in the coverage view | 16.49% | 79.26% |
| Mean absolute change in shadow visibility between rows across the louver shadows | 0.097 | 0.214 |
| Mean fine shadow weight during motion | 16.53% | 71.16% |
| Mean tiles drawn per moving frame | 0.54 | 0.29 |

With `--timings`, a device supporting WebGPU timestamps also measures nine warm batches of sixteen repeated dispatches. The median GPU cost per dispatch on that machine was 0.023 ms. This isolates the shader and excludes the copy, map, CPU planning and frame scheduling.

An empty sky produced zero samples and returned to prediction. Resizing to 1,034 × 584 with a three-pixel stride produced exactly 67,275 samples. An eleven-draw burst without yielding filled three slots, skipped eight captures and dropped the final stale result at delivery. The test also covers camera jumps, changing sunlight, quality changes, WebGL fallback and disposal while a read is pending.

### Compare the browser backends

The [paired regression](../tests/shadow_pages_gpu.mjs) needs both graphics APIs. After building and serving `dist/court-gpu.mjs`, run the following in the browser console.

```js
const {verifyShadowPagesGpu} = await import("/tests/shadow_pages_gpu.mjs");
const result = await verifyShadowPagesGpu(await import("/dist/court-gpu.mjs"));
console.table(result.comparisons);
console.log(result.webgpu);
```

The test captures the same 16 views on each backend at 100% render scale with temporal antialiasing off. Each row gives the mean absolute RGB error on a 0–255 scale, the largest channel error and the number of pixels with any channel more than 32 levels apart (`large`). Full lighting includes spatial edge filtering. Shadow-only and coverage comparisons use tighter limits. GPU readbacks and the compute shader that inspects the depth atlas live entirely in this test.

In a Brave run on AMD Radeon RDNA 2 hardware using the SDK above, the 512 × 288 Pergola view at quality 2 had a mean shadow-only difference of 0.23, a coverage difference of 0.33 and a fully lit difference of 1.98. Both backends resolved a median 17 distinct shadow bands with fine pages and zero with cascades alone. The count measures complete bright–dark–bright cycles crossing levels 204 and 102 in 35 horizontal scans of the same 180-pixel floor patch.

Moving the camera 3 metres reused 38 of 44 requested pages on the first frame and drew three more. A separate 100-metre jump recycled 24 slots. The settled return image matched the pre-jump image exactly. In the quality 0 depth inspection, reassigning one occupied tile to empty space cleared all 16,384 samples to the far plane and left all 1,032,192 other samples unchanged.
