# Shared streaming budgets

Use the optional `stream_budget` module to make cells, virtual meshes, material tiles, radiance and shadow pages share a single allowance. It depends only on `renderer`. Choose the other modules individually. Each selected cache retains its own limits as upper bounds.

## Set a policy

The [Meridian scale measurements](../benchmarks/Hierarchy/scale.md) compare all three profiles at a fixed resolution, with separate results for distinct streamed meshes and repeated instances.

Add `stream_budget` to the game manifest's `[engine].modules` list or to `build.py --modules`. Configure the engine before mounting assets or between frames.

```js
engine.setStreamingBudget("constrained");
await engine.mountPartition("/maps/city.scpart");
await engine.mountGeometry(slot, "/maps/bezel.scmesh");
await engine.mountTexture("/maps/dial.sctex");

engine.draw(1 / 60);
const frame = engine.streamingStats();
console.table(frame.clients);
console.log(frame.peak, frame.firstUsefulMs);
```

The base level must already contain the meshes used by the world pack and the appropriate actors and materials. The [Tide Clock run](#reproduce-the-tide-clock-run) builds a matching set.

| Profile | CPU | GPU | Detail range window | Work per tick | Priorities in client order |
| --- | ---: | ---: | ---: | ---: | --- |
| `constrained` | 3 MiB | 6 MiB | 192 KiB | 3 | 5, 3, 5, 2, 2 |
| `balanced` | 12 MiB | 28 MiB | 1 MiB | 12 | 5, 5, 4, 3, 3 |
| `quality` | 32 MiB | 96 MiB | 4 MiB | 48 | 6, 8, 6, 4, 5 |

The client order is cells, geometry, tiles, lighting, shadows. Priorities are positive weights from 1 through 256. A higher number gives a client more turns and a larger share of contested memory. The work limit ranges from 1 through 512. Byte counts are unsigned 32-bit integers. A zero network window freezes new detail reads. Each setting inherits from the chosen profile, defaulting to `balanced` for a settings object.

```js
const limits = engine.streamingProfile("balanced");
engine.setStreamingBudget({
    ...limits, networkBytes: 512 * 1024, work: 6,
    priorities: {cells: 8, geometry: 3}
});
engine.setStreamingBudget(null);  // Return to independent scheduling.
```

Rust games can call the same policy directly.

```rust
use schwartz::{engine::Engine, stream_budget::{Budget, CELLS}};

fn configure(engine: &mut Engine) -> Result<(), &'static str> {
    let mut budget = Budget::BALANCED;
    budget.priorities[CELLS] = 8;
    budget.network_bytes = 512 << 10;
    engine.set_stream_budget(Some(budget))
}
```

Call `engine.stream_stats()` after drawing. Pass `None` to restore independent scheduling. That is also the starting mode for an engine built with the module. While independent, the browser's `streamingStats()` returns `null`.

## What the limits cover

| Client | CPU payload | GPU payload | One work slot |
| --- | --- | --- | --- |
| [Cells](partition.md) | Directory including coarse proxies, decoded resident cells | Shared meshes belong to the base level | One detail-cell request |
| [Geometry](virtual_geometry.md) | Mesh directories | Resident vertex and index pages including all roots | One mesh-page request |
| [Tiles](texture_stream.md) | Directory, page table, resident and ready tiles | Page table and physical array including padding | Up to one tile install and one new request |
| [Lighting](radiance.md) | Fixed RGBA8 radiance atlas reservation | Same atlas reservation | One field update |
| [Shadows](shadow_pages.md) | Virtual page table | Depth atlas at four bytes per texel | One virtual page render |

The policy reserves all pinned data and the entire outstanding transfer window before dividing spare space. It caps allocations at each cache's own limits, rounds down to whole slots or atlas tiers and reuses remaining space for decoded cells and mesh pages. In the largest tile layouts several slots share one physical layer. The policy charges any unused slots in that layer as well.

Work and network turns use separate weighted round-robin schedules. A transfer can take the entire available window on its turn. A range larger than the window stays on its coarser representation. Both newly requested bytes per tick and outstanding detail bytes are bounded by `networkBytes`. Local sources follow the same admission policy. Directory and root reads at mount time are reported separately in the test. The browser may group adjacent requests into one HTTP range.

A successful policy change resets the peaks. If the coarse set, minimum atlases or already outstanding transfers cannot fit, the engine refuses the change and keeps the previous configuration. A candidate mount must also pass this check before replacing an active asset. Reconfiguration can force an atlas resize and replay of still-resident slots. Prefer switching profiles at a scene boundary.

Use `clients` to inspect pinned bytes, granted ceilings, actual charges, work and deferred turns. The deferred counter counts ticks in which a configured client lacked a work or network grant. Some of those turns may have been idle. `cpuBytes` includes the currently outstanding encoded payloads. `peak` retains maxima sampled at the end of each draw. `firstUsefulMs` measures browser engine construction through the first submitted draw with visible primary triangles. The capture test separately times the first nonblank surface readback.

These limits apply to cache payloads. General render targets, ordinary cascaded shadows, the base scene, source files, duplicate draw lists, allocator and driver overhead, GI scratch storage and transient decode or upload buffers are outside this accounting. Work counts are admission units. A delayed response may finish on a different tick than the one paying for its request. Use the [profiler](budgets.md) to measure frame cost separately.

## Reproduce the Tide Clock run

The [Meridian generator](../examples/meridian/tide.rs) adds a 24,576-triangle virtual brass bezel and an 85-page engraved dial to a 575-cell coastal city. Six 24-frame shots traverse the harbor, approach the clock, zoom into its dial, visit two canal districts over 600 m apart and return. The renderer uses the same camera and quality setting in both runs. Every draw starts at a fixed 1/60 s simulation step. Waiting for all issued ranges before advancing the next step isolates the admission decision from network timing.

Use Rust with the Wasm target, Python 3.11+, Node 22+ and Playwright with Chromium. The runner serves exact local HTTP 206 responses. Set `SCHWARTZ_PLAYWRIGHT` to a Playwright entry point and `CHROME_BIN` to the browser executable if using a custom installation. Each output directory must be new.

```sh
cargo test --lib --features stream_budget,partition,virtual_geometry,texture_stream,radiance,shadow_pages,levels
cargo run --release --example meridian --features partition,levels,clusters,texture_stream -- --tide dist/tide
python3 build.py --compact --sdk-only --sdk dist/tide/runtime.mjs \
  --modules webgpu,levels,partition,virtual_geometry,texture_stream,radiance,shadow_pages,stream_budget,water,skies,indirect,reflections,bloom,finishes
for width in 960 1920
do
  node tests/stream_budget.mjs --cpu --width "$width" --dir dist/tide \
    --sdk dist/tide/runtime.mjs --out "dist/tide/cpu-$width"
  node tests/stream_budget.mjs --hardware --width "$width" --dir dist/tide \
    --sdk dist/tide/runtime.mjs --out "dist/tide/gpu-$width"
done
python3 benchmarks/Partition/stream_results.py \
  dist/tide/cpu-960 dist/tide/gpu-960 dist/tide/cpu-1920 dist/tide/gpu-1920
```

The headless test uses the same SDK and Wasm with inert GPU imports. It records atlas dimensions, compares independent scheduling against fully granted `quality` and also exercises delayed replies, atomic refusal, profile changes and pinned-only rendering with no network. The hardware pass reads seven matched swap-chain images per profile. Its `results.json` contains per-frame cameras, geometry and residency, work and transfer counts. The [summary checker](../benchmarks/Partition/stream_results.py) verifies the frame states and 32-bit camera samples against the headless run, then checks all saved PNG hashes and dimensions.

## Recorded WebGPU trial

Chromium 155 on AMD RDNA 2 rendered 144 frames per profile and resolution. [Measured inputs, peaks, work totals and image hashes](../benchmarks/Partition/stream-budget.json) come from the same SDK. All five clients received work. The coarse geometry and tile stayed resident and every view had visible primary triangles and city proxies. The unthrottled `quality` run matched the independent schedule's frame states and total bytes in both headless comparisons.

| Resolution | Policy | CPU peak, B | GPU peak, B | Detail window peak, B | Peak work | First readback |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 960 × 540 | Quality | 4,460,192 | 22,954,040 | 432,317 | 17 | 331.2 ms |
| 960 × 540 | Constrained | 1,761,488 | 6,146,864 | 139,392 | 3 | 336.6 ms |
| 1920 × 1080 | Quality | 5,481,552 | 23,381,192 | 632,416 | 23 | 307.0 ms |
| 1920 × 1080 | Constrained | 1,761,488 | 6,146,864 | 139,392 | 3 | 302.5 ms |

Each run fetched 4,742,387 startup bytes including the base level, directories and roots. At 1080p the constrained policy fetched 2,943,604 further bytes versus 7,687,004, with 74 HTTP range responses versus 69. The tradeoff is visible on the fine dial marks and some distant surfaces. Compare frames 047 and 071. A single ordered run on loopback gives no reliable speed ranking. First readback includes engine creation, asset startup and GPU synchronization and excludes fetching the SDK itself.
