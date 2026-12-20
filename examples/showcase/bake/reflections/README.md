# Bake Lower Sector reflections

The optional baker renders the full Lower Sector scene in a local browser. It captures the three exported reflection spheres and four extra views of the intersection, garage, street and bridge under both lighting presets. These are static snapshots. Refresh them after changing geometry, materials, lighting or the rendering of those surfaces.

## Start with a clean build

Follow [Rebuild a Schwartz showcase](../../REBUILD.md) through the first full Lower Sector package. Run the following from the repository root in the same Python environment. Set `work` to the scene workspace containing `lab/scene.json`, `materials/` and the optional baked lightmaps. This first package needs no reflection files. Skip the first Python command if the current full-quality HTML is already built.

```bash
work="$PWD/dist/showcase/lower"
driver=examples/showcase/rebuild.py
baker=examples/showcase/bake/reflections
python "$driver" lower --work "$work" --stages cook,sdk,pack
```

The baker uses Node.js, Playwright and a Chromium browser with WebGL 2 and `EXT_color_buffer_float`. The reference run used Node 24 and Playwright 1.66.1. Install the offline tools separately from the deployed site.

```bash
tools="$PWD/dist/reflection-tools"
npm install --prefix "$tools" --no-save playwright@1.66.1
"$tools/node_modules/.bin/playwright" install chromium
```

Run the capture, check both maps and rebuild the package. The standalone HTML works directly from disk. For a locally hosted site, use the direct scene URL such as `http://127.0.0.1:8000/scenes/lower-sector/index.html`. Use a page with the same scene revision as the workspace.

```bash
url=$(python -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).resolve().as_uri())' "$work/Lower Sector.html")
node "$baker/bake.mjs" --url "$url" --scene "$work/lab/scene.json" \
    --output "$work/cooked/reflections" --playwright "$tools/node_modules/playwright/index.mjs"
node "$baker/test.mjs" "$work/cooked/reflections"
python "$driver" lower --work "$work" --stages pack
```

The packer includes `day.scre` and `night.scre` as a pair. It ignores the two JSON reports. Both texture profiles can use the same maps. To repeat the bake from a package already containing maps, the capture script disables local reflections before rendering. To return to a package without maps, move both files out of `cooked/reflections/` and run the pack stage again.

## Quality and checks

- `--browser /path/to/chromium` selects an existing Chromium executable. On Linux, `--vulkan` requests ANGLE over Vulkan. Check the renderer name in the console or the JSON report if capture is slow.
- `--edge 192 --scale 4 --samples 1024` are the defaults. Each face starts at 768 pixels plus overscan. For a quick check, use `--edge 128 --scale 2 --samples 256`. Accepted edges are 128, 192 and 256, scales are 1, 2 and 4, and the GGX filter accepts 16 to 4096 samples.
- `--preset day` or `--preset night` updates just one map. The default `both` creates both. Use the same edge size and probe definitions for both presets.
- `node "$baker/test.mjs"` checks the header and atlas layout without opening a browser. Passing an output directory also checks the captures for valid radial depth, road height, zero padding and continuity at every cube edge.
- Each JSON report records the GPU, capture resolution, filter settings, probe positions and per-level statistics. `meanPeak` averages the brightest channel of each interior texel. `clipped` counts texels reaching code 255 in any RGB channel. Depth is in metres.

## Capture and format

The capture reads the engine's linear lighting texture and depth before screen reflections, exposure and display processing. It reprojects the overscanned views onto a floating-point cubemap using the actual camera matrices. The GPU integrates GGX half-vector samples across faces with the view along the normal, cosine weighting and solid-angle-based source mip selection. The final RGBA8 atlas is read back once per probe. This work runs only in the offline baker.

SCRE v1 starts with the ASCII magic `SCRE`, then little-endian 32-bit unsigned version, probe count and base edge. Each probe contributes eight little-endian 32-bit floats for centre XYZ, radius, parallax box half-extents XYZ and the fraction of the radius occupied by the fade. The sphere centres and radii come from the exported scene. Box extents and the four supplemental locations are scene-specific approximations in [bake.mjs](bake.mjs).

Each probe then contributes a block of `6 × (edge + 4)` by `2 × (edge + 4)` pixels. The first row is the bottom. Each roughness level uses two rows of three faces in +X, −X, +Y, −Y, +Z, −Z order, with two extra texels on every side sampled across face boundaries. The [runtime sampler](../../../../shaders/captures.glsl) matches the layout in `layout()`. Roughness levels are 0, 0.16, 0.29, 0.43, 0.59 and 0.78. Each RGB channel encodes `log2(1 + 32 × linear) / 11` and alpha encodes radial depth divided by 64 metres. Every channel is clamped and quantized to eight bits.
