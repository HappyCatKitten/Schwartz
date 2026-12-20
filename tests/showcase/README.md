# Showcase rendering checks

Run the built showcase through Playwright and WebGL 2. The test drives the same
engine, scene chunks and camera paths as the player. It works against a local
Pages directory or an HTTP(S) URL pointing to the gallery root.

Use Node 20+, Playwright with Chromium, and Python 3 for local runs. The engine
itself has no Playwright dependency. From the repository root, for example,

```sh
node tests/showcase/check.mjs --site dist/site --profile both --strict-views --png
```

The example expects `dist/site/scenes/lower-sector/index.html`. Set `CHROME_BIN`
to use another Chromium executable or `SCHWARTZ_PLAYWRIGHT` to an external
Playwright `index.mjs` file. Hardware runs select ANGLE Vulkan. Use
`--software` to opt in to SwiftShader for a slower functional check.

## Physics Lab

Run `node tests/showcase/physics.cjs https://happycatkitten.github.io/Schwartz/` or supply a local HTTP root. The test checks the six covers, controls, navigation, restart, direct links and three-map launcher. Set `SCHWARTZ_GPU=software` to use SwiftShader. Use the [agent playtests](../../docs/chaos.md) for precise assertions about solver state.

## Surface comparisons

Build two local Lower Sector sites with `--precise-emission --webgpu` in the SDK. Add `--secondary-cards 15000` only to the second build. Run the fixed-clock comparison from the repository root.

```sh
node tests/showcase/sector_views.mjs --site dist/layered/scenes/lower-sector \
  --reference dist/single/scenes/lower-sector --width 1920 --out dist/Upgrades --save
```

This saves the exact raw WebGPU frames as PNGs after 32 stationary draws, checks the camera and reports RGB differences in `views.json`. Use `--backend webgl2` for the fallback path. The contact shading comparison uses only the second site and can run without `--reference`. The two projection budgets use identical controls, one scene per side. In the 1080p Street coverage captures the count of pink pixels (red above 200, green below 80 and blue above 100) fell from 413,280 to 332,360. Mean absolute change in the final shaded image was 0.185 out of 255. A separate [geometry agreement test](../../docs/layered_cards.md) measures the match to depth and normals.

## Lower Sector

Add `--cards` for matched screen probe and glossy ray comparisons. The test switches the two effects together and measures repeated captures, stable cache reuse and light edits. [Results and a reproducible command](../../benchmarks/Surface/README.md) cover the street, bridge and night tour. Add `--png` for the four lighting diagnostics and the matched images.

The default `--mode gi` holds the film clock and camera fixed while switching
radiance off, on and off again. The last capture measures temporal noise.
The first two views use the original street and bridge cameras in daylight.
The third uses the night tour at 1.2 seconds. Geometry counts must agree
between the first two captures. The enabled field must have active probes and
occupied cells, and its update count must stop increasing at rest.

A separate check uses the imported street geometry at 640×360. It removes the
local lamps, zeros sun and ambient power, turns off temporal AA and disables
the world reflection trace. With radiance off, a directly visible lamp must
light the street. Moving the entire light sphere behind the camera must give
zero direct light within tolerance. With radiance enabled, the test moves
the hidden lamp 3.4 metres to the right, changes its colour, then switches it
off. It checks colour selectivity, the direction of the response, recovery to
the initial dark state and reuse of the static geometry. This comparison uses
scene-linear light before screen-space effects, fog, bloom and colour grading.

| Option | Effect |
| --- | --- |
| `--profile compact`, `full` or `both` | Select the asset tiers. Defaults to compact. |
| `--strict-views` | Require an effect exceeding measured noise in every selected view. The default GI test requires at least one per tier. |
| `--shots street,bridge,tour` | Select one or more views. Set tour time in seconds with `--time`. |
| `--width 960` | Choose the capture width. Still cameras use 16∶9, the tour uses 32∶15. |
| `--isolated` or `--no-isolation` | Run only the hidden lamp check or skip it. |
| `--materials` | After the day shots, load synthetic textures and verify linear colour filtering, normal variance, roughness and odd-size mip coverage. |
| `--panels` | Load controlled emitters and occluders. Check direction, roll, shadow softness, camera motion and eviction of an atlas entry. Requires `rect_lights`. |
| `--captures` | Reflect a known gradient behind the camera. Check parallax, mip choice, bounds and invalid uploads. Requires `reflection_maps`. |
| `--mode baseline` | Measure two unchanged frames and the direct lamp controls. |
| `--mode toggle --method setRadiance` | Exercise any supported synchronous boolean engine setter without the lamp test. |
| `--scene namaqualand` or `--scene smugglers-cove` | Use another gallery scene with baseline or toggle mode. Defaults to a tour shot. |

## Interpreting the report

`--out` defaults to `dist/verification`. The process exits nonzero on failure.
Inspect `results.json` for scene HTML hashes, downloaded chunks, device and
browser, camera poses, renderer counters, sample timings and failures.
`--png` also saves the raw canvas views for visual review.

* `delta` compares displayed RGB with the feature off and on. `noise` compares
  repeated controls. `meanAbs` uses 8-bit channel values. `changed3` is the
  fraction of pixels changing by at least 3 codes in any channel.
* `hdrDelta` and `hdrNoise` compare the scene-linear lighting target for
  radiance. `fractionOver001` counts the fraction of pixels changing by more
  than 0.001 in any RGB channel. The lamp test reports an intensity-weighted
  horizontal position `x` as a fraction of image width.
* Each capture uses 16 warmup frames and three batches of eight frames.
  `medianDrainedMs` is elapsed milliseconds per frame, with a one-pixel
  GPU readback after each batch. `medianSubmitMs` and `p95SubmitMs` describe
  time inside the engine's frame call, including any queue stalls.
  These measurements omit presentation and user input. Compare repeated runs
  on the same hardware. To change sampling, keep `--warm` plus `--batches`
  times `--checkpoint` a multiple of eight to align temporal jitter.

## Gallery navigation

Run the published lighting and geometry cases in real gallery frames. These checks exercise the before and after slider, back navigation, Lightwell’s 11 GPU checks, the moving lamp, five streamed Cove poses, mobile sizing and links to the diagnostic views. Use a six-scan Cove build and supply the matching comparison images and movies.

```sh
node tests/showcase/upgrade_routes.mjs --site dist/site
node tests/showcase/upgrade_routes.mjs --offline --site dist/Showcase
```

For the offline check the local comparison gallery, Lightwell, Lower Sector, Smuggler’s Cove and all matched images must exist. The check rejects HTTP requests in this mode. Use `--software` to select SwiftShader.

Add `--renderers` to exercise switching between WebGPU and WebGL 2, the Lower Sector lighting controls and live geometry selection. To reproduce the [settled frame and moving lamp checks](../../benchmarks/Surface/transfers.md) separately, run

```sh
node tests/showcase/sector_lighting.mjs --site dist/site/scenes/lower-sector --profile both --backend both
```

Use `--batches 0` for correctness alone or `--png` to save the matching captures in the output directory.

## Cove geometry

Build the [hosted Cove edition](../../examples/showcase/REBUILD.md#streamed-cliffs-in-smugglers-cove) with `--geometry`. Run against that generated scene directory directly.

```sh
node tests/showcase/cove_geometry.mjs --hardware --site dist/site/scenes/smugglers-cove --png
```

The test serves only the generated index and chunk URLs through a private loopback server. It meters binary response bodies with HTTP caching disabled. It starts at the opening sea view, then stops at one second into each of eight shots, waiting for the page queue to settle before the next cut. It checks both delivery profiles, counts shared page draws and verifies that the page route never downloads the conventional high-detail runs. The pressure test pins only the roots. Separate checks corrupt a refinement and a root in transit, leaving the files on disk intact. The browser must continue drawing complete geometry.

The camera at 9 s provides a matched comparison for conventional meshes, adaptive pages, maximum detail, page colours and coarse roots. Images use a fixed clock and 16 warmup frames. Mean absolute RGB error uses the whole 8-bit image. `over12Pct` measures pixels with any channel more than 12 levels apart. The timing check counts actual near and far sun-shadow framebuffer binds over 24 stationary frames and synchronizes drawing with a one-pixel readback after each group of eight frames. `syncMs` is the median of those three per-frame averages.

The default mode requests SwiftShader at 480 pixels wide. Use `--hardware` for ANGLE Vulkan at 960 pixels, `--width` to override, `--profile full` or `--profile compact` to isolate one tier and `--out` to change the results directory from `dist/cove-geometry`. See [the recorded comparison](../../benchmarks/Geometry/README.md#smugglers-cove).

### Cove sand

For a Cove SDK cooked with `--sand --webgpu` and hosted with `--geometry`, check four beach close-ups and tour shot six at matched clocks and cameras. Use Node.js 22.2 or newer for the PNG checksum. Saved captures encode the same raw framebuffer bytes used in the comparison.

```sh
node tests/showcase/cove_sand.mjs --hardware --site dist/site/scenes/smugglers-cove \
    --out dist/sand.json --save dist/sand
```

Full compares the six resident roots under pressure and the settled cut against the conventional high-detail meshes. Use `--profile compact` to compare against medium detail or `--backend webgl2` for the CPU draw path. The default is WebGPU. The check meters actual page responses, verifies both refinements for each sand asset, and checks for mixed root and detail draws per WebGPU instance. Omit `--save` to skip PNGs. See [measurements and limitations](../../benchmarks/Hierarchy/README.md#dense-seams-in-sand).
