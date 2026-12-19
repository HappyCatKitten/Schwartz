# Cook a level or model for delivery

The [offline cooker](../examples/cook.rs) turns one authored `.scw` level, static `.glb` or `.obj` into a portable game project. Use the same project to ship a single offline file or fetch mesh pages, scenery and texture tiles on demand. Only the tool needs the model importer. The player loads a level and the modules selected for that game.

## Try Beacon Pier

Run from the Schwartz directory. Choose a **new output directory** on every run. The tool refuses existing destinations, including empty directories.

```sh
cargo run --release --example cook --features clusters,partition,levels,models,terrain -- \
    games/pier/pier.scw --out dist/pier-cooked --cells 32 \
    --title "Beacon Pier" \
    --objective "Press E at the beacon, collect the cell and cross the gate."

python3 build.py --game dist/pier-cooked/game.toml --plan
```

This [level](../games/pier/pier.scw) produces nine persistent actors, 13 static placements across two cells and three geometry pages for custom mesh slot zero. Its 624-triangle root is available immediately. The leaves contain all 1,104 source triangles.

Build an embedded HTML file or a streamed web player. For the latter, keep the generated mesh and world files beside the HTML and SDK.

```sh
python3 build.py --game dist/pier-cooked/game.toml --compact \
    --out dist/offline/pier.html
python3 build.py --game dist/pier-cooked/game.toml --compact --stream \
    --out dist/web/index.html --sdk dist/web/index.mjs
python3 tools/serve.py dist/web --port 8000
```

Open the [local web player](http://127.0.0.1:8000/) while the server runs. The offline HTML opens directly. A production server must return HTTP 206 with correct `Content-Range` and unchanged bytes. On Linux the same manifest can produce a player that reads ranges from neighbouring files.

```sh
python3 build.py --game dist/pier-cooked/game.toml --stream \
    --native-only --native dist/linux/pier
./dist/linux/pier --headless --quality 1 --size 640x360 \
    --frames 12 --capture dist/linux/pier.ppm
```

Omit the builder's `--stream` flag to embed the archives. An asset with no attachments always builds in embedded mode. A mesh with only one page gains no streaming advantage.

## Choose a source

Start from the full-resolution original. A previously cooked base level contains only roots for paged slots and omits the cell placements. The cooker reads one source file and its optional texture. Keep an existing manifest or manual module choices separately.

- **Levels** preserve camera, terrain edits, settings, actor transforms, IDs and mesh slots. The tool applies the runtime decoder's range checks and reports any normalization under `source.canonicalized`. Add `terrain` to the cooker Cargo features for mountain terrain or edited heights.
- **Models** use the [static importer](models.md) and produce one opaque mesh on a lit stage with a fitted camera. The model's bounding box centre and uniform scale appear in `cook.json`. Vertex positions become `(position - center) * scale`, with the longest side measuring 3.72 metres. The actor lifts the lowest point to `y = 0.03`. Use an authored level for world-scale placement or multiple objects.
- **Streamed colour** accepts a prebuilt [tiled image](texture_stream.md). Add `texture_stream` to the cooker features and supply `--texture art.sctex`. A raw model gets material `-6` automatically and must have at least one triangle spanning nonzero UV area. In an existing level, use `scene::finish::STREAMED` (`-6`) on each intended actor. The tool rejects missing or unused attachments. Authored UVs, style and vertex tints remain the artist's responsibility. Row zero maps to `v = 0`. All streamed actors share one image.

For example, replace the two asset names with your own files.

```sh
cargo run --release --example cook \
    --features clusters,partition,levels,models,texture_stream -- \
    kiosk.glb --texture art.sctex --pages none --out dist/kiosk
python3 build.py --game dist/kiosk/game.toml --stream --out dist/kiosk-web/index.html
```

Ordinary meshes with style-zero vertices and white tints work best for close-up signs. [Virtual geometry](virtual_geometry.md) requests coarser texture detail than an ordinary UV mesh. Keep a hero image on an unpaged slot when you need its finest mip.

## Choose what streams

| Cooker option | Effect |
| --- | --- |
| `--pages auto` | Default. Page referenced custom slots with more triangles than the leaf target. |
| `--pages 0,3` | Page exactly those zero-based slots. Slot zero is actor kind 100. Each listed slot needs an instance. |
| `--pages all` or `--pages none` | Page every referenced slot or keep all mesh data in the level. |
| `--leaf 768` | Target triangles per leaf, from 32 to 4,096. A smaller target usually creates more pages. |
| `--compact` | Quantize page positions and normals. The separate `build.py --compact` option compresses the web payload. |
| `--cells 32` | Opt into static scenery streaming on a centred grid, here 32 m wide. Valid widths are 1 to 8,192 m. |
| `--keep 5,45` | With `--cells`, keep these source actor IDs persistent for scripts or collision. |
| `--title TEXT` and `--objective TEXT` | Set player-facing text. The default title comes from the source stem. |

Use `--pages none` and leave cells off to produce an unsplit level. A selected mesh's decoded root goes into `game.scw`. Its instances stay there too, so no slot is owned by both [mesh paging](clusters.md) and [world cells](partition.md). A shared unpaged mesh lives once in the base level regardless of how many cells reference it.

The tool moves only representable, unlinked static scenery. It keeps both ends of links, gameplay markers, dynamic bodies, actions, grouped actors, special flags, custom behaviour metadata and actors explicitly named in `--keep`. It also retains fixed bodies whose horizontal bounds overlap a spawn or dynamic actor at startup. This keeps initial supports in place during loading. For an otherwise empty base, the lowest actor ID stays persistent.

Cell proxies never collide. Keep critical collision paths and objects accessed by global ID in the base, especially if a player can move or teleport before requests finish. Large custom meshes above 128 triangles generally get oriented box proxies. Built-ins, small meshes, streamed UV materials and boxes outside the format limits retain the authored shape. Each cell represents up to 256 of its largest placements at distance. Every moved actor remains available at full detail. Use the [Rust cell builder](partition.md#build-a-cell) for hand-authored silhouettes.

## Read the output

| File | Contents |
| --- | --- |
| `game.toml` | Build manifest, written last with relative paths. |
| `game.scw` | Persistent scene, coarse roots and unsplit shared meshes. |
| `slot-000.scmesh` etc. | One independently paged hierarchy per selected slot. |
| `world.scpart` | Cell directory, proxies and individually checked detail payloads, when any scenery moved. |
| `material.sctex` | Optional texture archive, validated and copied tile by tile. |
| `cook.json` | Versioned source, size, mesh, cell and actor mapping report. Keep this with your project. |

Each entry in `cook.json` under `actors` maps the original `id` to either a base actor and retention reason or a cell address, cell index and one-based `local` ID. `proxyKind` is null for a detail-only placement. For a known moved actor, use its entry to apply an edit in the browser SDK.

```js
const placement = report.actors.find(a => a.id === 5)
if (placement && !placement.base) {
    engine.editCell(placement.cell, placement.local, {hidden: true})
}
```

Addresses use `floor(position / pitch + 0.5)` on X and Z. The directory sorts by Z then X, and local IDs follow ascending original IDs. Reordering source records preserves the mapping. Moving actors between cells, adding IDs or changing split options can renumber entries. Rebuild the map and pair saved edits with the matching archive.

The generated [module list](modules.md) requests gameplay and material or environment features detected in the source. Add your preferred effects and game-specific modules to the manifest. `build.py --modules` replaces that list. Replacing only `--level` at build time still inherits the manifest's mesh, partition and texture paths. Re-cook the complete set when changing the source. Slot agreement alone cannot verify that replacement geometry and UVs have matching content.

## Verify the cook

The cooker checks every geometry page, cell and tile, compares decoded cell records, counts all leaf triangles and reloads the generated base level. It rejects a cell too large for the default transfer budget, or mesh roots and a child exceeding the initial 32 MiB geometry budget. Reduce the cell pitch, select fewer slots or choose a smaller leaf target if needed. Ordinary errors trigger cleanup of files created by that run. The source remains untouched.

```sh
cargo test --test cook --features clusters,partition,levels,models,terrain,texture_stream,gameplay
```

The [tests](../tests/cook.rs) include independent file-range decoding for a generated 131,072-triangle surface, 2,048 placements and 11 texture tiles. They also cover repeatability, damaged input, rollback, cell edits after eviction and a three-second gameplay simulation with every cell request still pending.
