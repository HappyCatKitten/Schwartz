# Nightshift moving vehicle benchmark

This native replay measures a complete drive with the pursuit camera, the seven independently transformed car meshes, four moving vehicle lights and fifteen counter-rotating monorail cars. Both builds follow the same 65 m radius lane at 72 km/h. The four wheels spin at their individual path speeds and the front wheels steer into the bend. The simulation advances exactly 1/60 s per frame even when drawing takes longer or less time.

## Run locally

Use Linux with a working EGL/OpenGL driver, the native player build prerequisites, Python 3.10+ and Rust. Place a clean copy of Schwartz v0.1.0 in a separate directory. From this checkout's root, run

```sh
python3 benchmarks/Nightshift/run.py \
  --baseline ../Schwartz-0.1.0 \
  --out target/nightshift-run
```

Choose a fresh output directory for each run. `--prepare` builds both versions and validates the trajectories without using a GPU. `--images-only` skips the timed rounds. `--work` overrides the scratch directory, which defaults to `target/nightshift-drivers`. The runner builds offline with each source tree's locked Cargo configuration, generates each matching level from `examples/slipstream.rs --night`, then links [the same replay](drive.rs) with each Rust library and its own native window host. It shares the [PNG writer](../Temporal/png.rs) with the temporal benchmark. Generated levels, executable drivers and intermediate images stay outside the source trees when `--work` points elsewhere.

## What the timer includes

Each variant starts with a fresh EGL context at 1440 × 900, quality 2, temporal AA enabled. After 36 warm-up frames covering 12 m, the driver times the next 180 frames over 60 m. Three rounds rotate the run order ABC, BCA, CAB to distribute first and last positions evenly. All three builds share desktop support, levels, weather, finishes, indirect light, temporal upscaling, bloom and reflections. The current variants add local reflection probes, contact shadows, coatings and spotlights, plus the revised level and lighting. The 75% mode renders internally at 1080 × 676 and reconstructs the same 1440 × 900 display image.

[frames.csv](results/frames.csv) records cumulative nanoseconds per frame. `rig_ns` includes poses and engine tick, `submit_ns` also includes issuing draw commands, and `wall_ns` additionally waits for `glFinish`. The driver validates state and writes files outside this interval. Readbacks run in separate replays. The medians pool all 540 synchronized samples per configuration. Percentiles use nearest ranks. These figures describe a native, synchronized workload on one machine without presentation or browser overhead. The two versions differ in content as well as rendering features.

## Results on 19 December 2026

The recorded Linux run used AMD Radeon Graphics (Rembrandt, radeonsi) and Rust 1.99.1. All 1,620 timed frames completed within 16.67 ms.

| Mode | Median | p95 | p99 | Main-view triangles |
| --- | ---: | ---: | ---: | ---: |
| A · v0.1.0, 100% | 6.4780 ms | 6.9485 ms | 9.1990 ms | 378,152–399,053 |
| B · Current, 100% | 8.3392 ms | 8.6333 ms | 8.7919 ms | 403,846–429,140 |
| C · Current, 75% | 5.8401 ms | 6.3197 ms | 7.7388 ms | 403,846–429,140 |

At native resolution the current scene cost 28.7% more median frame time than the release. Rendering the current scene at 75% reduced its median time by 30.0%, reaching 9.8% below the release's full-resolution median.

The [raw report](results/report.json) records the renderer, Rust toolchain, source and level fingerprints, per-round statistics and image comparisons. The [release path](results/baseline-path.csv) and [current path](results/current-path.csv) include step zero, all the warm-up frames and every timed step. The runner checks body and camera positions, rotations and wheel spin across builds, plus rigid distances between the car and lights during the drive.

## Motion and image checks

After initialization the probe may update at most two cube faces per frame. The first draw must capture all six. Its centre must stay within 1 mm of the transformed shell anchor. Every measured frame needs valid motion records for all seven car parts and uninterrupted temporal history. The driver checks the identity attachment at measured frames 1, 90 and 180. It verifies valid motion codes on visible car pixels, visible shell and illuminated trim, nontrivial highlights and shadows, and a distinct image at each checkpoint.

A second run in a fresh context compares the display RGB and nearest-neighbour car masks byte for byte. Across three modes and three checkpoints this covers 11,664,000 pixels. This check is local to the same machine and driver. Additional full-resolution replays disable the probe, contacts or car lights one at a time. In particular, changing the order of lights can cause small floating-point differences, so the lamp check requires more than 1,000 changed pixels and a peak channel change of at least 8/255 at every checkpoint.

The captured paths matched byte for byte. All 11,664,000 repeated pixels matched too. The current runs refreshed exactly two 224 × 224 probe faces per measured frame with zero measured anchor error. Disabling the probe changed 41,025–43,871 car pixels per checkpoint. Disabling contact shadows changed 60,826–63,170 pixels in the full image. Disabling the four moving lamps changed 247,805–597,797 pixels, with peak channel deltas of 200–220 out of 255. This last result includes other street lights entering the fixed light budget when the vehicle lamps vacate their slots.

Against the current 100% captures, the 75% car silhouettes had 99.45–99.53% intersection over union. Mean absolute RGB channel differences were 2.87–3.15 out of 255 over the full image and 5.45–5.79 on the shared car mask. Fine signs, wheel edges and wet-road highlights can look softer in the reduced-resolution view.

The PNGs show measured frame 90, 42 m from the start. RGB differences quantify visual change. The full-resolution current capture is a comparison reference, with no external ground truth.

| [A · v0.1.0 at 100%](results/baseline100.png) | [B · Current at 100%](results/current100.png) | [C · Current at 75%](results/current75.png) |
| --- | --- | --- |
| ![Release pursuit](results/baseline100.png) | ![Current pursuit](results/current100.png) | ![Current pursuit at 75%](results/current75.png) |
