# Native lighting and shadow measurements

This runner compares two settings in the same Schwartz executable. The GPU completes each offscreen frame before the next timer starts. A separate pass checks the actual image. The numbers describe one AMD Ryzen 7 PRO 6850U with integrated Radeon graphics, Linux EGL and OpenGL, at 1280 × 720, quality 2. They exclude presentation, input and game simulation.

## Reproduce

From this directory, use stable Rust, Python 3, Linux EGL and linkable GL, X11 and WebP libraries. Close competing workloads and check the reported renderer. The tests use the [local engine](../../Cargo.toml) and its assets. Each invocation needs a new destination directory.

```sh
python3 run.py trial --captures
python3 run.py gallery-check --scene gallery --quality-only
python3 run.py court-times --scene court --timing-only
```

Choose `--scene gallery`, `relay`, `lighting` for both, `court` or `all`. The default runs all scenes. Without `--captures` the image checks still run and save CSV measurements. With captures enabled the script losslessly encodes the rendered RGB bytes as PNG after the tests. The script builds a fresh executable per feature set, generates the necessary levels from source and saves the toolchain, hardware, linked modules, hashes, raw data and summaries.

To recheck the included CSVs without compiling or using the GPU, run `python3 summarize.py Results` and `python3 summarize.py Optimized`. Each command regenerates its folder's `summary.json`. The original lighting measurements and their [source hashes](Results/radiance-source.sha256) remain in [Results](Results/summary.json). The subsequent [optimized solver run](Optimized/summary.json) has [separate hashes](Optimized/radiance-source.sha256). The source manifests identify the measured implementations of the relevant passes. Engine sources can evolve between measurements.

## Frame method

Each workload runs three rounds in off/on, on/off and off/on order. A profile warms for 48 frames when still, or a full 180-frame cycle during movement. It then records 180 frames. Each setting has 540 recorded observations. Temporal antialiasing is enabled for timings. A reset restarts the jitter sequence and clears retained lighting state before warmup. The paired inputs include camera, clock, primary triangle count and the controlled actor's coordinate or angle.

`wall_ns` covers `Engine::draw` through `gl::sync`, including CPU rendering, the driver, GPU execution and synchronization. `submit_ns` stops before the explicit GPU wait. Neither is an isolated GPU timer. Camera generation, source edits, result checks, image readbacks and file output are outside the timed interval. The summary pools all observations, averages the middle two for the median and uses nearest-rank p95. It preserves outliers and reports each round separately. `median_paired_delta_ms` is the median of on minus off for each matched frame in each round.

## Off-camera lighting

The [gallery](../../examples/radiance_gallery.rs) has a matte sphere at left, a chrome sphere in the centre and a brass sphere at right. The warm panel sits behind the camera. Its direct light radius is 5 cm. The harness verifies that its closest corner remains behind the eye. The [gallery build](Results/gallery/inputs.txt) includes radiance, reflections, screen-space indirect lighting, shadows, TAA and bloom. The [Relay build](Results/relay/inputs.txt) adds the full showcase. The runtime switch changes only world-space radiance.

| Workload | Original off median / p95, ms | Original on median / p95, ms | Repeat off median / p95, ms | Optimized on median / p95, ms |
| --- | ---: | ---: | ---: | ---: |
| Fixed camera and warm source | 2.553 / 2.814 | 3.430 / 3.615 | 2.559 / 2.725 | 3.422 / 3.630 |
| Warm source sliding behind camera | 2.548 / 2.716 | 7.177 / 7.291 | 2.654 / 2.851 | 4.958 / 7.211 |
| Sunken Relay orbit | 5.118 / 6.495 | 6.052 / 9.614 | 5.372 / 6.787 | 6.717 / 11.420 |

The source follows a cosine path between x = −1.85 m and +1.75 m without changing colour or intensity. Relay uses the native player’s `benchmark_pose` camera and advances the visual clock by 1/60 s per frame. The fixed gallery needed zero lighting refreshes during timing. The sliding panel refreshed the field on all 540 frames. Its counted probe rays fell from 21,957,408 to 60,666 across those frames. Probe rays exclude separately traced direct visibility checks. Relay refreshed 255 times in the original run.

Both executables produced the same RGB bytes for all 26 sampled images on this host. Frame times varied across rounds, including the off controls. In particular the optimized Relay on medians ranged from 6.14 to 8.02 ms. The two builds were measured in separate sessions, so these rows do not isolate solver cost. See [gallery frames](Results/gallery/frames.csv), [Relay frames](Results/relay/frames.csv), [repeat gallery](Optimized/gallery/frames.csv) and [repeat Relay](Optimized/relay/frames.csv).

### What the room shows

| Radiance off | Radiance on |
| --- | --- |
| ![Lit gallery without world-space radiance](Results/gallery/lit-off-warm.png) | ![Lit gallery with a warm panel behind the camera](Results/gallery/lit-on-warm.png) |
| **Dark room, warm panel** | **Dark room, cool panel** |
| ![Warm panel isolated in the dark gallery](Results/gallery/dark-on-warm.png) | ![Cool panel isolated in the dark gallery](Results/gallery/dark-on-cool.png) |

These gallery checks disable TAA and freeze the visual clock. Screen-space noise is visible in the lit captures. The dark test disables sun, ambient, bloom and every emitter except the panel. Mean RGB uses final 8-bit values in two fixed patches measured from the top left. The matte patch starts at (264, 300) and covers 104 × 96 pixels. The chrome patch starts at (572, 236) and covers 116 × 92. These are the [browser test](../../tests/radiance_web.mjs) regions at twice the width and height.

| Gallery condition | Matte RGB | Chrome RGB |
| --- | --- | --- |
| Lit, radiance off, warm source | 161, 168, 168 | 136, 154, 170 |
| Lit, radiance on, warm source | 164, 109, 97 | 128, 101, 100 |
| Lit, radiance on, cool source | 97, 112, 122 | 79, 128, 152 |
| Dark, radiance on, warm source | 127, 32, 8 | 79, 30, 7 |
| Dark, radiance on, panel off | 0, 0, 0 | 0, 0, 0 |
| Dark, radiance on, cool source | 2, 36, 56 | 3, 69, 92 |

Moving only the warm panel shifted the red highlight centroid on the chrome by 30.64 pixels in the lit room and 25.65 pixels in the dark room. The centroid weights each pixel by `max(2R − G − B, 0)`. An absent red signal is marked −1. The raw [patch table](Results/gallery/patches.csv) also contains the solver's diffuse-light query at the camera-facing point on each sphere. These linear values have different units from the displayed RGB.

With radiance disabled, switching or translating the panel left every RGB pixel unchanged. With radiance enabled, a jump from warm left to cool right matched a separately settled cool rendering on the fourth frame in both rooms. The comparison aligns frame indices because screen-space noise can change even with TAA disabled. It compares all 921,600 pixels. Frames 4 through 8 matched exactly on this driver.

The [gallery differences](Results/gallery/differences.csv) and [five Relay comparisons](Results/relay/differences.csv) report per-channel mean absolute difference, p95 and peak absolute difference of the largest differing channel per pixel, and changed pixel counts. `changed_ge_8` counts a pixel once if any channel differs by at least 8. A difference measures a visible response, without establishing which image is closer to physical ground truth.

## Virtual directional shadow pages

The [Sun court](../../examples/sundial.rs) uses a slatted canopy, limestone tiles and a rotating brass sculpture. Both modes retain the ordinary cascades and the moving shadow map. Enabling `shadow_pages` adds nearby 3 m tiles from a 2,048² depth atlas. At this quality each fine shadow texel covers about 12.1 mm compared to 37.1 mm in the near cascade. The atlas costs roughly 16 MiB assuming four bytes per depth texel. The compiled feature can retain its allocation while disabled. See [linked modules](Results/court/inputs.txt), [hardware](Results/court/environment.txt) and [measured sources](Results/court/source.sha256).

| Cascades | Cascades with fine tiles |
| --- | --- |
| ![Sun court with ordinary cascades](Results/court/court-off.png) | ![Sun court with virtual shadows](Results/court/court-on.png) |
| ![Isolated canopy with ordinary cascades](Results/court/slats-left-off.png) | ![Isolated canopy with virtual shadows](Results/court/slats-left-on.png) |

The top pair shows the complete scene after 48 frames with TAA. The bottom pair isolates the canopy's shadow under the same sun. The lit view includes materials, bounce light and postprocessing. The numerical test samples linear sun visibility before display gamma or grain, with TAA off.

| Workload | Cascades median / p95, ms | Fine tiles median / p95, ms | Total tiles drawn in measured frames |
| --- | ---: | ---: | ---: |
| Fixed court | 3.150 / 3.326 | 3.231 / 3.408 | 0 |
| Spinning sculpture | 3.138 / 3.303 | 3.235 / 3.471 | 0 |
| Walking and spinning | 3.470 / 4.140 | 3.592 / 4.300 | 21 |

The [cold-start history](Results/court/warmup.csv) requested 44 pages and drew up to three per frame. By frame 16 all requests hit the cache. For `spin` the sculpture turns through 360° over 180 frames with the camera fixed. For `walk` the camera also moves in an arc while the sculpture rotates. The [matched frame log](Results/court/frames.csv) pairs camera, clock, primary geometry and sculpture angle. Total passes differ by exactly the number of tile redraws. A [separate quarter turn](Results/court/motion.csv) changed 23,829 floor and step pixels by at least 8/255 in linear shadow visibility with pages on. It needed zero static tile redraws.

### How close are the shadows to the physical slats?

The canopy holds 63 rectangular slats on 126 mm centres. Each slat is 36 mm wide and 48 mm deep vertically. [court.rs](court.rs) checks those dimensions against the generated mesh. The numerical test leaves all objects visible but restricts shadow casting to the canopy. It reads the G-buffer object IDs and accepts only the original flat floor tiles. It skips seams, braces, incomplete end periods and the ends of the slats. A slat's projected width on that floor is `36 + 48 × abs(sun.x / sun.y)` in millimetres. Its centre shifts by `−height × sun.x / sun.y` in x, and analogously in z.

For every retained floor pixel, the CPU intersects 16 evenly spaced subpixel rays with the floor, then computes the fraction covered by the slats' projected intervals. The reference is an ideal hard shadow. Production shadows have filtering and depth bias, so even a well-sampled shadow can differ near its boundary. The code compares the same 1,706,230 pixel locations in both profiles across five views.

| View | Paired pixels | Coverage MAE, off → on | Shadow IoU, off → on | Core contrast, off → on |
| --- | ---: | ---: | ---: | ---: |
| Authored camera, 44° | 65,150 | 0.455 → 0.179 | 0.509 → 0.774 | 0.010 → 0.870 |
| Left, 44° | 383,046 | 0.460 → 0.183 | 0.510 → 0.772 | 0.012 → 0.873 |
| Right, 44° | 325,878 | 0.444 → 0.178 | 0.530 → 0.774 | 0.059 → 0.880 |
| Left, 58° | 465,337 | 0.419 → 0.153 | 0.505 → 0.851 | 0.167 → 0.922 |
| Right, 58° | 466,819 | 0.406 → 0.153 | 0.575 → 0.851 | 0.204 → 0.930 |

Coverage MAE is the mean absolute difference on a 0–1 scale. Shadow IoU compares the two masks at 50% coverage, dividing intersection by union. Core contrast subtracts mean shadow coverage at the gap centres from coverage at slat centres, sampling within 10 mm of each. The four additional views mirror the sun azimuth between +134° and −134° and aim the camera at the projected canopy. [Slat measurements](Results/court/slats.csv) separate both halves of each view's slats. [The profile](Results/court/profile.csv) groups equal phase offsets across one slat period into 64 bins.

## Extending the runner

[bench.rs](bench.rs) owns the EGL context, profile order, timed interval and raw frame log. [images.rs](images.rs) holds the readback and RGB comparison code. Scene-specific workloads in [lighting.rs](lighting.rs) and [court.rs](court.rs) define the two profiles, deterministic camera and actor poses, counter columns and image checks. To add a study, define a Cargo feature set and a module exposing the same functions, select it in `bench.rs`, then register the build and its result checks in [run.py](run.py) and [summarize.py](summarize.py). Keep feature changes and readbacks outside the timed interval.
