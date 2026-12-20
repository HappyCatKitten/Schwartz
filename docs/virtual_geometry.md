# Virtual geometry in a game

[Windward](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Windward.html) demonstrates a basalt headland, a lighthouse and a chain of islands. Press **2** to colour visible pages, **3** to keep only the coarse meshes or **1** to shade the streamed detail. Drag to orbit, roll the wheel to zoom, or use the arrow keys to visit close and distant cameras. The inspector lets you limit the number of GPU pages and reload the detail while leaving the two roots in place.

## Rebuild it

The [level](../games/windward/windward.scw) and both archives are included. From the engine folder run the following to make an offline copy.

```sh
python3 build.py --compact --game games/windward/game.toml \
    --sdk-only --sdk dist/coast.mjs --report dist/coast.json
python3 examples/lab/pack.py geometry dist/coast.mjs dist/Windward.html
```

The offline HTML contains all source bytes in the JavaScript payload. Only requested pages are decoded and sent to the GPU. Use a separate deployment if you need to save network bandwidth.

```sh
python3 build.py --game games/windward/game.toml --stream --compact \
    --sdk dist/web/coast.mjs --out dist/web/player.html --native dist/web/coast
python3 examples/lab/pack.py geometry dist/web/coast.mjs dist/web/index.html
python3 tools/serve.py dist/web --port 8000
```

Open [the local deployment](http://127.0.0.1:8000/) while the development server runs. Use Ctrl+C to stop the server. On machines without the Linux graphics libraries, omit `--native dist/web/coast`. On Linux, run `./dist/web/coast --headless --quality 2 --size 1440x900 --frames 60 --capture headland.ppm`. Its data files are read from disk next to the executable. Add `--mesh-pages 96`, `--mesh-triangles 150000`, `--error-px 2` or `--cluster-colors` to experiment. Keep the two content-named `.scmesh` files in the deployment. The generic player and the lab have separate camera controls.

To modify the lighthouse, change [windward.rs](../examples/windward.rs). Run `cargo run --release --example windward --features clusters,levels -- games/windward` to regenerate the level, then rebuild the SDK. The two high-resolution models come from the [Poly Haven scans](assets.md). The [cooker guide](clusters.md) covers the conversion to independent mesh pages.

## Opt in

The [manifest](../games/windward/game.toml) maps the level's zero-based custom mesh slots to files relative to the manifest. Each entry below implicitly enables `virtual_geometry`. A level can also be loaded without its archives to draw the coarse meshes alone.

```toml
[geometry]
0 = "headland.scmesh"
1 = "outcrop.scmesh"
```

A command-line override looks like `--virtual 0=other.scmesh`. Load an archive with matching units, origin and orientation. Slot zero supplies the mesh for actors with kind 100. Slot one supplies kind 101. Built-in actors use independent geometry. The game builder checks the header, directory and each page before packaging.

Rust games can mount `schwartz::virtual_geometry::Asset::open(path)?` through `engine.mount_geometry(slot, asset)?`. For browser games start with a graphical SDK built with `virtual_geometry` and a level containing the matching actors.

```js
const info = await engine.mountGeometry(0, new URL("./headland.scmesh", import.meta.url))
console.log(info.initialBytes, info.bytes)
engine.setGeometryBudget({
    pages: 384, bytes: 32 * 1024 * 1024, triangles: 280000,
    errorPx: 1.75, uploads: 16, transferBytes: 1024 * 1024
})
engine.setGeometryMode(true, false, true)
engine.draw(1 / 60)
console.table(engine.geometryStats())
```

`mountGeometry` also takes a Blob, File, Uint8Array, ArrayBuffer or a reader with an exact `read(start, length, abortSignal)` method and a byte `size`. Mounting reads the header, directory and first page before replacing a slot. A failed replacement leaves the old model live. Replacing the whole level releases all attached sources. For streamed HTTP builds, serve untransformed binary assets with correct `206 Content-Range` replies. Cross-origin servers must expose `Content-Range` and any entity tag used for consistency. The reader rejects whole-file replies to a range query. It coalesces adjacent pages up to 512 KiB per transaction.

`setGeometryMode(enabled, colours, flush)` chooses the virtual renderer, diagnostic paint and optional eviction. A disabled cache draws ordinary coarse meshes. The budget counts pinned roots. A single indivisible I/O request can exceed the per-frame byte target. Up to 32 page tickets can be in flight, so responses issued over several frames can arrive together. The GPU limits apply at installation time. A triangle target below the cost of the visible roots still draws those roots. Missing detail retains the complete parent until all required children are present.

## Streamed detail for painted instances

Enable `instancing` with `virtual_geometry` to refine repeated meshes in an imported field. The [Smuggler’s Cove recipe](../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove) preserves the authored base and medium tiers. A single pinned root replaces the high tier of each selected mesh. Load the base level first, then mount the tiers before the field.

```js
engine.mountDetail(0, 1, mediumLevelBytes)
await engine.mountDetailGeometry(9, cliffArchive)
engine.mountInstances(placements)
```

`cliffArchive` accepts the same inputs as `mountGeometry`. In Rust use `engine.mount_detail_geometry(slot, asset)?`. A slot already occupied by a virtual base, an ordinary high tier or existing placements cannot receive a new near archive. A failed mount leaves the base and medium meshes available. Alternatively, `mountGeometry` alone supplies a virtual base for all visible distances of the same model.

Each row retains its own signed transform, tint, ambient visibility and refinement history. Identical page requests share one resident mesh and one instanced draw per visible logical page. By default only the main camera requests detail. A close shadow or reflection can reuse resident pages with a cap of 64 extra draws per pass. Missing siblings retain their common parent. After a burst of uploads or evictions the renderer refreshes cached lighting, coalescing changes while new pages arrive.

The static-site [reader](../examples/showcase/mesh_pages.js) maps archive byte offsets onto immutable gzip files. It fetches the directory and root together and checks each file against the expected size and, in secure contexts, SHA-256. Rust verifies the page again after inflation. This layout works on servers without HTTP Range support. `film.geometry.stats()` counts compressed bytes consumed by the page reader, including cache hits. `film.e.geometryStats()` describes decoded bytes, resident buffers, visibility, fallbacks and faults. The [Cove comparison](../benchmarks/Geometry/README.md#smugglers-cove) measures both delivery profiles.

## Share detail across views

The optional `geometry_views` module lets the main camera, near and far sun shadows, moving shadows, the planar mirror and six probe faces request detail from the same cache. Enable the passes your game needs separately. The module starts active. Call `engine.setGeometryViews(false)` for camera-only requests, then `engine.setGeometryViews(true)` to resume sharing.

The camera reserves page slots and bytes first, including its outstanding requests. Offscreen passes use the remainder of the frame's read and transfer budgets. They can fill at most eight of 32 pending slots. They prefer coarse levels, pages shared across views and larger projected errors, in that order. A cached image retains its last requests until refreshed. Visible siblings must fit together before the parent is replaced. A secondary pass can issue at most 64 refined draws. Additional placements retain a coarser representation.

Read `engine.geometryStats().views` for optional page counts by class. The same key can contribute to `camera`, `shadow`, `reflection` and `capture`. It counts once in `shared` when two or more classes want it. The counters exclude pinned roots. `resident` counts admitted secondary keys already in cache, `requested` covers missing secondary keys outside the camera set and `issued` counts new secondary page reads. `limited` counts refinement decisions blocked by capacity. Draw counts cover fresh submissions and can be zero on a cached frame.

The [roof regression](../benchmarks/Hierarchy/views.md) follows the reflection after the roof leaves the primary frustum, then flushes detail and introduces a competing visible mesh.

## What was measured

At 1440 × 900 the starting camera in the [browser check](../benchmarks/Geometry/browser.json) showed 60 rock instances. The two archive files totalled 16,247,720 bytes. Both root requests including directories totalled 314,022 bytes. The settled frame had read 1,629,460 bytes, including those initial requests. The two files contain **1,009,406 unique full-detail triangles**. Repeated placements account for the higher source count in the inspector.

| Counter | Observed value | Definition |
| --- | ---: | --- |
| Source triangles | 6,598,806 | Sum of source triangles over visible rock instances |
| Drawn triangles | 165,487 | Primary view, streamed meshes only |
| Visible pages | 226 | Includes repeated instances |
| Resident pages | 158 | Unique roots, intermediate levels and detail in the GPU cache |
| Draw calls | 120 | After instancing equal pages |
| Mesh buffer bytes | 6,985,140 | Vertex and index data only |

Stats change with the view, resolution, page limit and timing. They exclude the house, tower, water, other passes, driver memory and CPU and JavaScript allocations. The demo couples a triangle budget to the page slider. The inspector's cache count is a ceiling. Most views do not fill it.

## Repeat the image test

Build both versions above. Run `python3 tools/serve.py .` in the engine directory for this local development check. Open `http://127.0.0.1:8000/dist/web/` and run the test in the browser's developer console.

```js
const { compareGeometry } = await import("/tests/geometry_web.mjs")
await compareGeometry(await import("/dist/coast.mjs"), await import("/dist/web/coast.mjs"), 1440, 900)
```

The [test](../tests/geometry_web.mjs) waits for both caches to settle, resets the visual clock and jitter sequence, draws 24 frames, compares every RGBA byte and reduces each cache to the roots. A separate [native comparison](../benchmarks/Geometry/README.md) includes source-mesh precision, silhouette checks and synchronized frame times.

## Current limits

By default, the CPU chooses visible detail. Enable [`gpu_geometry`](gpu_geometry.md) for a WebGPU compute pass that selects resident pages and writes indexed indirect draw arguments. The CPU still controls streaming and budgets. It checks page slots, bytes and triangles separately. When all copies of every hierarchy fit, even the smallest part can use its finest pages. For a resource under pressure it divides the available capacity according to apparent area and source triangle count. This is conservative when repeated instances share pages.

The default path uses ordinary indexed GPU draws and can cost more than an unsplit mesh when every leaf is needed. It handles static surfaces and rigid placements, without deforming skin or displacement. With camera-only requests, secondary views use coarse geometry except for bounded near-tier reuse. Even with sharing, a tight cache or a pending transfer can leave a shadow or reflection missing a fine edge. The projected error is an estimate and can exceed the target under pressure. The results describe this implementation and do not establish parity with Nanite.
