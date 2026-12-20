# GGX calibration

The opaque direct-light response now uses the same directional albedo for the incoming and outgoing light paths. A broad second lobe returns power lost to repeated microfacet scattering. Previously a view-only multiplier brightened the original sharp lobe, and swapping the viewer with the light could change the BRDF.

## Measured sweep

[Results with hardware, limits and digests](brdf-results.json) cover 6,300 samples **per backend** on AMD Radeon hardware. Each probe extracts the production shading functions from GLSL and WGSL, runs them under WebGL 2 and WebGPU, and scores linear float32 readback against a separate double-precision reference. The table shows the larger peak from the two backends. All thresholds apply to these samples.

| Metric | Before | After | Acceptance |
| --- | ---: | ---: | ---: |
| Scaled direct error | 0.31396 | 0.01031 | ≤ 0.012 |
| Scaled reciprocity error | 0.82606 | 0.000002 | ≤ 0.001 |
| Absolute specular power error | 0.08988 | 0.001113 | ≤ 0.0025 |
| Absolute diffuse power error | 0.03195 | 0.001113 | ≤ 0.0025 |
| Filtered roughness error | 0.11082 | < 0.000001 | ≤ 0.0003 |
| Scaled WebGL / WebGPU disagreement | < 0.000001 | < 0.000001 | ≤ 0.001 |

Direct error divides absolute radiance error by the larger of 0.2 and the reference channel. The floor keeps nearly black samples from dominating the score. Reciprocity divides out the incident cosine, swaps light and view, and scales by the larger response with the same floor. The largest remaining direct error occurred on a white conductor with roughness 0.137, a normal-incidence light and a view cosine of 0.023. The sweep includes nine roughnesses, five metallic weights, two base colours, seven view cosines and five light configurations with their reverses.

The CPU furnace test integrates the fitted lobes over a white hemisphere. Across 25,575 material and view combinations, the largest error on a white dielectric or white conductor was 0.002595. Maximum total reflected power was 1.00191 for one unit of incident radiance, within the ±0.004 allowance for fits and quadrature. Power can slightly exceed one. The GPU uniform-sky check separately measures the closed-form environment evaluation.

## Model

- The reference integrates the height-correlated Smith distribution by changing variables from the incident direction to the half vector. It splits the azimuth into fully and partly visible intervals and uses Gauss–Legendre quadrature. At unit GGX width, the independent analytic result for unit Fresnel is `1 − v log(1 + 1/v)`, with `v = N·V`. A separate [visible-normal test](../../tests/microfacet.py) uses a disk sampling method described by [Heitz](https://jcgt.org/published/0007/04/01/).
- The runtime uses compact rational fits trained on 71 widths and 78 view cosines. The two terms are single-scatter missing power and the Schlick residual. GGX width is squared perceptual roughness. The minimum roughness is 0.08 and the angular fit clamps its cosine to 0.023 near grazing. The direct distribution uses the squared cross product for precision close to a mirror highlight.
- Multiple scattering follows the [Imageworks model](https://blog.selfshadow.com/publications/s2017-shading-course/imageworks/s2017_pbs_imageworks_slides_v2.pdf#page=19) with [Hill’s second-bounce correction](https://blog.selfshadow.com/2018/06/04/multi-faceted-part-2/). If `E` is the cosine-weighted mean single-scatter power and `F` the mean Schlick Fresnel, the return factor is `F² E / (1 − F (1 − E))`. The shape is proportional to the product of the missing powers for light and view. Diffuse transmission similarly uses both remaining powers divided by their hemispheric mean. The white-conductor limit has zero diffuse.
- For packed normal mips, unresolved variance is `1 − |mean normal|²`. Half is assigned to each isotropic slope axis before the fourth root converts squared width back to roughness. This is a filtering approximation. The probe checks the final reduction on controlled normal moments. [Texture tests](../../tests/showcase/surfaces.mjs) cover actual mip contents and dimensions.

These checks concern opaque isotropic surfaces under an unoccluded white directional light and a constant environment. They do not measure scene lighting, coloured interreflection, visibility, layered coatings, glass or performance. The reference uses the same multiple-scattering model with numerical integrals in place of fitted terms. It is not a full microfacet random walk or evidence of visual equivalence to another engine.

## Reproduce

Use Python with NumPy and the [browser test environment](../../tests/showcase/README.md). Select a new output directory for each run.

```sh
python3 tests/microfacet.py
python3 benchmarks/Surface/test_brdf.py
python3 benchmarks/Surface/test_brdf.py --report
node benchmarks/Surface/brdf_gpu.mjs --hardware --out /tmp/ggx-after
node benchmarks/Surface/brdf_gpu.mjs --hardware --baseline --root /path/to/old-checkout --out /tmp/ggx-before
```

The previous checkout should contain the original view-dependent GGX functions. The baseline command records failures without gating. Omit `--hardware` for a software smoke test or pass `--shaders-only` for source extraction without a browser. Each browser run writes the compiled probe sources, two raw float32 arrays, two sphere charts and `brdf.json`. The eight floats per case are direct RGB, filtered roughness, reflected RGB and red diffuse power. Each chart uses 0.35 sky radiance and 2.8 perpendicular directional irradiance under one fixed Reinhard curve and sRGB display transfer. These images are diagnostics. All scoring happens before display transforms.

## What changed in a real scene?

[Street and Bridge](ggx-vs-ue.json) use two fixed Lower Sector cameras and the same packaged UnrealGame reference as the [qualification run](../Parity/). With the same render settings and 32 warm-up frames, the full-screen RGB mean absolute error moved in opposite directions. Street went from 23.221 to 23.347 and Bridge from 23.118 to 22.928 out of 255. This is a material calibration result. Differences in indirect lighting, atmosphere, exposure and other passes remain. The [WebGPU](ggx-sector-webgpu.json) and [WebGL 2](ggx-sector-webgl2.json) captures also measure the change relative to Schwartz's previous shading.

| Route | Queued frames/s | Mean ms/frame | p95 batch mean ms/frame | p95 CPU submit ms | Raw samples |
| --- | ---: | ---: | ---: | ---: | --- |
| Street | 30.49 → 29.37 | 32.80 → 34.05 | 35.48 → 36.94 | 1.25 → 1.55 | [before](ggx-street-before.json) · [after](ggx-street-after.json) |
| Bridge | 29.03 → 29.69 | 34.45 → 33.68 | 38.62 → 39.77 | 1.58 → 1.38 | [before](ggx-bridge-before.json) · [after](ggx-bridge-after.json) |

Each run drove 1,200 frames at 1920 × 1080 on AMD RDNA 2 with WebGPU. The order was Street before, Street after, Bridge after, Bridge before. A detached canvas and a queue fence every eight draws measure throughput. The batch percentile is computed over the 150 batch means, with no display synchronisation. Neither column measures individual GPU draws. One run per condition does not establish a speed change.

To repeat, use the same source assets, card settings, cameras and SDK features for both builds. Set `OLD` and `NEW` to their respective hosted Lower Sector directories. For the physical calibration baseline, use the pre-change checkout at `26d208f`.

```sh
node tests/showcase/sector_views.mjs --site "$NEW" --reference "$OLD" --width 1920 --backend webgpu --paired 25 --save --out /tmp/ggx-pair
python3 benchmarks/Surface/compare_lighting.py "$REF" /tmp/ggx-pair 25
for route in street bridge
do
  node benchmarks/Parity/replay.mjs --site "$NEW" --route "$route" --backend webgpu --width 1920 --sustained queued --batch 8 --out /tmp/ggx-time
done
node tests/showcase/sector_offline.mjs "Lower Sector.html" "Lower Sector Compact.html" --hardware
```

Set `REF` to the directory containing the reference PNGs named in the metrics file. Repeat the timed command with `OLD` in a separate output directory. The offline test disables network access and opens the full WebGPU and compact WebGL 2 packages from disk.
