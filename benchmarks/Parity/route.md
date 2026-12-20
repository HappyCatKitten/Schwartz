# Lower Sector motion checks

[Street telemetry](street-replay.json) · [Bridge telemetry](bridge-replay.json) · [Clearance](route-clearance.json) · [Lamp control](route-lamp.json)

Both paths are exactly 1,200 samples at 60 Hz. Frame 0 is the corresponding source camera. The last sample is at 19.9833 s. This is a fixed simulation step. A 60 Hz file can be rendered offline even when each frame takes longer than 16.7 ms on the device.

| Route | Camera move | Light on | First frame after cut |
| --- | --- | --- | --- |
| Street | Cross the road, clear the rail, turn toward the truck, then pass the shutter and post and accelerate back toward the avenue. | 431–588 | 720 |
| Bridge | Descend from the bridge toward the loading bay, then circle the opposite side of the truck. Keep this second path for validation. | 734–919 | 600 |

[route.py](route.py) generates separate time-aware cubic Hermite splines on either side of each cut. The CLI writes JSON to stdout. Each sample has `camera` in metres with Y up, unwrapped yaw and pitch in radians, then vertical FOV in degrees. `light` is a scalar. `cut` resets camera history at the beginning of each shot, including frame 0. Runtime consumers should use the frame index for event scheduling, since a float32 simulation clock accumulates small errors.

## Spatial checks

[route_check.py](route_check.py) reconstructs all 1,348 cooked mesh placements, including the floor and cube proxies. These total 312,566 triangles. Each interval between float32 camera samples, except across cuts, has at least 0.27 m of clearance along the straight segment. A midpoint sphere covers this radius plus half the interval length. The test filters triangles by bounds and measures point-to-triangle distance, including degenerate edges. This is a conservative lower bound. The unjittered near plane at a 16∶9 aspect ratio extends 0.171 m from the eye at its corners. The audit covers static cooked geometry and the sampled path, excluding any separately interpolated motion blur subframes.

All 344 lit frames have an in-frame projection and a clear line segment to the lamp. The source is beside the truck at `[-10.43, 0.88, -5.95]` m with linear RGB `[0.09, 0.65, 1]`, a 3.85 m radius and a reference intensity of 0.055 cd. The original emissive red taillights stay on. The cyan spill tests a distinct dynamic light. Day mode retains the authored street material and disables the rain-only wetness overlay.

The browser uses the [daylight conversion](../../examples/lower-sector/film.js) of `0.055 × 16.5 / 0.013689816424814375 = 66.290151` in scene units. The actor stores square roots of RGB because the renderer squares the colour. This preserves the source intensity scale relative to the sun. [Schwartz point lights](../../shaders/lighting.frag) use a smooth radial cutoff divided by `d² + 0.18` in metres. Near-field falloff, shadowing and the final exposure can differ between engines.

For the controlled replay, the disabled lamp still receives matching actor uploads and a temporal reset at each light key, since [material changes reset history](../../src/bridge.rs). The comparison checks the unjittered and submitted jittered projection, simulation time, camera bytes and raw pixel digests. Both runs were byte-identical on frame 430. Switching on the lamp changed at least one channel by more than 16 of 255 in 27.35% of pixels on frame 431 and 45.59% on frame 510. This measures a response in Schwartz only.

## Reproduce

Run from the repository with Python 3.12, NumPy, SciPy, Pillow, Node 24 and Playwright. Follow the [input audit](lower-inputs.md) and [browser manifest](manifest.md) for staging instructions. The browser test requires a trusted local player and hardware Vulkan on Linux. Set `SCHWARTZ_PLAYWRIGHT` to an absolute Playwright entry point and `CHROME_BIN` to a Chromium executable when needed. Use a fresh output directory for each run.

```sh
P=benchmarks/Parity
RUN=$(mktemp -d)
PLAYER="$SITE/scenes/lower-sector"
python3 "$P/route.py" street > "$RUN/street.json"
python3 "$P/route_check.py" "$LOWER_WORKSPACE/cooked" > "$RUN/clearance.json"
node "$P/replay.mjs" --site "$PLAYER" --out "$RUN/full" --route street \
  --stills 0,430,431,510,719,720,1199
node "$P/replay.mjs" --site "$PLAYER" --out "$RUN/full" --route bridge \
  --stills 0,599,600,733,734,785,1199
node "$P/replay.mjs" --site "$PLAYER" --out "$RUN/control" --route street \
  --light-off --until 510 --stills 430,431,510
python3 "$P/route_lamp.py" "$RUN/full/street" "$RUN/control/street"
LOWER_WORKSPACE="$LOWER_WORKSPACE" python3 -m unittest discover -s "$P" -p test_route.py
```

[replay.mjs](replay.mjs) loads Full quality and daylight, verifies the source camera, warms up for 32 zero-delta draws and plays every frame through the requested inclusive end. Each route starts a fresh browser. By default 48 frames have telemetry, including both sides of each edit and light switch. Use `--frames 0,17,100` for alternate stamps or `--frames all`. Additional stills always receive stamps. `cameraLE` stores the actual six float32 measurements as little-endian hexadecimal bytes. `clip` holds the column-major world-to-clip transform. WebGPU `gpuClip` records the submitted frame uniform including temporal jitter. Each selected still is read directly from the swapchain before presentation. Hashes refer to the uncompressed top-down RGBA8 bytes.

For a diagnostic use `--backend webgl2`, `--no-taa`, a smaller `--width` divisible by 32, or a shorter `--until`. Use `--film` with FFmpeg and libx264 to stream the exact same RGBA readbacks into a 60 fps H.264 MP4. This video is lossy. Use the lossless stills when comparing pixels. Keep generated images, movies and full logs outside the repository.

## Timing

```sh
for route in street bridge
do
  node "$P/replay.mjs" --site "$PLAYER" --out "$RUN/timed" --route "$route" --timings
done
```

One headless Linux run used Full WebGPU at 1920 × 1080 on AMD RDNA 2, with a 32-frame warmup. Times are in milliseconds. Each linked file includes all 1,200 measurements.

| Route | Median submission | Median queue wait | Median total | Total p95 | Total p99 | Worst total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Street](street-timing.json) | 1.485 | 38.965 | 40.490 | 62.795 | 66.545 | 250.295 |
| [Bridge](bridge-timing.json) | 1.445 | 41.390 | 42.815 | 64.615 | 90.275 | 222.865 |

The timing pass collects one sample per draw, including the two actor updates. Each draw waits for GPU queue completion before the next submission. Submission includes browser and engine work. Queue wait includes synchronization and pending GPU work. Total time excludes image readback, video encoding and display presentation. These are serialized latency measurements on a shared host. They cannot establish pipelined frame rate, GPU-only execution time or a performance ratio to Unreal.
