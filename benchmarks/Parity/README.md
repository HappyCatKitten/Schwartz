# Lower Sector rendering checks

[Move the comparison slider](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair) · [See the 65 checks](https://happycatkitten.github.io/Schwartz/extras/quality.html#plan) · [Run the current daylight scene](https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/1/day)

[Interactive frame timings](https://happycatkitten.github.io/Schwartz/extras/quality.html#performance/street) · [Browser cadence](browser-timing.md) · [GPU passes](profiles.md) · [Colour controls](colour-check.md) · [Separating paint and glow](emission.md) · [Compare before and after](https://happycatkitten.github.io/Schwartz/#upgrades/21)

The original browser measurements use the [archived player](https://github.com/HappyCatKitten/Schwartz/tree/afa49f926445b4e8b550c7c414b8a9e2d0195804/scenes/lower-sector). The live player includes the newer material fixes. Use the archive to reproduce the baseline.

Both runtimes now render Michael Altuna’s [original map](../../examples/showcase/export/lower/README.md) from its Street and Bridge cameras. Both are 1920 × 1080. The left image is a standalone Linux Development UnrealGame with cooked content. The right image is the Full Schwartz WebGPU player. The cameras agree. The two scenes still differ in sky, light response, reflections, exposure and some materials.

[Replay both 20-second routes](route.md) · [Check the lamp switch](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/lamp) · [Compare surface properties](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/base)

## Moving cameras

[Watch Street](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/reel-street) · [Watch Bridge](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/reel-bridge) · [Check the capture method and repeat errors](paired.md)

Both 20-second routes reached the end in both runtimes. [Check the sampled poses](motion.md) or [recreate the sequences](sequences.md). Compare the [light at the truck](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/truck) and step from the [last frame before the cut](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/street-end) to the [first frame after the cut](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/street-cut). The [still-image report](still-errors.md) quantifies the remaining window and shadow differences.

The paths and lamp positions are benchmark data. The camera conversion, frame validation and [pass counters](ue_csv.md) can be reused on other scenes. None of these measurements changes how the engine renders imported assets.

## What was measured

| Observation | Evidence | Important limit |
| --- | --- | --- |
| UE 5.9.0, High, software Lumen settings, TSR at 100%, virtual shadows, Vulkan SM6 | [Packaged settings, device and browser readback](packaged.json) | Project switches indicate configuration. They cannot establish which individual passes executed. |
| Original level, 270 input packages, no replacement actor list | [Manifest tool](manifest.md) and [original archive](../../examples/showcase/export/lower/README.md) | The browser conversion substitutes some built-in geometry, environment and shading. |
| 1,328 map placements, 90 distinct map meshes, 312,326 triangles | [Vertex, camera and light audit](lower-inputs.md) | The projection test includes hidden vertices. It excludes the template floor and 19 cube proxies. |
| 90 of 90 map mesh assets have Nanite disabled | [Asset flags and light components](asset-flags.json) | A project setting cannot force a non-Nanite mesh to take that path. The original city is a lighting test. Use [Cove](../Hierarchy/README.md) to test streaming in Schwartz. |
| Released browser player on both WebGPU and WebGL 2 | [Historical reference manifest](lower-sector.json) | This is an untimed capability check on one Linux host. The earlier Epic-quality editor reference is separate. |
| Base colour, metallic, roughness, world normals and radial depth | [Diagnostic capture](ue-buffers.md) and [buffer comparison](buffers.md) | These buffers come from a separately labelled editor game-mode pass, with and without temporal AA. The published final images above come from the packaged game. |

The initial stills deliberately disable UE texture streaming to use resident material data, as on the browser side. The [runtime log summary](packaged.json) calls out the difference from the normal-streaming target for travel tests. Runtime and browser use distinct shading algorithms. No real-time speed comparison or blanket parity claim follows from these images.

## Reproduction

1. Prepare the trusted, unmodified [CC0 source packages](../../examples/showcase/export/lower/README.md) and the [Schwartz tour](../../examples/showcase/REBUILD.md). Keep editor, cooked game, private caches and source packages outside this repository.
2. Follow the [packaging recipe](ue_cook.md). Use the same non-streaming setting for both camera labels. Both reference views were captured after the input configuration fix.
3. [Collect the hardware and build manifest](manifest.md). Run the following asset probe with Python 3.12. Set `UE_EDITOR` to an installed, compatible UnrealEditor-Cmd. The command stages trusted content in temporary storage and uses the Agent Toolkit's isolated commandlet launcher.
4. [Audit the two camera records](lower-inputs.md), [check the render buffers](ue-buffers.md) and repeat the tests. The optional workspace variable enables integration checks.

```sh
python3 benchmarks/Parity/inspect_level.py "$LOWER_WORKSPACE/ue" --out /tmp/asset-flags.json
cat "$WORK/logs/street-hi.stdout" "$WORK/logs/bridge-hi.stdout" > /tmp/poses.log
python3 benchmarks/Parity/lower_inputs.py "$LOWER_WORKSPACE" \
  --ue-log /tmp/poses.log --asset-flags /tmp/asset-flags.json --out /tmp/inputs.json
LOWER_WORKSPACE="$LOWER_WORKSPACE" python3 -m unittest discover -s benchmarks/Parity
```

[Build the progress page](../../examples/showcase/quality/README.md). Only the compressed previews go on Pages. The lossless captures, cooked packages, full logs and third-party runtime stay local.
