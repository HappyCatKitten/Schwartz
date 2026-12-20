# Measuring virtual geometry in Schwartz

The same cliff rendered in **0.620 ms with a 384-page limit** and **1.442 ms with its original mesh** at a fixed camera. The advantage narrowed during movement. Rendering every leaf took longer than a single draw of the original mesh. The 384-page run also showed visible shading differences despite a close silhouette match.

The results cover one untextured scan in the native Linux renderer on a Ryzen 7 PRO 6850U with integrated Radeon graphics. They measure time from issuing a frame until the GPU completes it. They do not predict frame rates for a game or compare against another engine. See the [machine and file hashes](Results/environment.txt) and [fixture details](Results/inputs.txt).

| Profile | Fixed median / p95, ms | Orbit median / p95, ms | Fixed triangles | Fixed mesh buffers, bytes | Silhouette IoU | Mean RGB error / 255 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original GLB | 1.442 / 1.552 | 1.548 / 2.065 | 943,284 | 34,499,808 | 100% | 0.000 |
| Welded full mesh | 1.439 / 1.578 | 1.536 / 2.036 | 943,284 | 34,012,416 | 100% | 1.489 |
| 384 pages | 0.620 / 0.850 | 0.874 / 1.649 | 86,254 | 11,330,796 | 99.9343% | 10.614 |
| 96 pages | 0.584 / 0.717 | 0.669 / 1.203 | 39,018 | 5,044,272 | 99.9197% | 13.817 |
| All leaves | 1.645 / 2.271 | 1.728 / 2.305 | 943,284 | 84,945,816 | 100% | 1.489 |

Mesh buffer sizes count resident vertex and index data including cached parent pages. They exclude driver overhead, CPU allocations, render targets and textures. The all-leaves profile retained all 4,095 pages and issued 2,048 geometry draws at the fixed camera. The 384-page profile retained 315 pages and issued 158 draws there. During its measured orbit frames it uploaded 2,871 pages and evicted 2,871. During all fixed measurements each cache had finished loading.

## Reproduce the test

Run the following from this directory. The harness uses the engine at the [repository root](../../Cargo.toml). Install stable Rust, Python 3, Linux EGL and linkable GL and X11 libraries. Use a hardware-accelerated driver and close other GPU workloads before timing. The offline Cargo builds use only local sources.

The recorded hashes identify the original files. The benchmark has since moved into this repository, so a fresh executable can have a different hash.

The source is [Coastal Cliff 02 by Rob Tuytel](https://polyhaven.com/a/coastal_cliff_02) from Poly Haven. Download the geometry JSON and the binary it references. Poly Haven stores this shared binary under its `8k` directory. The test substitutes a plain material, so texture downloads are unnecessary.

```sh
curl -fLO https://dl.polyhaven.org/file/ph-assets/Models/gltf/1k/coastal_cliff_02/coastal_cliff_02_1k.gltf
curl -fLO https://dl.polyhaven.org/file/ph-assets/Models/gltf/8k/coastal_cliff_02/coastal_cliff_02.bin
python3 pack_glb.py coastal_cliff_02_1k.gltf coastal_cliff_02.bin coastal_cliff_02.glb
```

The matching [coarse level](Cliff.scw) and [full page archive](../../games/windward/headland.scmesh) are included. After packing the reference GLB, you can skip the cooking step and run the quality test directly.

```sh
cargo run --release --offline --locked -- coastal_cliff_02.glb \
  ../../games/windward/headland.scmesh Cliff.scw quality-trial --quality-only
python3 summarize.py quality-trial
```

Use these commands to regenerate the compact mesh and the level containing the matching camera. You can also supply existing cooked files with the hashes in [environment.txt](Results/environment.txt).

```sh
cargo run --release --offline --locked --manifest-path ../../Cargo.toml \
  --no-default-features --features clusters,models,levels --example cluster_bench -- \
  --model coastal_cliff_02.glb --weld --compact \
  --out coastal_cliff_02-final.scmesh --proxy coastal_cliff_02-final.scw

cargo run --release --offline --locked -- \
  coastal_cliff_02.glb coastal_cliff_02-final.scmesh coastal_cliff_02-final.scw trial
python3 summarize.py trial
```

Each run creates a fresh directory. Choose a new name if `trial` exists. Append `--quality-only` or `--timing-only` to the Rust runner to isolate one workload. Append `--captures` to save PPM frames from the quality measurements. To check the included data and regenerate [summary.json](Results/summary.json) without compiling or downloading anything, run `python3 summarize.py Results`.

## What changes between profiles

All cases use one actor, a 48° vertical field of view, 1280 × 720 offscreen rendering, quality level 2, a white material with roughness 0.63 and identical shader settings. The level provides the camera. The test omits the ground, shadows, animation, textures and temporal antialiasing so that only the scan contributes to the depth mask.

- `original` draws the source GLB directly. `smooth` draws a second full-detail mesh after the same triplanar preparation used by the cooker. It merges coincident positions, drops UV seams and recomputes normals, separating that change from simplification.
- `cache384` uses a 1.75-pixel target, a maximum of 280,000 triangles, 384 pages and 32 MiB of resident mesh buffers. It allows up to 16 uploads and 1 MiB of transfers per frame. `cache96` changes only the page limit. Resource limits can force the renderer to exceed the error target.
- `leaves` sets zero target error, two million triangles, 4,096 pages, 128 MiB of resident buffers, 128 uploads and 4 MiB of transfers per frame. The renderer can still cull out-of-view pages as the camera moves.

## Timing method

[bench.rs](bench.rs) alternates forward, reverse and forward profile order across three rounds. Each profile warms for 48 frames at the fixed camera, records 180 frames, warms for a complete 180-frame orbit and records the same 180 poses again. The orbit changes height, distance and aim. Each of the ten combinations has 540 measured observations, with 5,400 rows in [frames.csv](Results/frames.csv).

For each row, `wall_ns` starts just before `Engine::draw` and ends after `gl::sync`. It includes CPU submission, geometry processing, page transfers, driver work and the GPU wait. `submit_ns` stops before the explicit wait. Neither is an isolated GPU timer. Camera generation, file output, result checks and pixel readbacks occur outside this interval. Warm file caches can affect the native reads. In this CSV, `bytes_read` counts page data fetched during that frame. [summarize.py](summarize.py) pools all observations, averages the two middle values for the median and uses nearest-rank p95. It preserves outliers and reports each round separately in JSON.

## Image checks

[quality.rs](quality.rs) compares seven static views against the original GLB. It starts with a fresh mount for each streamed view, records frames 1, 4, 22 and 48 for each limited cache, and checks all leaves after 48 frames. The source and welded full mesh use a single draw each. In [pixels.csv](Results/pixels.csv), `bytes_read` accumulates encoded bytes since mounting, including the directory and root.

| View with 384-page limit | Frame | Triangles | Silhouette IoU | Missing / extra pixels | Mean RGB error / 255 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default, cold | 1 | 2,714 | 99.3967% | 391 / 22 | 23.675 |
| Default, settled | 48 | 86,254 | 99.9343% | 34 / 11 | 10.614 |
| Near, 1.6 radii | 48 | 100,830 | 99.9362% | 89 / 38 | 9.618 |
| Far, 10 radii | 48 | 19,770 | 99.8631% | 6 / 0 | 15.417 |

A foreground pixel has depth less than 1. Silhouette IoU divides the intersection of foreground masks by their union. `mae` averages absolute RGB channel differences over that union, excluding common sky. `matched_mae` uses only common foreground. `p95_rgb` takes the 95th percentile of each pixel's largest channel difference. `exact` counts equal RGB values in the union. `miss_interior` and `extra_interior` count mask mismatches surrounded by a fully occupied 5 × 5 neighbourhood on the owning side.

For common foreground, `d50`, `d95`, `d99` and `dmax` describe relative camera-depth differences scaled by the focal length in pixels. They measure depth change along each ray and can be large where an edge reveals another surface. They do not measure lateral silhouette displacement. The quantile histogram rounds to tenths and caps at 199.9. The maximum is uncapped.

## Smuggler’s Cove

The [Cove browser check](../../tests/showcase/README.md#cove-geometry) compares the original tiers against four streamed rock and cliff scans in the textured scene. The scans contain 291,996 unique source triangles across 30 placements. The [recorded run](cove.json) used WebGL 2 on AMD Radeon integrated graphics via ANGLE Vulkan at 960 × 450. Each profile stopped once in each camera shot. Transfer counts include all binary response bodies, without the HTML, HTTP headers or retries from a browser cache.

| Delivery profile | Opening bytes | Bytes after eight settled views | Median frame at the fort | Scene draws | Primary triangles |
| --- | ---: | ---: | ---: | ---: | ---: |
| Compact, ordinary tiers | 60,849,470 | 60,849,470 | 8.23 ms | 61 | 1,905,773 |
| Compact, adaptive pages | 62,048,497 | 70,126,657 | 8.20 ms | 85 | 1,922,372 |
| Full, ordinary tiers | 146,144,675 | 146,144,675 | 12.88 ms | 108 | 2,361,017 |
| Full, adaptive pages | 141,082,568 | 153,684,736 | 12.78 ms | 172 | 2,114,212 |

The four startup chunks totalled 1,199,027 bytes. Full streaming skipped 6,261,134 bytes of static high detail at startup. Visiting eight different views eventually transferred more data because the hierarchy stores intermediate meshes too. There were no repeated GETs on either eight-shot route. Compact streaming adds a near tier that ordinary compact delivery omits.

At the fort, six visible placements represented 460,994 full-detail triangles. Full adaptive mode submitted 214,189 of them in 68 page draws for 76 page instances. The corresponding whole-frame RGB mean absolute error was 0.309 on a 0–255 scale, with a PSNR of 40.80 dB. At zero error target and enlarged budgets it fell to 0.013, with 55.31 dB PSNR. Secondary views can reuse already resident geometry. In 24 frames at the fixed camera both full routes refreshed the near shadow five times and the far shadow zero times.

Frame time is the median of three eight-frame batches with GPU readback, once loading finished. The small timing differences in this single run do not establish a speed advantage. See the JSON for device, camera pose, per-shot page counts, memory, fallbacks and pressure tests.
