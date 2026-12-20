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
