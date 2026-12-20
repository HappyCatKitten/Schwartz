# Projected surface coverage

The [surface cache](layered_cards.md) can spend its second-card budget on surfaces visible from an authored camera path while retaining off-camera corners and emissive pairs. This is an optional **offline** choice. Games can still load the resulting SCCARDS2 file with `layered_cards` and `setSurfaceCache`.

## Cook from source

Supply one or more world-space cameras. Each `--view` takes position in metres, yaw and pitch in radians, vertical field of view in degrees and the raster width and height in samples.

```sh
cargo run --release --example surface_cards --features radiance,surfaces,levels -- \
    stage.scw bounce.bin cards.bin --precise-emission --secondary-cards 15000 \
    --view -17.48 0.70 -21.14 2.6005 0.2653 56.58 640 360 \
    --view -14.23 14.06 30.65 0.4468 -0.2269 56.58 640 360
```

These coordinates are rounded for illustration. `examples/showcase/rebuild.py` and `examples/showcase/bake/cards.py` accept `--card-coverage` with `--secondary-cards`. This passes every authored Lower Sector camera at full input precision and 640 × 360 samples to the cooker. Omitting `--card-coverage` retains the earlier allocation.

For another scene, use `schwartz::radiance::cards::cook_coverage(&level, &maps, config, precise, budget, &views)`. A `CaptureView` contains a scene `Camera` and `size: [width, height]`. Supply 1–16 views, dimensions of 1–4,096 and at most 2,097,152 samples total. Pick the view sizes to weight important shots and use a representative path. The budget remains at most 131,072 extra cards and 524,288 total cards. Both the bytes and allocation counters are returned.

## What changes

* The cooker retains the object and material identity of each static surface while rasterizing signed, orthographic material patches on the three dominant axes. Six signed visibility bits per material record which sides actually have support. Imported UVs, opacity masks and emission use the original filtered radiance table.
* A separate depth buffer for each authored view rasterizes the original triangles. It clips the near plane, interpolates attributes with perspective correction and rejects transparent and back-facing samples. Visible samples are linked to occupied capture cells. No screenshot, scene name or object label enters selection.
* Each candidate competes on the change in support relative to the existing primary projection. Plane agreement, normal agreement, coverage and owner identity enter the score. Square-root weighting reduces the effect of large nearby surfaces. A base geometric score retains useful off-camera candidates. Opposed fragments within 0.55 cells get thin-wall priority. Bounded emission weights protect luminous pairs. A second parallel material at another depth must improve visible support to qualify. A hidden bright surface alone cannot displace an opaque front.
* The cooker writes at most two 2 × 2 patches per cell. It keeps existing primary IDs, ray seeds, atlas formats and streaming behavior. No visibility buffers ship with the game. A zero secondary budget preserves the single-card binary.
* In layered builds, widely spaced screen samples can step across an entire sheet and land on the wrong wall. For a screen hit past 2.2 cell pitches the probe shader also tests the intervening interval, ending 0.6 cells before the projected hit. A nearer patch with at least half coverage takes priority. A closer hit or a clear interval keeps the full-resolution screen sample. A screen miss continues to use the normal world trace. There is at most one world trace per ray, with extra work on long screen hits.

The capture is still static and coarse. The third surface in a cell can remain missing. Surfaces outside the capture box and paths far from the authored views may receive less benefit. Geometric support counts are a diagnostic. Check actual lighting and cost on the target device.

## Reproduce the comparison

Use a local Full Lower Sector build with a 15,000-card layered atlas. The preparation script verifies the stage chunks and confirms that the hosted atlas equals one of the two equal-budget controls. It extracts the actual level and material table, then builds those controls, a dense comparison and a small independent two-sided test scene. Provide a recent Chromium with WebGPU and Playwright, or set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` to absolute paths. Use fresh output directories.

```sh
cargo test --lib --features radiance,surfaces,levels
python3 tests/showcase/card_coverage.py --site dist/site/scenes/lower-sector --out /tmp/coverage-input
node tests/showcase/card_coverage.mjs --hardware --dir /tmp/coverage-input \
    --site dist/site/scenes/lower-sector --out /tmp/coverage-city
node tests/showcase/card_coverage.mjs --hardware --fixture \
    --dir /tmp/coverage-input --out /tmp/coverage-room
node tests/layered_cards.mjs --hardware /tmp/coverage-input/room.mjs
```

Use `--software` in place of `--hardware` for the two coverage checks on SwiftShader. The runner rejects an unexpected adapter. `cook.json` reports inputs, raw cache sizes and single-run release times. Each WebGPU run writes `result.json` plus lossless PNGs copied from the canvas. The city run checks the shader, cache bytes, four diffuse bounces, history, camera values and identical geometry and normal buffers across every input. It measures the scene-linear RGB16F values before display processing and final 8-bit RGB. The test locks the daylight frame and disables adaptive probes, transport links and graph scheduling to isolate cache selection.

## Reading the results

The denser geometric control uses the previous ranking with its maximum budget. It fits 68,459 extra layers. Its result is a reproducible approximation, not physical ground truth. The same renderer, controls and shader are used on both sides. A repeat of the dense run must produce zero scene-linear and displayed error. The intended region is fixed by the two controls before considering the projected result. It contains pixels whose surfaces are represented in the dense atlas but missing in the earlier 15,000-card atlas.

An ordinary match requires a valid texel, normal dot product at least 0.65 and plane distance within 0.2 cells. The strict check uses 0.85, 0.08 cells and coverage above 0.2. The pink missing count separately comes from the actual shader's coverage view. A gross brightness excursion is a pixel with every dense channel at most 8 and any test channel above 64. Ordinary outliers use a maximum absolute difference above 16. These checks cannot exclude all possible leaks.

The opposed-face fixture uses a 6 m square red and blue emitter and two white walls, with a brighter pair of hidden faces competing for 2,304 extra cards. A direct cosine-weighted rectangle integral supplies the reference. For each of the four corner extents `a,b` and perpendicular separation `h`, sum `F(a,b) + F(b,a)`, where `F(a,b) = a / hypot(a,h) × atan(b / hypot(a,h))`. Divide by `2π`, multiply by the stored source energy and 0.98 diffuse cap. The test includes the shader's 0.19-cell origin offset. It checks all 4,608 receiver values, RGB channel isolation, reversed face order, coincident surfaces, a black rear face, and final images from both sides.


## Measured on RDNA 2

The [measurement file](../benchmarks/Lighting/coverage.json) records the shader, entry page, geometry, controls and each result. The Lower Sector test used the 08.1 Full stage with the packaged SDK and updated probe pass, in Chromium 155 at 1280 × 720. Both 15,000-card variants used **19,240,960 GPU bytes** across 197,171 occupied cells. The denser control used 22,009,856 bytes. Preparation measured 0.61 s for the original ranking and 0.80 s for the projected ranking on one run with compiled release binaries. These timings describe the offline cook only.

The cooker found 5,905 material-direction combinations on 1,009 objects, 1,007 with multiple directions. It weighted 385,513 visible samples from two 640 × 360 depth buffers. Of 70,087 candidate cells, 9,174 selected layers were thin pairs, 360 had emission priority and 106 recovered a parallel patch. These groups can overlap.

| Check | Street before | Street after | Bridge before | Bridge after |
| --- | ---: | ---: | ---: | ---: |
| Matched surfaces | 504,782 | 577,087 | 643,230 | 759,906 |
| Strict matches | 467,365 | 523,594 | 597,332 | 697,705 |
| Missing pixels in the shader diagnostic | 156,989 | 97,517 | 170,076 | 73,830 |
| Region RGB mean absolute error in 8-bit values | 0.22534 | 0.18263 | 0.23516 | 0.18272 |
| Region scene-linear mean absolute error | 0.0003002 | 0.0002063 | 0.0002471 | 0.0001968 |
| Whole-frame RGB mean absolute error | 0.24669 | 0.23001 | 0.27401 | 0.18459 |
| Whole-frame outliers above 16 | 164 | 159 | 551 | 254 |

The intended regions contained 56,699 and 102,542 pixels. The average final-image differences are small. No gross brightness excursions occurred. The dense repeats matched exactly. The cameras used to allocate these layers also form this check, so the numbers describe these two views.

The two-sided scene used 11,520 cards and 940,032 static GPU bytes in both cases. Absolute error divided by total reference energy fell from 52.71% to 5.40%. The rear receiver recovered from zero to 99.84% of its expected energy. The front retained 99.81%. In the edge-on view, the peak wrong channel in the two 80 × 120 wall interiors fell from 174 to zero. The minimum intended channel after the change was 139. Before the long-interval guard, the projected atlas alone still left a peak of 74 in this stress test. The two-sided regression in `tests/layered_cards.mjs` also passed on hardware WebGL 2 and WebGPU with the same 5.45% relative error.

## Cost of the packaged changes

The three [paired WebGPU runs](../benchmarks/Lighting/coverage-cost.json) compare the 07.4 and 08.1 Full browser packages on AMD RDNA 2. Times include the wall clock between GPU fences around ten consecutive draws, averaged per draw. Each table entry is the median of three fresh browser medians, with three batches per recipe per launch. The renderer drew a fixed pose with a settled light solve. There is no display refresh limit in this measurement.

| Regular recipe | Earlier, ms | Updated, ms | Pairs where updated was faster |
| --- | ---: | ---: | ---: |
| Street, 960 × 540 | 8.53 | 9.80 | 0 / 3 |
| Bridge, 960 × 540 | 9.69 | 10.82 | 0 / 3 |
| Freight, 960 × 450 | 9.62 | 9.32 | 3 / 3 |

The shipped change costs time on both authoring views. The third launch pair had particularly high variation, with differences of +4.13 and +3.85 ms on Street and Bridge. The two packages differ in the capture, the added checks for light leaking through walls and other engine changes. These timings cannot isolate the cost of any one shader. The file contains all five recipes, the exact positions, both page hashes and all 270 batch measurements.

To repeat, use the Lower Sector folders from the earlier and updated Pages deployments. Set `PREVIOUS` and `CURRENT` to the respective folders. The browser test uses the [showcase test environment](../tests/showcase/README.md).

```sh
for trial in a1 b1 b2 a2 a3 b3; do
    case "$trial" in a*) site="$PREVIOUS" ;; b*) site="$CURRENT" ;; esac
    node tests/showcase/sector_lighting.mjs --site "$site" --width 960 \
        --frames 10 --batches 3 --shots street,bridge,freight \
        --profile full --backend webgpu --out "cost/$trial"
done
python3 benchmarks/Lighting/coverage-cost.py cost "$PREVIOUS" "$CURRENT"
```
