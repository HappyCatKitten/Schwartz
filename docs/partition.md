# Streaming static world cells

For cities whose meshes and textures must also stream, see the [city streaming guide and flight demo](city_stream.md).

Use the optional `partition` feature when a game needs many more scenery placements than it wants to keep active. Keep gameplay actors, startup geometry and shared meshes in the base level. Store groups of static placements in a `.scpart` file. Each group has a detailed representation for nearby views and a much cheaper silhouette, or *proxy*, for distant views and while transfers finish.

The Rust module needs only `scene`. A headless game can inspect, load and edit cells without a renderer. Add `levels` to share registered meshes with a `.scw` level. Add `renderer` for automatic updates from the game camera.

## Try Meridian

[Open the offline demo](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Meridian.html) in a browser with WebGL 2. Choose **Cruise** to follow the canal. Switch to **Proxies** and **Nearby** to isolate the two levels of detail. Use **Hide landmarks** and visit **North** before returning to **Harbor**. The four edits persist across cell eviction. The standalone demo embeds the entire pack. The [HTTP benchmark](../benchmarks/Partition/README.md) measures actual range transfers.

![Meridian rendered by Schwartz](media/meridian.png)

The [Meridian generator](../examples/meridian.rs) builds a coastal city from reusable meshes. Run these commands in the engine folder.

```sh
mkdir -p dist
cargo run --release --example meridian --features partition,levels -- \
    dist/meridian.scw dist/meridian.scpart
cargo test --example meridian --features partition,levels
```

The test visits the harbour, hides four landmarks, checks their silhouettes offshore and restores them. It also exercises the budgets as the camera travels inland.

One native file-backed run produced a 3,980,956-byte level with 56 shared meshes and a 5,127,208-byte partition with 575 cells, 57,629 detail placements and 2,949 proxy placements. The following positions are in metres, in visit order. Each visit uses the default budget and waits until `resident == wanted`.

| Eye position | Updates | Detail cells | Detail actors | Active proxies | Cumulative partition bytes read |
| --- | ---: | ---: | ---: | ---: | ---: |
| (0, 8, 48) | 4 | 13 | 1,309 | 1,045 | 396,328 |
| (0, 8, 330) | 1 | 0 | 0 | 640 | 396,328 |
| (0, 8, −1273) | 2 | 6 | 533 | 838 | 441,100 |
| (0, 8, 48) | 4 | 13 | 1,309 | 1,045 | 551,056 |

The first visit read 7.7% of the partition, including the 286,372-byte directory. The base level is an additional upfront cost. The byte counts measure logical file reads. They exclude operating system caching, the renderer and network overhead. The active counts precede frustum culling. An asynchronous host may take more updates to settle. The [native benchmark](../benchmarks/Partition/native.md) reproduces these visits and measures a continuous 2,642 m return trip.

## Package a game

Reference the two files from the same `[game]` section. For example, save this as `dist/city.toml` next to the files generated above. Paths are relative to the manifest.

```toml
[game]
title = "Meridian"
level = "meridian.scw"
partition = "meridian.scpart"

[engine]
modules = ["skies", "water", "bloom", "taa", "shadows", "indirect", "reflections"]
```

An explicit `--partition PATH` overrides the manifest path. Pair it with `--level PATH` when building without a manifest. The builder enables `partition`, checks the directory and all cell ranges, matches custom mesh slots to the base level, and includes `flora` or `scans` when required by either representation. A level can also supply [virtual geometry](virtual_geometry.md) in separate slots.

```sh
python3 build.py --game dist/city.toml --plan
python3 build.py --game dist/city.toml --compact \
    --out dist/offline/index.html --sdk dist/offline/city.mjs
python3 build.py --game dist/city.toml --stream --compact \
    --out dist/web/index.html --sdk dist/web/city.mjs --report dist/web/city.json
python3 tools/serve.py dist --port 8000
```

To generate the same controls as the standalone demo, run `python3 examples/lab/pack.py partition dist/offline/city.mjs dist/offline/Meridian.html`. The published version also enables `volumetrics` and `finishes`.

Open [the streamed city](http://127.0.0.1:8000/web/) while the server runs. The offline HTML opens directly. Both initialize the pack automatically. Offline builds embed the whole encoded pack and decode cells as needed. `--compact` compresses the level and Wasm while preserving pack byte offsets. `--stream` places a content-named `world-*.scpart` next to each output. Deploy this file with the SDK or player. The SDK resolves the URL relative to its own module. Prefer external files for large worlds to reduce memory use and startup transfer.

On Linux, build a player with the same manifest. A typical capture reads only the visible district and prints counters at exit.

```sh
python3 build.py --game dist/city.toml --native-only --native dist/linux/city --stream
./dist/linux/city --headless --quality 2 --size 960x540 --frames 12 --capture dist/city.ppm
```

Omit `--stream` to embed the pack in the executable. Override it at runtime with `--partition file.scpart`. Selecting a different `--level` skips the bundled partition, so pass the matching `--partition` too when changing scenes. Tune the working set with `--cell-near 96 --cell-far 640 --cell-limit 24 --cell-requests 4`. At Meridian’s opening camera the embedded, external and explicit-path runs produced identical 960 × 540 captures. Each consumed 316,528 partition bytes including the directory and loaded four nearby cells.

## Build a cell

Each cell has a unique signed `(x, z)` address. Place actors in absolute world coordinates. The nominal grid pitch in metres helps generators divide a map. Selection uses the actual horizontal bounds of the transformed details and proxies, so an overhanging bridge can be loaded before the camera reaches its grid square.

```rust
use schwartz::{
    math::{v, ZERO},
    partition::{cook, Asset, Cell, Stream},
    scene::{kind, Actor},
};

fn main() -> Result<(), String> {
    let mut cell = Cell::new(0, 0);
    let mut tower = Actor::new(kind::BOX, v(0., 8., 0.));
    tower.size = v(5., 16., 5.);
    let local = cell.push(tower)?;

    let mut roof = Actor::new(kind::BOX, v(0., 17., 0.));
    roof.size = v(3., 2., 3.);
    cell.push(roof)?;

    let mut silhouette = tower;
    silhouette.id = local;
    silhouette.pos.y = 9.;
    silhouette.size.y = 18.;
    cell.proxy(silhouette)?;

    let bytes = cook(48., &[cell])?;
    let mut world = Stream::new(Asset::from_bytes(bytes)?);
    world.update(ZERO);
    assert_eq!(world.actors().len(), 2);

    let id = world.catalog().find(0, 0).unwrap();
    world.update(v(0., 8., 200.));
    assert_eq!(world.proxies().len(), 1);
    world.set_hidden(id, local, true)?;
    world.update(v(0., 8., 200.));
    assert!(world.proxies().is_empty());

    let saved = world.save_state();
    world.clear_state();
    world.restore_state(&saved)?;
    world.update(ZERO);
    assert_eq!(world.actors().len(), 1);
    Ok(())
}
```

`Cell::push` assigns a one-based ID in insertion order. Use zero for a fresh actor or supply its expected ID. A proxy with ID zero represents a whole group. A proxy with a positive ID receives visibility and material edits for the corresponding detail actor. Several proxies may follow the same actor. Author proxies that preserve the important silhouettes. The cooker does not simplify meshes automatically.

Use static, unlinked `FIXED` or `GHOST` scenery with action `STILL`. The format preserves placement, surface, group, shape, friction, bounce, range and static flags. It excludes spawn points, point lights and animated actors. Proxies always use `GHOST` and `NO_SHADOW`. The renderer keeps streamed actors separate from persistent scene arrays. With `gameplay`, nearby fixed actors supply static colliders while their cells are resident. Keep essential roads and floors in the base scene if the player might reach them before transfers complete. A standalone physics host can call `physics.set_partition(world.actors())` after each detail revision.

For registered geometry call `cook_with_level(pitch, &cells, &level)` with kinds `kind::CUSTOM + slot`. The pack records each used slot, bounds and a checksum of the vertex count, positions and triangle indices. Geometry stays in the base level. A standalone loader can call `asset.catalog().validate_level(&level)?`. For a graphical game, load the level first and call `engine.mount_partition(asset)?`. The engine checks required primitive modules and shared mesh tags before replacing the current stream. Loading a new scene releases it. Access the active stream with `engine.partition()` or `engine.partition_mut()`.

## Choose a source

| Constructor | Initial storage | Detail reads |
| --- | --- | --- |
| `Asset::open(path)` on native | Directory and open file | Bounded synchronous seeks in `update` |
| `Asset::embedded(bytes)` | Static complete file plus directory | Decode selected ranges from memory |
| `Asset::from_bytes(bytes)` | Owned complete file plus directory | Decode selected ranges from memory |
| `Asset::external(directory)` | Directory only | Host supplies requested ranges asynchronously |

In a headless client call `world.update(eye)` once per frame, even when the camera is stationary. A true return means the published actor slices changed. The active detail and proxy slices are `actors()` and `proxies()`. Pair each with `actor_cells()` or `proxy_cells()` to recover the owner of every visible placement. Use `detail_revision()` for caches that depend only on nearby geometry. A renderer-equipped `Engine` drives updates during ordinary tick and draw calls.

### Browser SDK

With the matching base level loaded in an SDK that includes `partition`, mount the file, tune a budget and edit a landmark. The ordinary draw loop continues to admit and publish requests.

```js
await engine.mountPartition(new URL("./meridian.scpart", import.meta.url))
engine.setPartitionBudget({ near: 96, far: 640, cells: 24, requests: 4 })
const cell = engine.findCell(0, 0)
if (cell !== null) {
    engine.editCell(cell, 1, { hidden: true })
    const saved = engine.savePartition()
    engine.editCell(cell, 1, null)
    engine.restorePartition(saved)
}
console.table(engine.partitionStats())
```

Use `editCell(cell, local, {material: {color: [0.8, 0.3, 0.2], rough: 0.55}})` to recolour an actor. A null edit clears that record. `await engine.mountPartition(null)` releases the stream. Save any edits first.

A URL needs an HTTP server that returns exact `206 Content-Range` responses for an unmodified file. For local testing, serve the deployment with `python3 tools/serve.py dist --port 8000`. Cross-origin deployments must expose `Content-Range` and any entity tag used for consistency. The reader also accepts a Blob, File, Uint8Array, ArrayBuffer or object with a byte `size` and `read(start, length, abortSignal)`.

### Custom asynchronous hosts

1. Read the 64-byte header and check `Catalog::prefix_len(&header)?`. Fetch the remaining directory bytes and pass the entire prefix, including the header, to `Asset::external`.
2. After each update drain `world.take_requests()`. Preserve the five fields in each `Request`. Read exactly `length` bytes at `offset`. For HTTP the inclusive last byte is `offset + length - 1`.
3. Call `world.finish_request(request, &payload)`. A valid reply commits immediately and appears in the next update. Stale and duplicate replies return `Ok(false)`. Bad payloads return an error and retain the proxy when budget permits.
4. Abort obsolete reads when `world.pending(request)` becomes false. Report network failures with `fail_request`. A failure retries after 30 updates while the cell remains wanted. `cancel_request` permits immediate reissue. Supply a host timeout so a lost response cannot reserve capacity indefinitely.

## Tune the working set

The spatial index is a bounding volume hierarchy over sparse cells. The stream ranks candidates by horizontal squared distance. Previously selected cells receive a 10% preference on that score and a retention band to limit churn at boundaries. Every selected cell, including each in-flight request, reserves its entire decoded footprint. A reply can arrive in any order. When a cell leaves the set its pending ticket expires and its decoded data is released.

| Rust `Budget` field | Default | Scope |
| --- | ---: | --- |
| `near` | 96 m | Admit new detail |
| `far` | 640 m | Outermost candidate distance |
| `hysteresis` | 16 m | Extra retention beyond `near`, within `far` |
| `cells` | 24 | Resident and reserved cells |
| `actors` | 8,192 | Resident and reserved detail placements |
| `bytes` | 4 MiB | Decoded detail actors including reservations |
| `proxies` | 4,096 | Active coarse placements |
| `requests` | 4 | New requests or synchronous reads per update |
| `pending` | 12 | Outstanding asynchronous tickets |
| `transfer_bytes` | 256 KiB | New encoded detail bytes admitted per update |

Use `Stream::with_budget` or `set_budget`. The JavaScript spelling of `transfer_bytes` is `transferBytes`. The byte budget excludes the directory, source file, flattened active views, indexes, overrides, host buffers and GPU memory. A cell larger than a hard limit stays coarse. Split it or raise the limit. Coarse representations are also admitted as whole groups in priority order, so a low proxy limit can leave holes.

Inspect `stats().limited` for near cells denied by hard limits, `fallbacks` for near cells currently shown as proxies, and `faults` for failed reads. `bytes` tracks resident decoded detail. `bytes_read` tracks encoded detail reads in the last update. `total_read` includes the directory and repeated reads after eviction. The browser also reports transport counters `reads` and `received`.

## Persistent edits and file layout

`set_hidden` and `set_material` work while a cell is unloaded. `set_override` replaces both fields. `clear_override` returns one actor to its authored values and `clear_state` removes all edits. `save_state` writes a deterministic 24-byte header plus 40 bytes per edited actor, keyed by cell and local ID. `restore_state` validates the complete save and pack fingerprint before replacing existing edits. Recooking a changed world can invalidate a save. Migrate such edits through your own stable game identifiers.

Version 1 uses little-endian records. The resident prefix begins with a 64-byte `SCPART\0\x01` header, followed by 32-byte mesh entries in slot order, 64-byte cells in signed `(z, x)` order and 84-byte proxy actors. The file then contains one contiguous range of 84-byte detail actors per cell. `catalog.cell(id)` exposes its offset and length. The header stores prefix length at byte 8, file length at 12, directory CRC-32 at 48 and built-in primitive mask at 52. Bit `1 << kind` indicates use in either representation. Per-cell CRC-32 checks detect damaged ranges. The decoder also validates finite transforms, actor IDs, ranges and bounds.

The format permits 1–4,096 details and 1–256 proxies per cell, up to 131,072 cells, 131,072 total proxies and 256 mesh slots. The nominal pitch must be 1–8,192 metres. Files must be smaller than 2 GiB. Keep cell sizes well below the target transfer budget.

## Keep a crossing continuous

For cells with suitable proxies, call `Stream::link_cell(cell, structural, support, horizon)` after mounting. The original two-tier path remains the default. The [Causeway experiment](../benchmarks/Partition/Causeway.md) includes a packer, route and recorded readbacks.

1. Order the proxy directory with the fixed collision supports first. Give each a unique, positive local ID. Match its shape, transform and physical properties to the detail surface, especially on walkable seams.
2. Follow with any additional shadow casters. Together these make the first `structural` records. They form the complete distant silhouette. During a nearby read they join the near lighting and shadow pass. Only the first `support` become solid.
3. Put medium-distance ornament last. The stream retains the full proxy set up to `horizon` metres from the cell bounds and applies the existing hysteresis on departure. A tight budget can choose the whole structural tier, or cull the cell if even that tier cannot fit.
4. Linked emitters on visible placements share the existing light limit with persistent actors. The authoritative near payload supersedes all of that cell's proxies together. Use linked proxy IDs for hidden, recoloured or mobile parts. A baked aggregate with ID zero cannot hide a moving component independently.

```js
const p = engine.partition
const home = engine.findCell(49152, -1) // Causeway's distant carriage
p.linkCell(home, {structural: 8, support: 6, horizon: 48})
p.setOrigin([786432, 0, 0])
engine.camera = [...p.localPosition([786430.75, 1.85, 4]), 0.096, 0.028, 54]

// In the game's normal update loop, acquire while resident.
if (p.cellLevel(home) === "detail") {
    p.handoff(home, 8, [786432.003, 0.91, -16.01])
}
// p.actorGrid(home, 8) now reports [49152, -2].
```

Continue calling `handoff` with that original key, even after its source unloads. The author supplies the pose of a fixed or decorative placement. The engine moves collision to the new pose if it is solid. It does not simulate a vehicle or impart a platform's velocity. `returnActor(home, 8)` releases the placement back to the original records. Up to 256 copies live independently of payload residency. Their centres are distance-culled and their source keys survive empty destination cells. Save the game-owned positions separately from visibility and material overrides and reacquire each source when restoring.

Rust uses `set_origin`, `local_position`, `cell_level`, `actor_grid` and `return_actor` on the stream. Apply the same offset to the camera and all persistent game poses before the next tick. Changing the partition origin moves the streamed layer only. Subtract double-precision world coordinates before conversion to local floats. In SCPART v1 stored actor centres remain absolute f32. For example, 786432 + 4.24 metres rounds to 786436.25 in the pack. Rebasing cannot recover those missing bits. Use an exactly representable cell anchor and retain fine offsets inside shared mesh geometry, or pass precise moving positions at runtime.

`actors()` includes the visible resident details, promoted structural records and movers. `actor_cells()` always identifies the original owner. `proxies()` excludes promoted records so they render once. The counters `actors` and `proxies` charge their original budgets. `promoted` counts near proxies, `supports` counts the fixed subset and `movers` counts visible independent placements. These counters describe the last published update.

## Check a deployment

The [packaging tests](../tools/partition_test.py) check manifest resolution, inferred modules, damaged records and output collisions. The Rust tests include out-of-order replies, teleport cancellation, bounds queries and transactional save loading.

```sh
python3 tools/partition_test.py
cargo test --lib --features partition partition::
cargo test --lib --features partition,levels partition::
cargo test --bin schwartz-player --features desktop,levels,partition
```

To compare the browser builds above, serve the repository root locally with `python3 tools/serve.py . --port 8001`. Open [the local test page](http://127.0.0.1:8001/dist/web/) and run this in the browser developer console.

```js
const checks = await import("/tests/partition_web.mjs")
const local = await import("/dist/offline/city.mjs")
const remote = await import("/dist/web/city.mjs")
await checks.comparePartition(local, remote)
const bytes = new Uint8Array(await (await fetch("/dist/meridian.scpart")).arrayBuffer())
await checks.testPartitionReaders(local, bytes)
```

The first test compares all 230,400 RGBA pixels at 640 × 360, edits the skyline and teleports across the map. The second explicitly downloads the whole file for a local test that injects damaged and delayed responses. It checks request cancellation, replacement and retry behavior.
