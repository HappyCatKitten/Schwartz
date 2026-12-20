# Material streaming zoom

The fixture builds an original alley from procedural geometry and maps.
Both builds use the same positions, lights, camera path, geometry and
source base colours. The legacy build samples one uncompressed colour
atlas using mesh UVs remapped into its three regions. The second uses
local mesh UVs and three indexed materials with BC3 colour, tangent
normal, ORM and emission. The comparison includes colour compression.

From the repository root, install the WebAssembly Rust target and
Playwright with Chromium, then run

```sh
cargo test --release --lib --features material_tiles,renderer,levels,stream_budget
python3 -m unittest tools.texture_test tools.partition_test
bash benchmarks/Materials/build.sh /tmp/materials
node benchmarks/Materials/zoom.mjs --site /tmp/materials --out /tmp/zoom-1 --hardware --webgl --rgba
```

Use a fresh output directory. Set `SCHWARTZ_PLAYWRIGHT` to an absolute
Playwright entry point and `CHROME_BIN` to a Chromium executable if needed.
The hardware option rejects software adapters. WebGPU runs by default.
The two extra switches also run WebGL 2 and a WebGPU device created
without BC compression. No external server or asset download is required.

The test serves real HTTP 206 ranges on loopback. It starts with one pinned
slot, then moves for 36 samples with seven slots and two uploads per frame.
It checks visible actor IDs, dark pixels and empty background in every
moving sample. It records fallback frames and evictions and inspects
actual texture writes for matching layer, plane offsets, format and byte
length. At each endpoint it expands the budget, waits for full detail,
checks one additional stable frame and reads the display and actor-ID
textures. A camera or actor-coverage mismatch, identical before/after
hashes, a partial group or a texture fault fails the run.

`zoom.json` records each device, capture hash, range count, visibility
metrics and upload counts. The eight WebGPU PNGs are exact 1280 × 720
display readbacks for the sign overview and the three settled comparisons.
The shader resolves all map channels from a single table lookup.
The Rust tests separately compare horizontal and vertical overlap texels
across every channel and mip, corrupt each plane and replay a moving
pressure test. This validates coverage, same-mip gutters and synchronized
fallback. It does not measure perceptual quality or benchmark frame rate.

## Hardware results

The matched Sector 07 zoom uses one 1024 × 1024 colour atlas before and
three indexed material sets after. The camera, vertex positions, lights and
source colours match. The new path streams BC3 base, tangent normal, ORM
and emission maps as one page. A bad map rejects the entire page.

Each archive is **5,924,564 bytes**. The first 70,100 bytes contain the
directory and permanent overview. Each extra group is 69,696 bytes, with
four equally sized compressed maps in the new build. The optional module
added 13,512 Wasm bytes to this particular small-profile SDK build
(198,253 → 211,765). These numbers describe these two builds.

| 1280 × 720 hardware run | Completed detail pages | Bytes received | GPU bytes per page |
| --- | ---: | ---: | ---: |
| WebGPU before | 70 | 4,948,820 | 69,696 |
| WebGPU BC3 after | 70 | 4,948,820 | 69,696 |
| WebGL 2 before | 70 | 4,948,820 | 69,696 |
| WebGL 2 after | 69 | 4,879,124 | 278,784 |
| WebGPU RGBA control before | 70 | 4,948,820 | 69,696 |
| WebGPU RGBA control after | 70 | 4,948,820 | 278,784 |

All six runs issued 70 detail requests. Received bytes agree through the
wall. The WebGL 2 after run completed one fewer range payload during the
road move. That difference is exactly one 69,696-byte page and is consistent
with obsolete demand being cancelled before delivery. This recording does
not identify a particular cancelled ticket. Each run uploaded 102 groups
including replays after atlas resizes and evicted 51 pages. The 102 groups
are GPU writes, separate from completed network pages.

All 36 moving frames in each run had zero near-black material pixels and
zero uncovered background pixels. Each endpoint converged with zero pending
pages or mip fallbacks. There were zero texture faults. Across the two full
hardware trials, all 24 corresponding PNG hashes matched, including the
road after frame on WebGL 2. Within each backend, before and after differ
at every capture but match camera and visible actor coverage.

The CPU suite checks exact decoded gutter equality across X and Y at all
mips and on all channels, complete rejection of damaged groups, bounded
fallback, malformed headers, fallback memory cost and independent builds.
The shader uses one table entry and coordinate for all channels. Different
parts of the scene can still resolve different levels under pressure.
Emission uses the engine's existing scalar G-buffer model. Mobile ASTC
and ETC2, independent map transforms and transparent surfaces are outside
this archive format.

The [raw run](zoom.json) includes the adapter, image hashes and residency counts for all three paths.
