# Local light shadows

Enable the optional `local_shadows` module in a game or SDK build. It
includes `rect_lights`, `spotlights` and `shadows`. It works with and
without `tiled_lights`. It needs no new texture binding or frame layout.

```js
engine.setLocalShadowBudget(8);
engine.draw(0);
const {points, spots, panels, resident, refreshed} = engine.localShadowStats();
```

A point actor (`kind::POINT`) requests a full six-face cube. The same kind
with `SPOT_LIGHT` requests a single cone. Its local −Z axis and outer
half-angle in `size.x` set the projection. A `RECT_LIGHT` uses one
perspective map and its authored width, height and roll. `NO_SHADOW`
excludes an emitter or caster. Emissive geometry alone does not request
pages. `setRectLights(true, false)` disables local shadow filtering for
diagnostics and `setLocalShadowBudget(0)` releases all page assignments.

The scheduler admits higher projected power first among the renderer's
32 ranked sources. It admits a point only when all six pages fit.
Unadmitted sources still illuminate the scene. The optional expanded
light grid copies each resolved handle to its exact source index. It
keeps other grid sources unshadowed. The budget limits **assigned**
pages to 0–16. Each atlas row stores four square pages. `storage` reports
backing capacity including padding in the last row. Per-page edges are
128, 256, 384 or 512 texels as quality increases.

The depth pass encodes the source rank and cube face in one pass
parameter. Each cube face has its own handle, so warm faces can keep
their assignments. A small angular guard protects bilinear comparisons
at face boundaries. Stationary projections reuse depth until the scene
invalidates them. A moving caster refreshes only intersected pages plus
one refresh after leaving to clear its previous silhouette.

Filtering compares depth at the receiver plane before interpolating
visibility. The panel blocker search estimates mean light-to-blocker
distance. Similar triangles give independent horizontal and vertical
penumbra widths. Contact falls back to one bilinear comparison. Larger
footprints take sixteen deterministic stratified bilinear samples.
This is a finite-tap, centre-view approximation. It cannot resolve every
occluder hidden from the emitter centre. It does not ray-trace a panel.

## Reproduction

From the repository root, with the Rust WebAssembly target installed
and the Playwright Chromium runtime available, run

```sh
cargo test --release --lib --features local_shadows,tiled_lights
cargo test --release --lib --features rect_lights
bash benchmarks/LocalShadows/build.sh /tmp/local-lights
node benchmarks/LocalShadows/motion.mjs --hardware --webgl --site /tmp/local-lights --out /tmp/local-capture
```

Use a fresh output directory. Set `SCHWARTZ_PLAYWRIGHT` to an absolute
Playwright module path and `CHROME_BIN` to a Chromium executable when
needed. The hardware option rejects software adapters. WebGPU uses the
expanded light grid. The WebGL 2 control uses the ranked sources.

Both builds render the same procedural machine, camera and light poses.
The before build uses the existing rectangular shadow filter and
unshadowed point and spot lights. The after build enables the new
filter and local shadow scheduler. Each PNG is a 1280 × 720 display
readback. The report also stores calibrated scene-linear HDR profiles
from a separate, uniformly coloured wall.

The calibration moves a thin blocker across seven poses. The receiver
and emitter are parallel planes separated by 3.25 m. At each pose the
test divides the shadowed HDR red channel by the unshadowed reference
on seven adjacent scanlines. Starting at the darkest sample, it measures
the rising 10% and 90% crossings on the right silhouette. For source
width `W`, separation `H` and blocker front distance `d` above the
receiver, the ideal width is `0.8 × W × d / (H − d)`. A single interval
below 50% visibility tests connectivity along this scan, not over the
entire projected silhouette.

Separate checks cover all six cube axes, an oblique cube seam, a rotated
spotlight and its excluded cone, the shadow exclusion flag, and ten
budget changes with nine eligible lights plus 32 weak fills. The harness
observes actual WebGPU per-page parameter writes or WebGL viewports and
checks the backing dimensions, assigned pages, coherent point faces and
zero refreshes on the next stationary frame. The report is a correctness
test. It does not measure throughput or end-to-end rendering parity.

[See the paired results and reproduction steps](evidence.md).
