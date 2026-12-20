# Temporal reconstruction in Schwartz

[Compare the captures](compare.html) · [Full Sundial frame](Results/Images/Sundial.png) · [Measurements](Results/summary.csv) · [Machine and build](Results/environment.txt) · [Earlier renderer](Baseline/summary.csv)

This study compares two renderer revisions from [the original benchmark commit](https://github.com/HappyCatKitten/Schwartz/tree/1a77b38565fa204795a710ef43c829fd99f2728a). The current engine uses a [shared resolve shader](../../shaders/temporal.frag) and a [16-phase sampling sequence](../../src/render/temporal.rs).

**Temporal reconstruction at 75% took 2.46 ms** at the median, 32% less than temporal at 100%. The 75% temporal result had lower mean absolute image error than 75% spatial reconstruction on all five paths. It cost about 0.13 ms more per frame than 75% spatial. Full-scale temporal reconstruction still had the lowest average error.

To use the interactive comparison, open `compare.html` in a browser from your local checkout. The viewer reads its images and measurements from the two included result directories and works offline.

## Rendering cost and accuracy

All modes present 1280 × 720 pixels on the same native Linux renderer. The table pools five equal-length paths on an AMD Ryzen 7 PRO 6850U with integrated Radeon graphics. These are native EGL results from a single machine. Browser and game frame rates can differ. A lower error means a closer match to our supersampled image. Higher PSNR is better.

| Resolve | Shaded dimensions | Median ms | p95 ms | MAE | PSNR dB | Frame-change error |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Spatial 100% | 1280 × 720 | 3.233 | 3.721 | 3.028 | 30.79 | 2.465 |
| Temporal 100% | 1280 × 720 | 3.612 | 4.013 | 2.711 | 32.23 | 2.223 |
| Spatial 75% | 960 × 540 | 2.327 | 2.575 | 3.603 | 29.90 | 2.774 |
| Temporal 75% | 960 × 540 | 2.457 | 2.819 | 3.176 | 31.24 | 2.521 |
| Spatial 50% | 640 × 360 | 1.467 | 1.688 | 4.649 | 27.92 | 3.370 |
| Temporal 50% | 640 × 360 | 1.711 | 1.873 | 4.047 | 29.47 | 3.012 |

The spatial control sets `e.options.taa = false` on the same build. It uses the spatial part of the production resolve shader. At 100%, this path copies the input texel. Temporal mode enables jitter and image history. The percentages describe each dimension, so 75% shades 56.25% of the output pixel count. Both modes retain full-resolution output. The medians exclude display sync, user input, physics and frame readback.

## Where the difference shows at 75%

| Path | Spatial MAE | Temporal MAE | Spatial wheel MAE | Temporal wheel MAE | Spatial newly exposed MAE | Temporal newly exposed MAE |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fixed camera | 3.628 | 2.897 | 17.801 | 11.546 | – | – |
| Moving camera | 3.638 | 3.424 | 17.668 | 17.579 | 5.620 | 3.394 |
| Moving wheel | 3.640 | 3.039 | 15.994 | 15.951 | 3.090 | 3.042 |
| Both moving | 3.665 | 3.465 | 16.295 | 15.609 | 2.840 | 2.683 |
| Camera jumps | 3.443 | 3.056 | 14.159 | 11.566 | – | – |

With a stationary camera, the fine shadow stripes and wheel benefited most from history. When only the wheel moved, its own error barely changed, even though the full-image score improved. At 100% scale the pixels uncovered by the wheel remained a weak spot. Their pooled error rose from 1.47 with spatial rendering to 2.17 with temporal rendering.

In the cuts test, four abrupt camera changes occur at frames 0, 8, 16 and 24. The engine dropped history on each of them and used it again on the next frame. We also replayed this path with an explicit reset on each jump. **All 192 pairs** matched by frame checksum, including 96 temporal pairs. The forced replay is excluded from overall scores and timings.

## How to read the measurements

- [Poses](Results/poses.csv) includes the warm-up frames numbered −24 through −1 and samples 0 through 31. Sundial's bronze wheel is actor 48001. Its center moves sideways, vertically and in depth while rotating on three axes. The camera pans and translates independently. Measured from the logged poses, the projected wheel center moves a median 2.28 pixels per frame with camera motion, 7.72 with wheel motion and 9.55 with both. It peaks at 11.24 pixels per frame. These figures exclude camera cuts and rotation around the wheel center. The simulation clock stays at zero. Indirect lighting and reflections still vary their sampling phase, even on the fixed path.
- [Timing samples](Results/frames.csv) include 2,880 frames. Each path and resolve combination has three rounds of 32 measurements. Each round rewinds the renderer and draws 24 warm-up frames before timing. Order changes across paths and rounds. Wall time starts immediately before `Engine::draw()` and stops after `glFinish`. CPU submission time ends at the return from `draw()`. This measures a serialized frame on one integrated GPU, without overlap between frames. The 95th percentile uses nearest rank.
- [Image samples](Results/pixels.csv) include 1,152 untimed frames and their raw error sums. Every pose has an unjittered 2560 × 1440 spatial reference. Its four post-processed RGB samples per output pixel are averaged and rounded in 8-bit display space. This is a comparison image from the same renderer. Screen-space effects, post-processing and shading rates also change with resolution, so a difference can reflect more than edge reconstruction.
- **MAE** is the mean absolute difference per RGB channel in levels out of 255. **PSNR** is computed from pooled squared RGB error with peak 255. The summary also gives the fraction of pixels with mean absolute RGB error above eight levels.
- **Wheel** covers output pixels where at least one of the four high-resolution geometry IDs matches the wheel. **Newly exposed** covers pixels where it was present on the previous frame and is absent now. Each metric is weighted by the number of qualifying pixels. A dash means no samples qualified.
- **Frame-change error** measures the absolute difference between the candidate's change in RGB and the reference's change at the same screen coordinate. It skips first frames and camera cuts. It counts differences in flicker, shading and motion. It cannot isolate a single artifact such as ghosting.
- The [offline viewer](compare.html) displays unscaled PNG crops from measured frame 15 at 1× when space permits. Motion metrics cover the entire image sequence. Only the jump and forced clips record frame checksums. These 32-bit checksums are regression indicators.

## What changed from the earlier renderer

The earlier build used the [original resolve shader](Baseline/upscale.frag) and [original subpixel offsets](Baseline/render.rs). The second build used [centered offsets](Results/render.rs) and a [new resolve shader](Results/upscale.frag) that samples history with a cubic filter and uses nearby foreground motion at silhouettes. This test measures their combined effect. Both variants use the same scene, motion tracking, camera path and resolution settings.

At 75% temporal, pooled image MAE fell from **3.599 to 3.176**. Frame-change error fell from 3.103 to 2.521 and wheel error fell from 19.020 to 14.568. PSNR rose from 29.61 to 31.24 dB. Median frame times were close at 2.468 ms before and 2.457 ms after. At 50% the new temporal path took 1.711 ms versus 1.633 ms before.

All 192 reference checksums matched across revisions. The [full change table](Results/comparison.csv) reports current minus previous values. The previous renderer ran first, so GPU temperature and clock changes could affect differences in timing. Each build has 2,880 timed and 1,152 untimed image samples. The separate [WebGL scale and object test](upscale-web.json) used a 960 × 540 display. The performance figures here come exclusively from native OpenGL.

## Reproduce

From this directory, use stable Rust on Linux with EGL, OpenGL, X11, WebP and zlib. There are no external Cargo dependencies. Use Python 3.10 or later for reporting. Choose a fresh output directory for each run and keep other GPU workloads idle during timing.

The bundled measurements and hashes describe the original runs. The archived benchmark sources, Sundial generator and compiled executables can have different hashes from the original run. The runner reads the saved `Sundial.scw` level directly. Its hash and the renderer and shader hashes match the published inputs. The engine files labelled `Schwartz/` are relative to the repository root.

The [pair runner](run_pair.py) requires a Git clone containing commit `1a77b38`. It extracts that revision into a temporary directory and builds each variant with its archived renderer and resolve shader. Both builds use the frame layout and shading code from the study. Your checkout stays unchanged. The baseline runs first. Both timing passes finish before either quality pass begins.

```sh
python3 run_pair.py paired-trial
```

To measure the current renderer, run the benchmark directly against the [repository root](../../Cargo.toml). Later rendering changes can alter reference checksums, so compare modes within that run.

```sh
cargo test --release --offline --locked
cargo run --release --offline --locked -- Sundial.scw trial all
python3 summarize.py trial
```

The runner accepts `timing` or `quality` separately. Use `smoke` for a short GPU check. Use `references` for the unjittered reference clips alone. Use `quick75` to print spatial and temporal quality for the four continuous paths at 75%. The summarizer expects a complete `all` run and can validate the included CSVs with `python3 summarize.py Results --baseline Baseline`. It regenerates [summary.csv](Results/summary.csv), [summary.json](Results/summary.json) and the [revision comparison](Results/comparison.csv) using only Python’s standard library. The script checks matching poses and [CRC32 values](Results/references.csv) over all reference RGB pixels and wheel masks before comparing two runs.

See the [asset credits](../../docs/assets.md) for the sky. The [included level](Sundial.scw) comes from the original [Sundial generator](../../examples/sundial.rs). To rebuild it separately, run

```sh
cargo run --release --offline --locked --manifest-path ../../Cargo.toml \
  --no-default-features --features levels --example sundial -- regenerated.scw
```
