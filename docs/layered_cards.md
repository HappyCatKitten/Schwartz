# Secondary surface projections

A corner can put a wall and the floor in the same capture cell. A thin illuminated panel may have a different colour on each side. An ordinary surface card represents one projection, so an entire face can be missing. The optional `layered_cards` renderer can trace two projections in one cell. It supports WebGPU, WebGL 2 and desktop GLSL.

## Use it

Add `layered_cards` to the game’s module list. It brings in `surface_cache`. Bake a matching file using the [surface card cooker](card_cook.md) and explicitly set an extra-card budget.

```sh
cargo run --release --example surface_cards --features radiance,surfaces,levels -- \
    stage.scw bounce.bin cards.bin --secondary-cards 15000 --precise-emission
```

The native API is `schwartz::radiance::cards::cook_layered(&level, &maps, config, precise_emission, secondary_cards)`. The budget is 0–131,072. Each extra card also counts towards the 524,288 total. Without the option, and when no candidates qualify, the cooker writes the original SCCARDS1 layout. A renderer without `layered_cards` rejects SCCARDS2 and keeps the previous capture installed. Both formats use `engine.setSurfaceCache(bytes)`.

To assign the same budget using authored cameras, see [Projected surface coverage](card_coverage.md). This adds a visible-surface score and can retain distinct parallel materials at different depths.

## How the second projection works

The cooker keeps the normal dominant projection as a candidate. For each cell it scores the remaining axes and, when opposite faces occupy the dominant projection, the two signed sides of that projection. Projected coverage, orientation difference, coverage of the sample centre and a bounded emission weight determine priority. The most useful candidates get the available slots. Unselected cells keep their original samples.

A ray intersects the two tangent planes independently and uses the nearer valid hit. Within a depth tolerance of 0.006 cells, opposing planes favour the front face. A dark surface can therefore occlude an emitter on the far side. Direct-light shadow rays also test both planes. The screen-space diffuse term uses the closest matching normal and plane. [Transport links](transport_links.md) store the winning texel and its original sampling weight. [Radiosity](radiosity.md) uses the same primary card IDs and per-card ray rotations at every budget.

The capture is still a coarse representation. Each projection has only four texels and a cell can keep only one additional face. Tiny off-centre features and overlapping parallel surfaces facing the same way can be lost. Near a capture boundary, a second projection cannot repair missing geometry outside the box.

## Measurements

The [GPU check](../tests/layered_cards.mjs) places a 6 m square red and blue source between two parallel diffuse walls. It integrates the exact rectangular form factor for each receiver centre, including the tracer’s small starting offset. With 20 rays per card, the sum of absolute transfer errors divided by the summed reference fell from 52.68% to 5.45% on AMD RDNA 2. Brightness on the previously missing side reached 99.75% of the reference. Reversing the stored order did not change the result. The test also checks coincident faces, a perpendicular shadow blocker and all 36,864 bytes of the WebGPU cached solution against ordinary tracing.

```sh
node tests/layered_cards.mjs
node tests/layered_cards.mjs --hardware
node tests/transport_links.mjs --hardware --room --precise-emission --layered-cards
```

The first two commands use Playwright with SwiftShader or a hardware adapter. Both run WebGPU and WebGL 2. The third uses Lightwell with an actual moving lamp, emitter guides and 15,682 additional projections.

### Lower Sector

These measurements use the original 60 × 30 × 60 m region with a 0.375 m pitch. The Street and Bridge cameras are frozen in daylight, 768 × 432 at quality 2. All three use the same material table and optional emission precision. The table counts visible in-volume pixels with a valid captured sample, normal dot product at least 0.65 and tangent-plane error at most 0.2 cells. It measures geometric agreement with actual rendered depth and normals, independent of the final grade.

| Extra cards | Static bytes | Street matches / 248,851 | Bridge matches / 307,462 | Street missing in coverage view |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 18,468,864 | 168,873 | 222,237 | 69,362 |
| 15,000 | 19,240,960 | 181,875 | 230,179 | 56,538 |
| 68,459 | 22,009,856 | 202,213 | 266,879 | 36,944 |

The last column counts pink pixels in the WebGPU diagnostic. This view uses a separate plane-distance threshold of 0.17 cells. At the largest budget, the final mean scene-linear HDR value changed by only 0.16%. Better surface coverage does not guarantee a large change in displayed brightness. A stricter test with 0.85 normal agreement, plane error at most 0.08 cells and coverage above 0.2 raised the Street match count from 155,652 to 186,526.

To repeat the geometry and coverage check, use a local stage built with `layered_cards` and the [precision test prerequisites](card_gpu.md#reproduce-the-lower-sector-precision-comparison).

```sh
python3 tests/showcase/card_precision.py --site dist/site/scenes/lower-sector --layers > layers.json
```

The [comparison](../tests/showcase/card_layers.mjs) reads the rendered opaque depth and normals once per camera, reconstructs the world positions and tests them against all three captures independently. It also checks the coverage diagnostic and compares the ordinary and cached solutions if the SDK includes `transport_links`. The output contains untimed measurements. The `precise`, `capped` and `full` entries request 0, 15,000 and 131,072 secondary cards respectively. Only qualifying cells use the budget.

### GPU costs

WebGPU timestamps on AMD RDNA 2, same Street view, milliseconds per pass. These are medians of three runs of twelve warmed samples. The test disabled the render graph and adaptive probes, and requested up to 4,194,304 samples per frame so one complete 12-ray transfer fit in one pass. Direct lighting changed slightly between samples. Probe gather and gloss timings use a settled frame. Replay uses previously recorded links and excludes the initial trace and direct relight.

| SDK and extras | Full direct | One transfer | One replay | Probe gather | Gloss rays | Replay storage |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary SDK | 1.411 | 30.803 | 0.489 | 0.597 | 0.301 | 21.11 MiB |
| Layered SDK, 0 | 1.476 | 30.105 | 0.491 | 0.584 | 0.301 | 21.11 MiB |
| Layered SDK, 15,000 | 1.805 | 34.362 | 0.565 | 0.616 | 0.307 | 22.70 MiB |
| Layered SDK, 68,459 | 3.019 | 49.304 | 0.988 | 0.704 | 0.341 | 28.38 MiB |

Use a smaller budget to spread ordinary transfers across frames. The default 196,608 rays permit 32 rows per frame at quality 2. One transfer takes 13 slices at 0 or 15,000 extras, and 17 at 68,459. Completely static scenes skip unchanged transfers. For frequent lighting edits, the optional [link cache](transport_links.md) trades memory for faster updates. On this scene a 15,000-card budget removed 18.5% of the diagnostic gaps for 4.2% more static storage. The full budget removed 46.7% at the cost of 19.2% more static storage and a much longer initial trace.

## SCCARDS2 layout

The five images have the same dimensions, formats and order as [SCCARDS1](card_cook.md#sccards1-file-layout). No extra sampler, binding or frame uniform is needed. The header starts with `SCCARDS2`. The little-endian word at offset 20 is the total number of cards, and offset 40 stores the extra count. Bytes 44–63 are zero. Primary cards come first, followed by extra cards.

For occupied paired cells only, bit 7 of the field’s blue byte is set. The one-based primary ID is `R + 256*G + 65536*(B & 15)`. Let `M` be the alpha byte of the primary metadata pixel. Its low two bits give the axis. The other bits complete a 17-bit rank.

```js
const rank = (M >> 2) * 2048 + ((B >> 4) & 7) * 256 + A
const secondaryIndex = totalCards - 1 - rank
```

Here `A` is the fourth field byte. Only empty cells use it for distance. The secondary index is zero-based, and its metadata must point to the same cell with an axis of 0, 1 or 2. The loader validates both directions of every reference before uploading any data.
