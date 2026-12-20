# Reimporting surface edits

[Refresh a project](../../tools/agent/material_reimport.md) · [Supported material inputs](../../docs/unreal-materials.md) · [Static bake comparison](https://happycatkitten.github.io/Schwartz/#upgrades/24)

## What was measured

We tested the same reimport path on a dense city block and a boat. In each project, we edited one actor’s tint to [0.7, 0.1, 0.4] and its roughness to 0.22, then converted an independent editor export to a new directory. A separate clean conversion of that export provided the expected actor records. Every actor field matched after applying only those two edits to the expected records. The previous editable project JSON kept the same checksum.

| Result | [Lower Sector](lower-reimport.json) | [OceanResearch](ocean-reimport.json) |
| --- | ---: | ---: |
| Linked mesh placements | 1,348 | 3 |
| Material slots | 101 | 5 |
| Ambiguous links | 0 | 0 |
| Local swatches | 51 | 5 |
| Review findings that need attention | 0 | 9 |

The city’s 36 mesh materials and 15 projector materials accounted for 201 direct inputs, 17 constants and two known time-dependent inputs. Adding projector diagnostics preserved all 101 GLBs and all 101 texture files byte for byte. The audit covers the inputs understood by this translator. The [surface check](materials.md) documents additional limitations on glass, lighting, UV transforms and blended layers.

The fishing boat used direct or constant surface inputs. The water material depended on scene depth, panning, a custom normal blend and a nonconstant opacity calculation. The report retains individual findings, including the omitted terrain paint layers. It identifies the source property, reason and a locally generated swatch for each. The Ocean adapter supplies its own water and weather.

## Independent tests

* [Two transient instances](ue-material-instances.json) used a generated Unreal parent, different scalar, colour and texture overrides, and UV1 with nonuniform scale and offset. All 512 pixels matched the independent linear blend calculation. The commandlet saved zero assets.
* A [generated 512 × 288 panel](bake-witness.json) exercises masks, interpolation, multiplication and addition. The comparison reproduces the earlier neutral fallback and uses the new CPU bake for the coloured side. All 147,456 pixels matched the independent calculation. This diagnostic isolates the expression evaluator from final scene lighting.
* [Reimport fixtures](../../tests/toolkit_unreal_reimport.py) check local precedence, renamed actors, duplicate targets, per-image edits, projector layers, project boundaries and a real MCP transfer. The browser test checks the offline report’s images, filters, pagination, status list and reimport decisions at 1344, 390 and 320 pixels.

## Run locally

Create two exports of the same map with the [importer](../../docs/unreal-conversion.md). Use a new trial directory and the Python dependencies for the toolkit. Source projects and private previews stay local.

```sh
python3 benchmarks/Import/reimport.py first/scene.json second/scene.json trial
node benchmarks/Import/reimport.mjs trial/preserved
SCHWARTZ_TEST_BROWSER=1 python3 -m unittest discover -s tests -p 'toolkit_unreal*.py'
```

The [editor tests](../../docs/unreal-materials.md) describe how to reproduce the standalone panel and the temporary material instances. The panel test works without an Unreal installation.
