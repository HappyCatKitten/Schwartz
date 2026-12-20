# Page delivery

Select `delivery` and the asset modules your game uses. The browser SDK adds range scheduling on top of `jobs`. Ordinary URLs, files and existing readers still work through their original mount paths. To opt in for a particular mesh, tiled material or partition, package it with [the range tool](../tools/delivery.py) and pass a delivery source to its mount function.

```sh
python3 tools/delivery.py --pack dist/bezel.scmesh dist/bezel.scd
python3 tools/delivery.py dist/bezel.scd
```

Serve the resulting `.json` index as a trusted build artifact. Serve the `.scd` file over HTTPS or localhost with exact HTTP 206 ranges, a stable version and no server-side content transformation. The first block contains the directory and pinned data. Each subsequent block is one optional page. A block uses gzip only if this reduces its size. Use `--raw` when targeting hosts without DecompressionStream.

```js
const index = await (await fetch("/city/bezel.json")).json()
const regions = [{center: [-9, 8.15, 116], radius: 20}]
const source = engine.deliverySource("/city/bezel.scd", {index, regions})
await engine.mountGeometry(56, source)
engine.setDeliveryBudget({lookAhead: 32, prefetchPages: 4, cacheBytes: 8 << 20})
console.log(engine.deliveryStats(), engine.jobStats())
```

Regions are world-space spheres supplied by the game. A sphere intersecting the segment from the camera along its forward direction, up to `lookAhead` metres, activates a contiguous span of candidate blocks. Set `first` and `count` per region to limit that span. Block zero stays outside speculation. For meshes and tiled images block numbers match page numbers. For partitions use the cell's directory index plus one. Without regions the same retries, sharing, verification and decoding apply to demand reads only.

Positions and directions are evaluated after each draw. A reversal cancels an abandoned read unless another consumer needs it. Speculative retries at the edge of a region wait eight draws after cancellation. Real requests bypass that wait. Mesh cancellation also retires stale Rust tickets before an old reply can replace the current cut. A missing range receives up to two retries, starting at 50 ms and doubling. A failed block cools down for two seconds. Checksum or decode failures bypass transport retries. Complete parents, root tiles and cell proxies remain drawable during transfers.

The default byte cache holds 8 MiB of decoded archive blocks. A single speculative range can contain up to four pages and 256 KiB per draw. `prefetchPages: 0` disables this activity. Under [shared budgets](stream_budget.md), speculative admission uses spare CPU, work and network allowance. The queue retains its own transient input and decoder workspace. Delivery counters describe actual encoded bytes and range attempts. The Rust counters still describe the logical pages it requested.

After transport decompression and SHA-256 verification, workers expand detail meshes with the shipping Rust SCMESH codec in isolated Wasm instances. Admission rechecks generation, decoded bounds and index safety. Texture delivery produces RGBA8 or device-ready BC3 blocks. A device without BC3 support still uses the renderer's existing expansion on upload. Hosts blocking Workers use the same decoders with an event-loop yield between jobs. Use secure contexts with Web Crypto.

For a downloaded installation, call `await engine.validateDelivery(blob, index, signal)` before mounting. This checks every range without evicting active pages. The command-line tool also verifies the aggregate archive digest. Trust in both checks depends on receiving the correct index from the publisher.

## Meridian camera reversal

The [hardware and CPU results](../benchmarks/Partition/delivery.json) use a 575-cell scene, a brass bezel with 63 mesh pages and an engraved dial with 85 texture pages. Each of three routes runs the same 76 draws at 1280 × 720. The city partition uses a local source. The HTTP server serves the bezel and dial. A gate holds new detail requests during 12 close-up draws. The prefetch run additionally cancels an early read through a turn and injects one failed range before the close-up. All runs later flush mesh detail, turn away with demand pending and return to full detail.

| At the delayed close-up | On demand | Prefetch | Unstalled control |
| --- | ---: | ---: | ---: |
| Bezel triangles | 1,536 | 24,576 | 24,576 |
| Resident dial pages | 1 | 65 | 65 |
| Pixels different from same-frame control | 329,657 | 0 | 0 |
| Successful HTTP ranges over full route | 44 | 31 | 43 |
| Range body bytes over full route | 2,513,349 | 2,911,659 | 2,513,349 |

Both recovered images matched the same-frame control exactly on AMD RDNA 2 WebGPU. The two workers decoded 124 mesh pages across two full loads. The renderer consumed 126 prefetched blocks during the stall and cost an extra **398,310 bytes** across the route. Smaller hints can avoid fetching unused levels. The gate isolates availability, with time between preparation frames for delivery to settle. This is a correctness test on one adapter. It does not measure internet throughput or sustained frame rate.

## Repeat

Use the engine toolchain, Node 24, Python 3.11+, Playwright and a recent Chromium with hardware WebGPU. Set `CHROME_BIN` or `SCHWARTZ_PLAYWRIGHT` for custom locations. Start in the repository root with a fresh `dist/tide` directory.

```sh
cargo test --lib --features delivery,virtual_geometry,material_tiles,partition,levels,stream_budget
cargo run --release --example meridian --features partition,levels,clusters,texture_stream -- --tide dist/tide
for asset in bezel.scmesh dial.sctex city.scpart
do
  python3 tools/delivery.py --pack "dist/tide/$asset" "dist/tide/${asset%.*}.scd"
done
python3 build.py --compact --sdk-only --sdk dist/tide/sdk.mjs \
  --modules webgpu,levels,partition,virtual_geometry,texture_stream,delivery,stream_budget,water,skies,indirect,reflections,bloom,finishes,shadows
node tests/delivery_checks.mjs dist/tide
node tests/delivery.mjs --cpu --dir dist/tide --out dist/tide/cpu
node tests/delivery.mjs --hardware --dir dist/tide --out dist/tide/gpu
python3 benchmarks/Partition/delivery_results.py dist/tide/cpu dist/tide/gpu
```

Compare `before-delayed.png`, `after-delayed.png` and `control-delayed.png` in the GPU output. The runner reads the actual WebGPU presentation texture before display and saves lossless PNGs. The headless run uses the same SDK and Wasm with inert GPU imports and writes telemetry only.
