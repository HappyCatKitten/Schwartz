# Art and font credits

The geometry of the machines, games, architecture and foliage, character motion, atmospheric effects, sound synthesis and procedural worlds are part of the project. Every world uses the same local Rust renderer. The photographic surface maps, skies and three rock meshes below originate with [Poly Haven](https://polyhaven.com/), which releases its assets under [CC0](https://polyhaven.com/license). The standalone, embedded games run offline. Opt-in streaming builds request selected assets from their deployment.

## Optional material library

The `textures` flag packages seven pairs. The `a` files contain color. Their corresponding `n` files pack tangent-space normals and roughness. The shader does the projection, material mixing and lighting.

| Pair | Original | Artists |
| --- | --- | --- |
| 0 | [Dark Rock 02](https://polyhaven.com/a/dark_rock_02) | Amal Kumar |
| 1 | [Aerial Grass Rock](https://polyhaven.com/a/aerial_grass_rock) | Rob Tuytel |
| 2 | [Rocks Ground 09](https://polyhaven.com/a/rocks_ground_09) | Rob Tuytel |
| 3 | [Rust Coarse 01](https://polyhaven.com/a/rust_coarse_01) | Dimitrios Savva and Rico Cilliers |
| 4 | [Mossy Rock](https://polyhaven.com/a/mossy_rock) | Rob Tuytel |
| 5 | [Cliff Side](https://polyhaven.com/a/cliff_side) | James Ray Cock, Jenelle van Heerden and Dario Barresi |
| 6 | [Rocky Trail 02](https://polyhaven.com/a/rocky_trail_02) | Amal Kumar |

## Skies and rocks

`skies` uses upper-hemisphere panoramas with logarithmic encoding from [Kloppenheim 06](https://polyhaven.com/a/kloppenheim_06_puresky) and [Kloofendal 38d Partly Cloudy](https://polyhaven.com/a/kloofendal_38d_partly_cloudy_puresky). Greg Zaal photographed the originals and Jarod Guest edited the skies.

`scans` uses reduced, quantized mesh positions and triangle indices from [Boulder 01](https://polyhaven.com/a/boulder_01) by Rico Cilliers, [Rock 09](https://polyhaven.com/a/rock_09) by Jenelle van Heerden and [Coastal Cliff 02](https://polyhaven.com/a/coastal_cliff_02) by Rob Tuytel. Each has three levels of detail. The engine rebuilds the normals and applies its own material shading.

The [Windward](../games/windward) scene uses higher-detail versions of Coastal Cliff 02 and Boulder 01, encoded with the [independent page cooker](clusters.md). It shares the photographic materials with the rest of the engine.

The processed files in [assets](../assets) are ready for deployment. Their high-resolution source files and conversion tools are unnecessary for a normal build.

## Ocean Research

The [ocean showcase](../examples/ocean_research/) uses map and simulation data from [OceanResearch by Avery Lanier](https://github.com/N3onNarwhal/OceanResearch/tree/f2e160d46368a577e07492c9dc72c70944b00018). The [MIT notice](../tools/agent/ocean-LICENSE.txt) travels with the browser build. Schwartz generates the public survey vessel, its materials, beach surface and audio. The public build excludes the original fishing boat and source character assets.

## Typography

The browser player embeds [Inter](../web/inter-license.txt) and [IBM Plex Mono](../web/plex-license.txt). Their SIL Open Font License texts accompany the fonts in the source tree and in the self-contained player. The SDK and physics example do not load these fonts.

## Engine code

Schwartz and the Unreal measurements are separate. The Schwartz source and playable packages contain no Unreal Engine code. The banner is original AI-generated key art. The [coupe](../examples/slipstream/razor.rs), [signs](../examples/slipstream/signs.rs) and [streets](../examples/slipstream/city.rs) are models generated with Rust code. Its stills for [Nightshift](media/nightshift.png) and [Slipstream](media/slipstream.png) were captured directly in the browser.
