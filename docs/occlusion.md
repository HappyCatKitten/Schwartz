# Conservative CPU occlusion

The optional `occlusion` feature lets Schwartz skip work hidden behind opaque walls. It uses this frame’s camera and solid boxes to build a small depth hierarchy on the CPU. The renderer can query it before issuing draws or choosing which [virtual geometry](virtual_geometry.md) to refine. It needs no GPU readback, previous frame or WebGL extension.

Use this for enclosed streets, rooms and other scenes with large solid obstacles. In an open landscape the extra CPU work can cost more than it saves. Measure final frame times with the same camera path and workload before enabling it in a game.

## Use the renderer

Build with `occlusion` to enable the [primary visibility pass](../src/visibility/occlusion.rs). It considers visible built-in Box actors, including moving walls and [streamed scenery](partition.md), at their current transforms. It skips occlusion tests on deforming geometry with unreliable static bounds. Shadow and reflection passes keep their own visibility selection.

| Host | Switch | Inspect after a draw |
| --- | --- | --- |
| Rust | `engine.renderer.visibility.set_occlusion(false)` | `engine.renderer.visibility.occlusion_stats()` |
| Browser | `engine.setOcclusion(false)` | `engine.occlusionStats()` |
| Linux player | `--no-occlusion` | Compare native frame statistics with the flag omitted |

Pass `true` to either runtime setter to turn culling back on. The renderer reports `tested` and `hidden` for object bounds. `clusterTests` and `hiddenClusters` in the browser count virtual geometry nodes separately. Their Rust names are `cluster_tests` and `hidden_clusters`. The grid counters below are under `raster` in Rust and at the top level in the browser.

## Compare rendered pixels

The [browser run](../benchmarks/Occlusion/browser.json) matched all 2,073,600 RGBA pixels across nine pairs of frames. The [Linux run](../benchmarks/Occlusion/native.json) matched all 4,838,400 RGB pixels across 21 pairs, including animated walls and temporal upscaling at 75% and 50% render scale. The full wall reduced main-pass triangles from 48,408 to 13,848 at 640 × 360. The [native instructions](../benchmarks/Occlusion/README.md#repeat-the-linux-check) include an option to keep both images from every pair.

### Repeat the WebGL2 image check

Build the [browser SDK](web.md) and copy the test into an isolated folder. Run these commands from the repository root with Python 3.11 or newer and the `wasm32-unknown-unknown` Rust target installed.

```sh
python3 build.py --compact --modules occlusion \
    --out target/occlusion-web/index.html --sdk target/occlusion-web/occlusion.mjs
cp tests/occlusion_web.mjs target/occlusion-web/
python3 tools/serve.py target/occlusion-web
```

Open [the local page](http://127.0.0.1:8000/) in a WebGL2 browser and run the [test](../tests/occlusion_web.mjs) in its developer console. It creates a separate canvas for the comparisons.

```js
const { verifyOcclusion } = await import("/occlusion_web.mjs")
const result = await verifyOcclusion(await import("/occlusion.mjs"))
console.table(result.frames)
console.log(result.comparedPixels, result.changedBytes)
```

The test builds the scene without a level file, disables temporal antialiasing and freezes the simulation clock. It renders all nine wall and camera poses twice, toggling culling only between runs. It checks every RGBA byte and verifies that the central red sphere is visible through a 4 cm gap and after the wall moves away. The other cases include rotation, a near-plane crossing, a camera cut and hiding the wall.

## Query the hierarchy directly

Add `occlusion` to the [Cargo features](../Cargo.toml). The following example tests a two-metre cube behind an eight-metre wall. The test uses an ordinary perspective camera looking down the negative Z axis.

```rust
use schwartz::{
    math::{v, M4, ONE, Quat, ZERO, Z},
    occlusion::DepthPyramid,
    scene::Camera,
};

fn main() {
    let camera = Camera::new(ZERO, -Z, 68.);
    let (clip, _) = camera.matrices(16. / 9., [0., 0.]);
    let wall = M4::trs(-Z * 5., Quat::IDENTITY, v(8., 4., 0.5));

    let mut depth = DepthPyramid::default();
    depth.begin(clip, 1280, 720);
    assert!(depth.add_box(wall));
    depth.finish();

    assert!(depth.hidden(-Z * 10., ONE));
    assert!(!depth.hidden(-Z * 2., ONE));
    println!("{:?}", depth.stats());
}
```

1. **Start each view** with the unjittered world-to-clip matrix and internal render width and height in pixels. Use the actual camera aspect ratio, including when a temporal upscaler changes the internal dimensions.
2. **Submit solid occluders** with the world transform of the local cube `[-0.5, 0.5]³`. Every submitted box must write opaque depth in this view. A door opening, railing or alpha-cutout texture can expose objects inside its bounding rectangle. Represent only the closed parts that are guaranteed solid. Skip disabled, clipped or unloaded obstacles.
3. **Finish once**, then pass each candidate’s world-space centre and nonnegative half-extents to `hidden`. Use a conservative axis-aligned box containing every rendered vertex, including wind, animation and the possible levels of detail. A true result permits skipping that candidate in this view. Keep the ordinary frustum test.
4. **Use a fresh hierarchy for another camera.** A main-camera result cannot exclude geometry from the sun’s shadow pass or a reflection. Before `finish`, with no covered cells, or after an invalid `begin`, queries return false.

## How the test stays conservative

The [projection code](../src/occlusion/project.rs) transforms all eight corners of each blocker. It skips singular or reversed transforms, camera crossings and near- or far-plane intersections. The [rasterizer](../src/occlusion/raster.rs) builds their 2D convex hull. Every edge test must cover an entire cell, including one render pixel of extra margin and an allowance for transform rounding. The tests operate on complete rows of cells. Two partially covered cells from adjacent boxes never combine into a falsely solid cell.

For each certified cell, the [hierarchy](../src/occlusion.rs) records an upper bound on the blocker’s farthest depth. If several solids cover the same cell, the nearest such bound wins. The coordinate `(clip.z - clip.w) / clip.w` increases toward zero at the far plane. An empty cell holds zero. Each coarser cell stores the maximum of its real children, so a single gap survives the reduction.

For a query, the projected rectangle expands by one render pixel plus rounding error. Any overlap with a viewport edge, camera or clipping plane keeps the candidate visible. The test compares the candidate’s nearest possible depth against the hierarchy, descending only when a coarse cell could fail because of a neighbour outside the rectangle. Every intersecting cell must be strictly nearer. Both depths get additional padding for 24-bit depth quantization and interpolation.

The arithmetic deliberately allows missed opportunities. Small blockers, long diagonal boxes, objects beside a doorway, and far-from-origin coordinates with large rounding uncertainty may stay visible. The supported view is a standard OpenGL perspective projection with subpixel jitter below half a pixel per axis.

## Memory and counters

The finest grid uses one cell per eight pixels per axis, rounded up and capped at 160 × 96 cells. The levels share a reusable float buffer. Queries allocate no heap storage.

| Internal pixels | Finest grid | Levels | Active depth bytes |
| --- | --- | ---: | ---: |
| 640 × 360 | 80 × 45 | 8 | 19,376 |
| 1,280 × 720 | 160 × 90 | 9 | 76,976 |
| 1,920 × 1,080 | 160 × 96 | 9 | 81,936 |

`stats()` reports the grid’s `width`, `height` and `levels`. The `occluders` count includes each submitted box that spans at least one complete cell. The `covered` count measures distinct finest-level cells. Divide it by `width * height` for the coverage ratio when the grid is nonempty.

## Verify the result

Run the following from the engine directory. Both checks use only local Rust code and require no display or GPU.

```sh
cargo test --locked --offline --no-default-features --lib \
    --features occlusion occlusion:: -- --nocapture
cargo test --release --locked --offline --no-default-features --lib \
    --features occlusion occlusion::tests::benchmark_moving_view -- --ignored --nocapture
```

The [tests](../src/occlusion/tests.rs) compare hierarchical queries to direct maximum scans, exercise odd grid sizes, and check rotated corners, narrow gaps, near-plane crossings and empty frames. An [independent rasterizer](../src/occlusion/oracle.rs) projects twelve triangles per box in single precision, rounds their vertices to a subpixel grid and interpolates a 24-bit depth buffer. One run over 24 cameras and five jitter positions per camera verified **1,694,380 covered samples** and **281,237 fragments** from 1,712 rejected candidates. No tested visible fragment was rejected.

The CPU benchmark moves the camera past 32 solid boxes and requests 8,192 visibility tests per frame at 1,920 × 1,080. It warms up for 20 frames and records 200. One Linux x86-64 release run on a Ryzen 7 PRO 6850U with Rust 1.99.1 rejected 904,864 of 1,638,400 candidates (55.2%). These times measure the hierarchy itself. They exclude scene traversal, rendering, GPU execution and any savings from skipped draws.

| CPU work per frame | Median | 95th percentile |
| --- | ---: | ---: |
| Build and reduce depth | 31.4 µs | 34.5 µs |
| Query 8,192 bounds | 432.6 µs | 444.1 µs |
| Combined | 464.6 µs | 475.9 µs |
