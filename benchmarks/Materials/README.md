# Dynamo material checks

[Generator](https://happycatkitten.github.io/Schwartz/#demo/dynamo) · [Four comparisons](https://happycatkitten.github.io/Schwartz/#upgrades/23) · [GPU observations](dynamo.json) · [Graph language](../../docs/materials.md)

## What changes in the pictures

A 50,448-triangle assembly uses six finishes from [one graph](../../examples/materials/dynamo.json). **A** shows vertex colours. **B** selects the generated surface functions. Both states use the same executable. The selector is the only actor value that changes. The test checks poses, exposure settings and actor data at each stop, then reads the actual rendered frame. The striped baseplate and grooves on the manifold have no image textures.

| View | WebGPU · change in mean absolute RGB codes | Pixels over 32 summed RGB codes | WebGL 2 · change in mean absolute RGB codes |
| --- | ---: | ---: | ---: |
| Assembly | 11.43 | 19.99% | 11.05 |
| Windings | 35.35 | 59.22% | 36.41 |
| Manifold | 17.31 | 43.74% | 15.91 |
| Baseplate | 26.17 | 44.61% | 26.11 |

The percentages come from 1920 × 1080 WebGPU readbacks. WebGL 2 repeats the same poses at 384 × 216. The numbers quantify the effect of switching the finishes within each backend. High contrast and bloom make large differences plausible. The table cannot establish artistic quality, performance or agreement between backends.

## What stays the same across backends

A separate 1024 × 384 test uses 24 swatches. It compares all four channels of each of three render targets, in 8-bit units. The highest root mean square difference between WebGL 2 and WebGPU was **0.00080**. Switching WebGPU to visibility-buffer shading gave a worst difference of **0.06736** straight on and **0.04857** at an angle. No channel differed by more than four codes. These are measurements of surface data before lighting. The AMD Radeon integrated GPU was the only physical device in this run.

The [host tests](../../tests/material_graph.py) exercise invalid types, cycles, dead branches, unsupported expressions, size limits and both shader insertion points. The packed A/B player contains 172,642 bytes of WebAssembly. A separate minimal renderer test built 121,137 bytes without a graph, 121,921 with one lean material and 129,106 with the Dynamo graph. These sizes apply to the selected modules and assets in the test.

## Reproduce

Run from the repository root with the usual WebAssembly toolchain, Node and Playwright installed. Set `CHROME_BIN` and `SCHWARTZ_PLAYWRIGHT` if the local browser and Playwright module live outside their standard locations.

```sh
python3 tests/material_graph.py --build -v
python3 examples/materials/pack.py dist/Dynamo.html
node tests/material_graph.mjs --hardware --extended
node tests/dynamo_web.mjs dist/Dynamo.html --hardware --save=dist/dynamo-frames
node tests/showcase/upgrade_images.mjs dist/site 23
node tests/showcase/dynamo.mjs dist/site --hardware
```

The last two commands require the [assembled gallery](../../examples/showcase/REBUILD.md). To check the local file edition, give the final command the path to its `index.html`. The gallery test opens the third upgrade view, selects a different shot and finish, switches renderers twice, checks the back button and follows a direct link to the fourth view.
