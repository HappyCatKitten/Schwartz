# Cached diffuse transport on WebGPU

When a lamp moves, the ordinary [radiosity solver](radiosity.md) discards the old indirect solution and waits for a quiet frame to start a new one. In a room with fixed walls, the same rays still hit the same walls. The optional `transport_links` module records where those rays land. After the initial recording it can publish one or more complete, updated transfers **on the frame of the lighting edit**.

## Compare the moving lamp

[Play the split recording](https://happycatkitten.github.io/Schwartz/#upgrades/16) or open the [interactive globe](https://happycatkitten.github.io/Schwartz/#demo/lightwell/100/globe/2/motion). Toggle **Reuse hits** on WebGPU. Watch the illuminated side of the engraved rings as the lamp passes behind the sphere. Both views request two additional bounces. During continuous motion, the ordinary path keeps direct lighting and screen probes but cannot finish either additional bounce. **Reset lamp** restores the original position and lets it settle. WebGL 2 uses this ordinary path. The synchronized video works on either renderer.

The globe has 131,244 surface samples. The test allows up to 12,582,912 lookups per edit and uses 23,158,784 bytes of link storage. Moving the shutter changes visibility and requires recording new paths. See the [city measurements](../benchmarks/Surface/transfers.md) for a larger scene.

## Use it

```sh
python3 build.py --compact --modules transport_links,card_guides,card_occluders \
    --sdk-only --sdk dist/room.mjs
```

```js
import {createEngine} from "./room.mjs"
const engine = await createEngine(canvas, 0)
engine.setSurfaceCache(cards)  // Uint8Array containing an SCCARDS1 capture
engine.quality = 2
engine.setRadiosity(2, 196608)
engine.setTransportLinks(true, {maxBytes: 33554432, maxLookups: 4194304})
engine.draw(0)
console.log(engine.lightingStats().transportLinks)
```

Both options shown are defaults. Keep drawing through the initial recording. A return value of `true` means the WebGPU device accepted the request. Check `state` after drawing for actual eligibility. WebGL 2 returns `false` and keeps ordinary radiosity. Native OpenGL also keeps the ordinary solver. The extra pipelines and buffer are created only when the module is enabled, the surface cache is active and both budgets fit. The first activation can incur pipeline creation latency.

Use `setTransportLinks(false)` to return to ordinary transfers. Setting zero bounces, drawing at quality zero, removing the capture or turning off all cache consumers also releases link storage. Settings survive a remount. Omitting `transport_links` from the build removes the API and the extra shader entry points.

## Two budgets

- `setRadiosity` controls the usual ray budget. It caps the number of visibility samples recorded each frame. Lamps can move throughout recording. Until all rows are ready, readers see only a valid previous solve or direct illumination.
- `maxLookups` limits replay separately. A complete iteration costs at most `512 × ceil(cards / 512) × raysPerCard` lookups. The count conservatively includes padded entries, empty cards, misses and rejected backs. Allowed range is 1 through 41,943,040. If the limit admits fewer iterations than requested, the first iterations update on each edit. The remaining ones follow on quiet frames. If even one iteration is too large, the ordinary solver runs instead.
- `maxBytes` caps the extra storage buffer from 1 through 134,217,728 bytes. Its size is `512 × ceil(cards / 512) × (16 + 8 × raysPerCard)`, independent of the number of transfers. Existing direct and ping-pong atlases are shared. Adapter limits are checked before allocation. The browser's actual available VRAM can be lower than its binding limit.

For 127,294 cards and default limits the following work fits. The last recording frame can also include a full replay.

| Quality | Rays per card | Added bytes | Recording frames | Complete iterations per edit, up to 4 |
| --- | ---: | ---: | ---: | ---: |
| Medium | 6 | 8,159,232 | 4 | 4 |
| High | 12 | 14,278,656 | 8 | 2 |
| Ultra | 20 | 22,437,888 | 14 | 1 |

## Validity and weighting

The [planner](../src/render/cache/radiosity/links.rs) schedules transfers after direct relighting and before the camera gather. [Recording](../web/gpu/transport_links.wgsl) and [ordinary tracing](../web/gpu/radiosity.wgsl) share the card location, normal, direction sequence, intersection and importance sampler. The GPU stores three floats of reflectance, a count, and each accepted direct-atlas texel address with its full 32-bit weight. That weight includes coverage and the combined probability density of both sampling proposals when [guides](card_guides.md) are enabled. Rejected directions still count in the denominator. The gather order and shared-exponent output packing are unchanged.

Each replay reads direct radiance from the **current** relit quadrant. Only subsequent iterations add the previous complete transfer from that card. Pass boundaries separate storage writes from reads and the two output atlases alternate. There are no CPU readbacks in the runtime path. An unchanged, fully solved room issues no replay work.

- Local light motion, intensity and color updates reuse visibility. So do camera cuts, resize and changes to the ray budget.
- Installing a capture replaces its geometry, materials, emission and guide table together. Quality changes select another sequence. Both require recording again. With guides, changes in emission scale, sun power or ambient intensity can change the proposal distribution and invalidate links as well.
- A registered black shutter can block rays. A change to its pose or membership invalidates the record. A registered box that can emit or reflect light needs hit-dependent shading at an arbitrary point. The planner uses ordinary radiosity while such a box is active. Only geometry known to the surface cache can affect these paths.
- Frequent changes to visibility or guide selection can prevent convergence. Constant motion of a point lamp by itself does not. This is the same finite, diffuse estimator as ordinary radiosity, including its capture resolution, finite trace range and omitted glossy scattering.

## Inspect progress

`lightingStats().transportLinks` reports `supported`, `enabled`, `state`, `ready`, both limits, `requiredBytes`, `allocatedBytes`, `builtRows`, `generation`, `iterations` and the conservative `lookups` charged this frame. Recording starts a new generation. States are `off`, `idle`, `recording`, `ready`, `memory-limit`, `lookup-limit`, `dynamic-hit` and `unsupported`. The latter four select the ordinary path. In `lightingStats().radiosity`, `written` continues to count traced rows, `passes` includes replay draws, and `visible` is the number of complete transfers the screen and world queries may use.

## Reproduce the checks

```sh
cargo test --locked --lib --features transport_links,card_guides,card_occluders
node tests/transport_links.mjs --timings
node tests/transport_links.mjs --unguided
node tests/transport_links.mjs --hardware --timings
node tests/transport_links.mjs --hardware --room --timings --images /tmp/linked-room
```

The [test](../tests/transport_links.mjs) compares the decoded indirect atlas at five moving lamp positions against fresh, converged ordinary solves. A small scene with cutouts, a partial row and dissimilar facing panels also exercises budget limits, progressive updates after an edit, black and emissive shutters, blackout, quality changes, camera cuts, toggles and failed remounts. The room run cooks the Lightwell assets, compares a 640 × 360 scene-linear RGB frame at a matching probe phase, and can write the reference and both moving views as PNGs.

On AMD RDNA 2 with guides, the 127,294-card room matched the ordinary two-transfer atlas at all five positions. The ordinary moving frame differed from its settled reference by 9.37% of the reference's summed absolute RGB. The linked frame matched the reference exactly for that sample. The ordinary estimator is the reference for this test. Physical accuracy against a path tracer remains unmeasured.

### Measured cost

The test temporarily raises the recording budget to 4,194,304 rays so a full recording or one ordinary iteration fits in one pass. Each sample changes the lamp, then draws until the same requested number of iterations is visible. The table gives median WebGPU timestamp sums **for the selected pass group only**. Rendering the view, direct relighting, CPU overhead and synchronization are separate. A warm replay has already paid the recording cost.

| Device, guided unless noted | Cards | Iterations | Edits | Ordinary traces | Full recording only | Warm replay |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| AMD RDNA 2, Lightwell high | 127,294 | 2 | 16 | 35.39 ms | 18.37 ms | 0.433 ms |
| AMD RDNA 2, Lightwell high, unguided | 127,294 | 2 | 16 | 37.04 ms | 20.33 ms | 0.449 ms |
| AMD RDNA 2, panels ultra | 1,302 | 3 | 16 | 2.12 ms | 1.42 ms | 0.107 ms |
| SwiftShader, panels ultra | 1,302 | 3 | 4 | 141.67 ms | 147.35 ms | 2.18 ms |

On guided Lightwell the separate direct relight pass took 0.112 ms for both ordinary and warm replay edits. With the larger test budget the ordinary solver needed four frames from the lamp edit through publication. Warm replay needed one. Median synchronized wall time to the same visible result was 47.35 ms and 4.00 ms respectively, including repeated view rendering. These figures measure convergence after discrete edits. Under continuous movement the ordinary solver skips the transfer pass entirely. Enabling links in that case adds replay work and brings back the missing transfers.

The panel cache used 270,336 bytes. Both panel and room tests observed zero difference in decoded atlas RGB across the five matched lamp poses on the measured devices. Software rendering can pay a steep setup cost. Repeatedly enabling the module, creating the pipelines, recording and replaying took a median 293 ms of synchronized wall time for the SwiftShader panels. Keeping the record live reduced the next edit to 10.8 ms. The timing command reports whether the adapter exposed timestamps and always reports wall time.

For a compact Lightwell SDK with the same level, guides, registered-box support, profiling, reflections and render graph, adding `transport_links` increased WebAssembly from 259,272 to 262,144 bytes and the complete generated module from 403,480 to 410,137 bytes.
