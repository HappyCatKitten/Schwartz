# Additional lighting in Lower Sector

[Open the street](https://happycatkitten.github.io/Schwartz/#run/lower-sector/compact/1/day/combined/2) and press **R** to inspect the controls. Try changing **Test light** beside the truck. **Reuse ray hits** requires WebGPU and a positive bounce count. The showcase leaves all four additions off by default.

## Settled frame times

The [measurement](transfers.json) used the packaged browser player on AMD Radeon integrated graphics with RADV Rembrandt. Each column changes one feature relative to the regular surface cache. The numbers are milliseconds per settled frame. Street and Bridge use the original daylight cameras at 960 × 540. Freight uses the night tour at 1.2 seconds and 960 × 450.

| Profile | API | Camera | Regular | Adaptive | 2 bounces | 4 bounces | Reuse textures |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Compact | WebGPU | Street | 6.58 | 7.17 | 6.63 | 6.60 | 6.60 |
| Compact | WebGL 2 | Street | 6.51 | 7.04 | 6.54 | 6.57 | — |
| Compact | WebGPU | Bridge | 7.34 | 8.20 | 7.40 | 7.39 | 7.33 |
| Compact | WebGL 2 | Bridge | 7.24 | 8.02 | 7.33 | 7.45 | — |
| Compact | WebGPU | Freight | 7.15 | 7.80 | 7.21 | 7.33 | 7.19 |
| Compact | WebGL 2 | Freight | 7.04 | 7.60 | 7.09 | 7.06 | — |
| Full | WebGPU | Street | 8.55 | 9.62 | 8.66 | 8.71 | 8.57 |
| Full | WebGL 2 | Street | 8.77 | 9.77 | 9.03 | 8.93 | — |
| Full | WebGPU | Bridge | 9.67 | 11.13 | 9.97 | 9.94 | 9.78 |
| Full | WebGL 2 | Bridge | 9.67 | 10.98 | 9.83 | 9.87 | — |
| Full | WebGPU | Freight | 9.36 | 10.35 | 9.50 | 9.47 | 9.34 |
| Full | WebGL 2 | Freight | 9.19 | 10.15 | 9.34 | 9.32 | — |

Adaptive sampling cost an additional 0.53 to 1.46 ms per frame in these views. See the [denser reference test](../../docs/adaptive_probes.md) for missing samples, average error and bright outliers. The [render graph](../../docs/render_graph.md) saved 8,553,600 nominal target bytes in daylight and 7,127,040 at night. All six WebGPU captures matched the regular result pixel for pixel. The small timing differences give no clear reason to expect higher frame rates.

Four extra bounces changed final RGB by a mean absolute 0.0094 to 0.0919 levels out of 255. This is a small effect in these already illuminated views. The [backlit globe](https://happycatkitten.github.io/Schwartz/#upgrades/13) makes the same feature much easier to see.

## What happens when a lamp changes

The ordinary two-atlas solver used 1,581,056 bytes. Four additional transfers took 52 slices on Compact and 84 on Full. Changing a lamp discards the old result immediately. That first, dirty frame is followed by 53 or 85 draws respectively to publish all four new transfers.

A separate WebGPU check enabled [cached ray hits](../../docs/transport_links.md) for two extra transfers. Recording took 13 frames and 22,134,784 bytes on Compact, or 21 frames and 34,783,232 bytes on Full. After recording, switching the lamp to amber, cyan and off completed both transfers **on the frame of each edit**. All 18 changes reused the original ray hits. After switching the lamp back off, the final image in every case matched the ordinary two-transfer solve exactly. The steady-state table excludes this setup and replay. See the dedicated [GPU pass timings](../../docs/transport_links.md) for the cost in a smaller room.

## Reproduce

Build the [hosted dual-renderer scene](../../examples/showcase/REBUILD.md). Use Node and Playwright with a hardware adapter or add `--software` for a separate SwiftShader check. Set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` as needed.

```sh
node tests/showcase/sector_lighting.mjs --site dist/site/scenes/lower-sector \
  --profile both --backend both --batches 4 --width 960 --frames 16 --out dist/lighting
```

The [test](../../tests/showcase/sector_lighting.mjs) keeps the camera and clock fixed. It settles the requested transfers, resets the temporal sequence, fills 32 frames of screen history and then measures batches of 16 frames. Four rounds alternate the order. The table shows the median with one GPU wait per batch, excluding setup, encoding and presentation. It measures browser throughput on this device. It does not measure Unreal Engine or predict presented frame rates.
