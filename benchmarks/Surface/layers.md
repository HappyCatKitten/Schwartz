# Layered surface comparison

Dynamo loads one generator and a studio. In the [public player](https://happycatkitten.github.io/Schwartz/#demo/dynamo/2/layers), press **A** for vertex colours, **B** for the original six graph materials and **C** for the [layered version](../../docs/material_layers.md). To build this version use `--showcase`. The two-state benchmark below uses A and B for the same graph versus layers comparison. The selector changes a flat tint input on the generator. Geometry, lights, exposure, camera and the emissive strips stay fixed.

```sh
python3 examples/materials/pack.py --layers dist/Dynamo-layers.html
node benchmarks/Surface/layers_gpu.mjs dist/Dynamo-layers.html \
  --hardware --width 960 --frames 48 --out dist/layers
```

Open the HTML directly or use a file server. For the automated check, install Playwright with Chromium or set `SCHWARTZ_PLAYWRIGHT` to an existing Playwright module and `CHROME_BIN` to the browser. Omitting `--hardware` requests a software smoke test.

The runner captures pre-presentation RGBA8 pixels, checks both actors and all lights, matches each camera sample and triangle count and reads the optical attachment. It writes matched PNGs and a `results.json` report with image and camera hashes. The middle-distance shot starts at 0 seconds, the winding close-up at 8 and the moving manifold shot at 17. Each side warms for 16 frames after a history reset. The first two views then hold for six samples. The moving PNG comes from the middle frame, and the optical counts come from the final frame.

## Hardware check

A 960 × 540 sample used Chromium 155.0.8059.40 on AMD RDNA 2 with Vulkan and 48 moving frames at a fixed 30 Hz. The layered page had SHA-256 `6fc33a537460f001baa0e96130847c1373f0e263da13e6ae59272bc1009aaa35`. Rebuilding with a newer toolchain or engine revision changes the file hash.

| Shot | Mean RGB change out of 255, WebGPU | Changed pixels | Mean temporal residual A → B | WebGL 2 residual A → B |
| --- | ---: | ---: | ---: | ---: |
| Middle distance | 2.48 | 16.8% | 0.099 → 0.106 | 0.099 → 0.106 |
| Windings | 6.35 | 39.6% | 0.168 → 0.165 | 0.167 → 0.165 |
| Manifold in motion | 5.93 | 38.9% | 1.465 → 1.521 | 1.465 → 1.521 |

A changed pixel has at least 12 codes of combined absolute RGB difference. The temporal residual is the absolute difference between the centre frame's display luma and the mean of its neighbours. Camera motion contributes to this measure. In the moving trial its rounded 99th percentile was 24 before and after on both APIs. The mean RGB difference between corresponding layered WebGPU and WebGL 2 stills was under 0.014 out of 255. No frame had pixels with all three colour channels saturated at 255.

The test allows a one percentage point increase in fully clipped pixels. The mean temporal residual must stay below 1.6 times the original plus one code. The fraction over 32 luma codes must stay below 1.8 times the original plus 0.5 percentage points. These are regression guards for this scene. Review the moving images for shimmer and seams. The fixed camera interval does not measure real-time playback speed.

## Moving comparisons

With FFmpeg on the path, these commands encode each side separately at 60 frames per second. The runner accepts 12 to 240 samples within one eight-second camera shot.

```sh
for start in 9 17; do
  node benchmarks/Surface/layers_gpu.mjs dist/Dynamo-layers.html \
    --hardware --backend webgpu --width 1920 --fps 60 --frames 240 \
    --video --start "$start" --out "dist/layers-$start"
done
```

## Independent imported panels

```sh
node tests/surfaces_gpu.mjs --hardware --layers
python3 tests/material_graph.py --build
python3 tests/microfacet.py
cargo test --lib --no-default-features --features surfaces,material_layers surfaces::tests
```

The panel fixture cooks real UV geometry and mounts a pack at runtime. It checks rollback on a bad layer index, cutout coverage, decal paint, detail-normal perturbation, wetness, optical records, preserved lightmaps and emission. On the same adapter the direct raster and visibility paths each returned 11,466 optical pixels, 13,432 lightmapped pixels and 1,458 painted pixels. Normal changes affected 8,820 and 8,946 pixels respectively. The two paths use different derivative estimates for normal variance.

## Recheck the public version

The [three-way player's results](layers-players.json) cover the B and C positions on WebGL 2 and WebGPU at 960 × 540. The [separate UV test](layers-import.json) uses the imported surface table without Dynamo's graph. The 1080p [winding](layers-shot-9.json) and [manifold](layers-shot-17.json) samples were recorded in the two-state optical test build. Each MP4 stacks the graph and layered renders in a single frame, so the scrubber cannot advance one side alone. Playback is available in [upgrade 26](https://happycatkitten.github.io/Schwartz/#upgrades/26).

```sh
python3 examples/materials/pack.py --showcase dist/Dynamo.html
node benchmarks/Surface/layers_gpu.mjs dist/Dynamo.html --hardware --width 960 --frames 48 --out dist/three-way
node tests/dynamo_web.mjs dist/Dynamo.html --hardware
```

Changing the view or finish holds the camera. The selector leaves the actor mesh, rig and all other actors intact. The optional module uses the spare optical record only when it is available. See the [storage and reflection limits](../../docs/material_layers.md) before applying it to an imported level.
