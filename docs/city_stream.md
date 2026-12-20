# Fly through a streamed city

Use the optional `city_stream` feature when the city's meshes, PBR textures and placements cannot all stay in memory. A single `.sccity` file holds independently compressed pages for each resource. Schwartz reads a header and a directory, shows distant silhouettes, and replaces nearby cells as you fly. The lighter [partition](partition.md) feature works well for maps whose shared meshes already fit in memory.

## Fly through Exchange

[Exchange](../examples/city-stream/exchange/README.md) is a smaller original district built for close views. It brings moving passenger cars and commuter trains into the same renderer as the streamed architecture. The demo has six viewpoints, three lighting options and a guided flight. The Schwartz label stays visible when you hide the controls.

## Run Crosswind

Crosswind is an original generated city. The larger variant covers a 12.8 × 12.8 km square with 1,048,576 placements. Most are repeated parked vehicles. It exercises turnover, sharing and visibility under motion. A district with unique meshes and high-resolution textures will have different costs.

From the repo root, use the [asset toolchain](unreal-conversion.md) and a Rust toolchain with the `wasm32-unknown-unknown` target. Choose a fresh output directory.

```sh
python3 examples/city-stream/generate.py dist/crosswind --blocks 128 --parked 58
python3 tools/serve.py dist/crosswind --port 8080
```

Open [the viewer](http://127.0.0.1:8080/). Omit both generator flags for a quicker 4 km test. Press **C** for the guided route, **1–6** for viewpoints, **R** to return and **H** to hide the dashboard. Drag to look, fly with **WASD**, use **Q/E** to descend or rise and hold **Shift** to boost. The wheel changes speed. On touchscreens use the pad, altitude buttons and a drag on the scene. The map shows selected cells and their actual readiness.

For a double-clickable local copy, run `python3 examples/city-stream/offline.py dist/crosswind Crosswind.html`. This embeds the entire archive in HTML and decodes the pages on demand. The packer only accepts archives up to 64 MiB. For larger maps, serve the files above or open a local `.sccity` from the viewer.

## Build a map from Unreal exports

Use a trusted project that you can export and use in your game. Pick overlapping World Partition regions in **Unreal centimetres**. These paths and coordinates illustrate two regions on a single map.

```sh
./schwartz unreal export MyGame.uproject --map /Game/Maps/City --region-cm=-25000,-25000,-2000,5000,25000,80000 --out districts/west
./schwartz unreal export MyGame.uproject --map /Game/Maps/City --region-cm=0,-25000,-2000,25000,25000,80000 --out districts/east
./schwartz unreal city districts --pitch 96 --size 128 --out dist/city --json
python3 tools/serve.py dist/city --port 8080
```

The [export step](unreal-conversion.md) needs the project, its dependencies and a compatible Unreal Editor. Cooking existing exports works without launching the editor. The MCP tools are `schwartz_unreal_export` and `schwartz_unreal_city`. The latter accepts one exported `scene.json`, its directory or a parent whose immediate children contain exports. Keep GLBs and referenced textures alongside the scene. Use `--no-build` to produce the archive and report for an existing player.

- All exports must describe the same project, map and engine. Regenerate regions from the same revision. Duplicate actor, component and instance identities are merged. Conflicting transforms or meshes fail the cook.
- SQLite stores placements in a temporary working directory while the cooker groups the map by horizontal position. Allow space for the source, scratch files and finished archive. The pitch is a target cell width in **metres**. Dense cells can split into smaller batches. Texture side length is a power of two from 4 to 1024 pixels.
- The converter handles static mesh placements, mirrored transforms and a subset of PBR materials. Review `report.json` for skipped components, warnings and duplicate counts. An incomplete referenced mesh fails the conversion. Exported silhouettes default to bounding boxes. Crosswind uses its own low-detail templates.
- The camera is free flying. This path does not run Blueprints, traffic, crowds or collisions, preserve Unreal lighting, or stream original Nanite clusters. It has been exercised with local Unreal exports and Crosswind. Epic City Sample still needs a source installation, regional exports and validation on real content.

## Integrate the browser SDK

```sh
python3 build.py --compact --sdk-only --modules city_stream,webgpu,skies,shadows,indirect,bloom --sdk dist/engine.mjs
```

```js
import {createEngine} from "./engine.mjs";

const engine = await createEngine(document.querySelector("canvas"), 0);
await engine.mountCity(new URL("./city.sccity", import.meta.url), {
    near: 175, far: 1500, lookahead: 80, uploads: 8
});
let previous = performance.now();
function frame(now) {
    engine.resize();
    // Update engine.camera before drawing to drive selection and prefetch.
    engine.draw(Math.min(0.1, (now - previous) / 1000));
    previous = now;
    requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
```

The source can also be a local File, Blob, Uint8Array or a [page source](../web/pages.js). HTTP hosting must honor byte ranges with an exact `206 Content-Range` and a stable length and version. Keep archive bytes unchanged in transit. A server returning a full file is rejected. A cross-origin server must expose the relevant headers. The browser needs gzip support through `DecompressionStream`.

A mounted city owns scene geometry, instances and surface slots. Call `await engine.mountCity(null)` before replacing those resources. The optional module uses its own quotas. They are separate from `.scpart` streaming controls.

| SDK options | Defaults | What they control |
| --- | --- | --- |
| `near`, `far`, `lookahead` | 175, 1500, 80 m | Detail distance, skyline distance and directional prefetch |
| `cells`, `instances`, `proxies` | 24, 65,536, 24,576 | Detailed cell reservations, placements and silhouettes |
| `meshes`, `layers` | 192, 96 | Available mesh and texture slots, subject to device and atlas limits |
| `geometryBytes`, `textureBytes` | 64, 96 MiB | Detailed geometry and texture budgets in bytes |
| `pending`, `stagingBytes` | 12, 32 MiB | Outstanding pages and data reserved for transfers |
| `requests`, `uploads`, `uploadBytes` | 12, 6, 4 MiB | Request and upload scheduling per update |
| `cacheBytes` | 16 MiB | Verified compressed pages retained per source, up to 2,048 entries. Set to zero to disable |

The Rust planner queries an index of cell bounds. It favors nearby cells, anticipates camera motion and keeps recently visible detail through small distance changes. A cell becomes detailed only when its placements, geometry and textures are all ready. Shared resources survive until the last owner leaves. Unneeded work is canceled, late responses are discarded and failed pages can retry. Texture uploads touch only the assigned layer and its precalculated mips. Unchanged instance groups keep their culling index.

Inspect `engine.cityStats()` for `resident` versus `wanted`, `limited` for candidates excluded by budgets, `omitted` for dropped proxies and `faults` or `lastError` for transfer problems. `received` counts source bytes, including the header, directory and repeat reads. `cacheHits` and `cacheSaved` count reads avoided. `engine.cityCoverage()` returns a snapshot of selected cells in groups of five floats, ordered min X, min Z, max X, max Z and ready (0 or 1).

The directory, browser, GPU, scene tables and Wasm heap have separate overhead. A single archive supports up to 131,072 cells and 1,048,576 silhouettes, subject to directory size and resource limits. Split data into separate exports if the cooker rejects a limit. This version mounts one archive at a time.

## Move instances between cells

`engine.setCityInstances(rows)` replaces the moving population of a mounted city. It accepts a `Float32Array` with 16 words per instance. Submit the full population before `draw()` on each frame in which it moves. An empty array clears it. The [traffic example](../examples/city-stream/exchange/fleet.mjs) builds this array without reallocating its backing store every frame.

| Words | Contents |
| --- | --- |
| 0 | Source mesh ID in this archive |
| 1–3 | Two increasing LOD switch distances and the far cutoff in metres. Use `0, 0, 420` for a single mesh with a 420 m cutoff |
| 4–6 | World position in metres |
| 7–10 | Unit quaternion in XYZW order |
| 11–13 | Scale along each axis |
| 14–15 | Tint multiplier and ambient occlusion |

Moving instances reference the same shared source meshes used by the static district. They do not request, own or pin pages. Rust remaps each source ID to its current resident slot and skips entries whose geometry or textures are unavailable. A refreshed moving set leaves the static cell index intact. The instance and shadow passes both use the remapped set. The API accepts up to 4,096 records, subject to the renderer's total instance capacity. `cityStats().moving` counts admitted moving instances separately from the static `instances` count. These counters describe availability before camera culling.

## Reproduce the checks

```sh
cargo test --lib --features city_stream,webgpu
python3 -m unittest discover -s tests -p toolkit_city.py
node tests/city_flight.mjs --dir dist/crosswind --backend webgpu --headed --flight --width 1920 --out flight.json
node tests/city_flight.mjs --dir dist/crosswind --backend webgpu --headed --out stress.json
node tests/city_flight.mjs --dir dist/crosswind --backend webgl2 --out fallback.json
node tests/city_flight.mjs --dir dist/crosswind --backend webgpu --headed --wide --out wide.json
```

The optional `--wide` check was tested with Node.js 24. It places the scene pages above the 4 GiB boundary without allocating a multi-gigabyte file. The browser tests take a Playwright install and a Chromium-compatible browser. Set `SCHWARTZ_PLAYWRIGHT` to the Playwright module entry point and `CHROME_BIN` to a browser executable if needed. The WebGPU runner uses Vulkan on Linux. The fallback check uses software WebGL 2. Use fresh output filenames. See [the Crosswind measurements](../benchmarks/Partition/Crosswind.md) for what the counters mean.
