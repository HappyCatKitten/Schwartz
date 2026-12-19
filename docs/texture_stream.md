# Tiled virtual textures

Enable `texture_stream` to cook and page large RGBA8 images in Rust without a renderer or third-party crates. Add `renderer` to share one streamed base-color image across surfaces on desktop GL and WebGL 2. A verified 128 × 128 overview stays in slot zero throughout a mount. Zooming into a sign or map fetches the visible detail, while missing tiles display the nearest resident ancestor.

## Author a material

```rust
use schwartz::texture_stream::{cook_with, Options};

fn pack_poster(rgba: &[u8]) -> Result<Vec<u8>, String> {
    cook_with(4096, 2048, rgba, Options { repeat: false, srgb: true })
}
```

Save the returned bytes as `poster.sctex`. Supply tightly packed consecutive rows, with row zero at `v = 0`. Each side must be a power of two from 128 through 16,384. `cook(width, height, rgba)` defaults to repeating sRGB. For signs, use clamped edges and model the UVs with the top-left vertex at `(0, 0)`.

The cooker filters complete images before splitting them. Each step halves both axes independently until each reaches 128. It averages sRGB in linear light with 16-bit intermediate precision. Alpha is averaged separately as a linear scalar. Each tile has a two-texel gutter sampled from its neighbours at that mip, including diagonal corners. At outer edges the gutter wraps or extends the edge pixel.

Set the actor material's texture to `scene::finish::STREAMED` (`-6`). Use ordinary style-zero vertices and white material and vertex colors to show the original RGB. Lighting still applies. The current shader ignores streamed alpha. All streamed actors share the same mount.

## Deploy

Use `--texture poster.sctex` with the level in the game builder. The default embedded build includes the whole archive. Use `--stream` to ship a separate asset and load ranges on demand. A memory-backed or embedded asset still pays the storage cost of the full encoded archive. For a desktop host, `engine.mount_texture(Asset::open(path)?, Budget::default())?` reads from a seekable file. `engine.texture()`, `engine.texture_mut()` and `engine.unmount_texture()` expose the live cache and mount lifecycle.

```js
// In a browser SDK build with texture_stream enabled
const image = await engine.mountTexture("./poster.sctex", {slots: 32, uploads: 2});
console.log(image.initialBytes, engine.textureStats());
engine.setTextureBudget({slots: 64});
// To remove it later, await engine.mountTexture(null).
```

The browser accepts a URL, File, Blob, Uint8Array, ArrayBuffer or reader with `read(start, length, signal)` returning exactly that range. Serve stable, untransformed bytes with HTTP 206 and exact `Content-Range`. For cross-origin hosting expose the range and ETag response headers. A server returning a full HTTP 200 response fails the mount. The SDK first fetches the 64-byte header, then the remaining directory and root together. It coalesces adjacent requested tiles up to 1 MiB per read and aborts obsolete groups. A failed replacement leaves the current image intact.

| Source pixels | Pages | Archive bytes | Directory + root bytes |
|---|---:|---:|---:|
| 2048 × 2048 | 341 | 23,767,764 | 71,124 |
| 4096 × 2048 | 683 | 47,605,164 | 72,492 |
| 4096 × 4096 | 1,365 | 95,140,564 | 75,220 |

## Set a budget

| Rust field | Default | Range | Meaning |
|---|---:|---:|---|
| `slots` | 64 | 1–1,024 | Resident tiles including root |
| `uploads` | 4 | 1–128 | Cap on new requests and separately on new installs per update |
| `pending` | 12 | 1–128 | In-flight requests plus verified replies awaiting installation |
| `transfer_bytes` | 278,784 | 69,696–67,108,864 | Maximum bytes requested per update, rounded down to whole pages |

JavaScript uses `transferBytes`. `Cache::set_budget` applies a validated budget in place. Shrinking drops slots beyond the new bound. The remaining slot numbers stay stable. Root bootstrap and replay after an atlas reallocation or context restoration are outside the incremental upload limit. Network completions from different updates can arrive together.

At the default budget the cache can hold 4,460,544 bytes of tile pixels on the CPU, plus a GPU backing of the same size, metadata and up to 836,352 bytes of staged replies. Host transport buffers are extra. The GPU packs one, two or four tiles per array layer depending on the slot count, rounding up to a whole layer. The maximum array dimensions are 264 × 264 × 256.

Read `stats()` to distinguish `demanded` unique visible tiles, `wanted` target pages including the root, `limited` exact requests omitted by the budget, and `fallbacks` visible tiles sampling coarser data. `resident` includes the root. `bytes` counts resident CPU pixel data. `pending` and `ready` track network and staging queues separately. `requested`, `uploads`, `evicted`, `faults`, `canceled` and `bytes_read` describe one update interval. `total_read` includes the directory and root. `total_uploads` counts installations including the root, excluding replays. Browser `reads` and `received` measure the source, which can include transfers canceled before entering the cache.

## Integrate a custom host

```rust
use schwartz::texture_stream::{Asset, Cache, Demand};

let mut cache = Cache::new(Asset::from_bytes(archive)?);
let changed = cache.update(&[Demand { min: [0.20, 0.3], max: [0.26, 0.4], mip: 0 }]);
for upload in cache.take_uploads() {
    write_slot(upload.slot, upload.bytes);
}
if changed {
    publish_table(cache.table_size(), cache.page_table());
}
```

Call `update` once per frame with the union of visible UV footprints. Mip zero is finest. Rectangles are half-open, equal endpoints select a point, mip indices clamp, and nonfinite rectangles are ignored. Span a repeat seam with coordinates such as `0.94` to `1.05`. Row masks merge overlapping requests. When demand fits, the cache requests only the exact pages. Under pressure it refines visible regions from coarse to fine and retains parents for incomplete coverage. A static view settles without cycling through more tiles than it can hold. A verified incoming page replaces the least recently used unprotected slot.

For a custom range host, use `Catalog::prefix_len(&header)?` to bound the directory read and `Asset::external(&directory, &root)?` to bootstrap. The directory includes the header. Each item from `take_requests()` carries `generation`, `ticket`, `page`, `offset` and `length`. Keep the whole request and pass it to `finish_request(request, &payload)` when the exact range arrives. A verified response enters the ready queue until the next update. Stale or duplicate responses return `Ok(false)`. Check `pending(request)` to abort unused work. `fail_request` and damaged replies defer retry by 30 updates. `cancel_request` releases the ticket without penalizing the page. A failed read leaves existing pixels intact. `Asset::embedded` borrows static bytes and `Asset::from_bytes` takes ownership.

Upload dirty slots **before** publishing changed mappings. `replay()` marks all resident tiles and the table dirty. `lookup(mip, x, y)` returns the resolved page, physical slot and resident mip. `tile(slot)` exposes the actual pixel bytes. The table at sampler 28 is nearest-filtered RGBA8. For finest-level tile dimensions `W × H`, its dimensions are `W × H * (max_mip + 1)`. Texel `(x, y + mip * H)` contains `[slot_low, slot_high, resident_mip, 255]`. Unused space is zero. Recompute the fractional UV using the **resident** mip's tile count before indexing sampler 29. Within one physical tile, sample `(2 + 128 * local_uv) / 132`.

Schwartz estimates demand by clipping visible meshes up to 512 triangles, with 8,192 triangles of work per frame. Larger surfaces and exhausted budgets use bounding data. Virtual geometry pages request the penultimate mip. Reflections reuse main-view residency and the pinned root. The fragment shader selects an integer mip from UV derivatives and bilinearly samples a single tile. Current limits include no cross-mip blending, anisotropic filter or separate streamed normal channel.

## SCTILE version 1

All integer fields are little-endian u32. The 64-byte header starts with `SCTILE\0\x01`. Bytes 8 through 47 store directory length, file length, width, height, max mip, flags (bit 0 repeat, bit 1 sRGB), page count, tile edge 128, gutter 2 and physical page size 69,696. Bytes 48–51 hold the CRC-32 of the entire directory excluding those four bytes. Bytes 52–63 are zero. The rest of the directory contains one CRC-32 per page in page order.

Pages follow immediately as contiguous uncompressed 132 × 132 RGBA8 tiles. Page zero is the coarsest level. Subsequent levels descend toward mip zero in row-major order per level. Page `p` starts at `directory_bytes + p * 69696`. The fixed layout permits direct reads without an offset table. CRC checks detect accidental damage. They do not authenticate the publisher.

Run `cargo test --release --no-default-features --lib --features texture_stream texture_stream` for the cooker, directory validation, gutter, fallback, LRU, retry, cancellation, resize and replay tests.
