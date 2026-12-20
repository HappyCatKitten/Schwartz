# Eclipse

A brass orrery sits behind the observer in a mirrored hall. Look at the narrow gold rays around the sun, the cyan orbit crossing the moon and the spaces between the balcony uprights. A separate light behind the mechanism casts an arc onto the curved lunar shell. Every part of the mechanism is outside the camera frustum in both views.

The [Rust fixture](../../examples/eclipse.rs) writes a single drawable level and two lighting captures. The [browser benchmark](../../tests/showcase/eclipse.mjs) uses that level for every shot. It holds the camera, lighting, geometry and simulation clock fixed while changing how secondary rays see the mechanism.

| Pass | Surface cache | Additional triangles |
| --- | --- | --- |
| Before | Entire installation, including the orrery | None |
| After | Hall, mirror, solar lamp, sky panel and test receiver | The same orrery and baffle as the first pass |
| Cleared control | Same hall capture | Removed with `setTraceGeometry(null)` |

Both captures have 72 × 64 × 64 cells at 0.1875 m. The mesh contains features much thinner than a cell. In the second pass, exact triangle intersections resolve those features while the [surface cache](../../docs/surface_cache.md) still supplies the rest of the world. The Rust test checks that every triangle record matches the decoded level to within 2 µm, sits behind the observer and has a unique owner and face. Replacing the complete capture with the hall capture avoids representing the same object twice.

[720p results](720.json) · [1080p results](1080.json) · [Triangle query API](../../docs/triangle_trace.md) · [Interactive tour](https://happycatkitten.github.io/Schwartz/#demo/eclipse)

## Reproduce the comparison

Run from the checkout root with Rust, the WebAssembly target, Python 3, Node, Playwright and a recent Chromium browser with hardware WebGPU and `Float16Array`. Set `CHROME_BIN` if Playwright should launch an installed browser. Use fresh output directories for each capture.

```sh
cargo test --example eclipse --features levels,radiance,surfaces
cargo run --release --example eclipse --features levels,radiance,surfaces -- dist/eclipse
python3 build.py --compact --modules webgpu,surface_cache,triangle_trace,reflections,levels,finishes,bloom \
    --sdk-only --sdk dist/eclipse/sdk.mjs
node tests/showcase/eclipse.mjs --hardware --sdk dist/eclipse/sdk.mjs \
    --assets dist/eclipse --out dist/eclipse-720 --width 1280
node tests/showcase/eclipse.mjs --hardware --sdk dist/eclipse/sdk.mjs \
    --assets dist/eclipse --out dist/eclipse-1080 --width 1920
```

Each output directory contains the front view, closer view, reflection diagnostic and cleared controls. `results.json` includes the actual camera poses, input and PNG hashes, cache statistics, timings and error measurements. Quality is set to 2 with TAA off. Screen-probe diffuse and the CPU radiance grid are disabled to isolate reflections.

## What the measurements mean

The [independent reference](../../tests/showcase/eclipse_reference.mjs) intersects every input triangle in double precision using a plane equation and dual edge vectors. It generates 4,068 rays corresponding to pixels of the half-resolution world reflection. Their origins and directions account for the mirror's packed normal and the 0.4 mm offset. A further 768 paths approach from the back with non-unit directions and varied near cutoffs. The last three rays cross a shielded lamp, pass the exposed side and stop before the baffle.

The checker compares hit or miss, owner, face, material, winding, barycentric coordinates and distance. It requires a consistent mapping from source faces to the reordered hierarchy. Four tests per resolution intersect a railing post and its circular finial at exactly the same double-precision distance. The report lists each tie. Where both ordered indices are observed, the lower one must win. Maximum accepted errors are 0.2 mm for distance and 0.002 for either barycentric coordinate. The dot product with the reference unit normal must exceed 0.99998. Five repeated batches must return identical data.

For each reflected ray landing on a triangle with emitted luminance of at least 0.2, the test reads the **world reflection before screen-space blending, tone mapping and bloom**. It compares confidence-weighted luminance with the known emitted component. Shortfall is `max(0, 1 − measured / emitted)`. A zero shortfall means enough light arrived. This one-sided check does not penalise extra incident light or measure full-image accuracy.

## Hardware observations

Chromium 155 on AMD RDNA 2 used the same SDK in both runs. The hierarchy held 8,208 triangles in 3,543 nodes and occupied 638,704 bytes. The table shows one run at each resolution. Each query batch contains 4,839 rays.

| Measurement | 1280 × 720 | 1920 × 1080 |
| --- | ---: | ---: |
| Incorrect ray results | 0 | 0 |
| Hits / misses | 1,870 / 2,969 | 1,874 / 2,965 |
| Maximum distance error | 2.091 µm | 2.035 µm |
| Maximum barycentric error | 0.00000987 | 0.00001251 |
| Mean nodes visited per ray | 32.90 | 33.00 |
| Mean triangles tested per ray | 5.72 | 5.80 |
| Install and upload, including queue wait | 11.9 ms | 15.4 ms |
| Median warm query time, including readback | 3.3 ms | 3.2 ms |
| Luminous targets | 674 | 630 |
| Below half the emitted light, before → after | 452 → 0 | 429 → 0 |
| Mean shortfall, before → after | 63.18% → 0% | 63.67% → 0% |

A concealed point light illuminates a white plate to the right of the mirror. The left patch lies behind a thin baffle and measures 0.037 in both the card and triangle passes. The unblocked patch measures 0.507. Removing the triangle set raises the first reading to 0.520 while the second stays at 0.507. The same operation restores the solar lamp behind the moon in the mirror. These checks exercise both cached direct lighting and reflections.

The brighter wires show that the extra geometry survives the visibility test. Narrow edges can still step because the renderer traces one world reflection per 2 × 2 screen pixels. The timings cover standalone WebGPU queries and their transfers on one device. They do not predict frame rate, full-scene lighting cost or performance on another GPU.
