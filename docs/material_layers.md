# Layered surfaces

Use a thin film for varnished wood, a tangent direction for brushed steel, or a second set of maps for deposits on a wall. The same geometry pass writes all layers. Lighting reads one compact optical record per pixel. The [Dynamo comparison](../benchmarks/Surface/layers.md) keeps the model, camera and lamps fixed while switching these effects.

## Material graphs

These [graph](materials.md) outputs select `material_layers` automatically. They work with WebGPU, WebGL 2 and the native OpenGL player. Graphs use the current mesh UVs to orient the detail normal and brushing. If the UVs collapse to a point, the shader constructs a perpendicular axis from the surface normal.

```json
{
  "version": 1,
  "nodes": {
    "cells": ["mul", "uv", [20, 72]],
    "grain": ["noise", "cells"],
    "slope": ["sub", "grain", 0.5],
    "directional": ["mul", "slope", 0.055],
    "polish": ["vec2", 0, "directional"],
    "stain": ["heightBlend", 0.26, 0.5, "grain", 0.8]
  },
  "styles": {
    "16": {
      "base": [0.76, 0.41, 0.19], "metallic": 0.91, "roughness": 0.31,
      "coat": 0.46, "coatRoughness": 0.18,
      "anisotropy": 0.68, "direction": 0.5,
      "detailNormal": "polish", "wetness": 0.12,
      "dirt": "stain", "dirtColor": [0.18, 0.28, 0.19]
    }
  }
}
```

| Output | Default | Meaning |
| --- | --- | --- |
| `coat` | 0 | Fraction covered by a dielectric film, from 0 to 1 |
| `coatRoughness` | 0.2 | Perceptual roughness from 0.1 to 1, independent of the substrate |
| `anisotropy` | 0 | Stretch from −1 to 1. Negative values swap the wide and narrow axes |
| `direction` | 0 | Rotation from the tangent in half turns. 0.5 turns the brush through 90° |
| `detailNormal` | [0, 0] | Two signed tangent slopes clamped to [−1, 1]. Zero preserves the existing normal |
| `wetness` | 0 | Water coverage from 0 to 1. Water covers the coat and darkens porous substrates |
| `dirt` | 0 | Coverage of a rough dielectric deposit, from 0 to 1 |
| `dirtColor` | [0.20, 0.145, 0.105] | sRGB deposit colour |

Use `heightBlend(mask, low, high, contrast)` to change any mix weight. After clamping inputs to [0, 1], the top layer receives weight `w = mask × 2^(4 × contrast × (high − low))`. The output is `w / (1 − mask + w)`. A completely masked surface stays masked, a fully exposed surface stays exposed and equal heights leave coverage unchanged. The operation alone adds no renderer dependency.

Use `noise`, `stripe` and `width` for small repeating marks. The compiler samples detail at explicit neighbour offsets and adds the unresolved slope spread to squared GGX width. Keep varying inputs to `detailNormal` in UV or world coordinates. Mesh derivatives are captured before divergent branches and cutouts. The visibility resolve uses the selected triangle's UV and world-space differentials.

## Imported meshes

Build the browser SDK with `--modules webgpu,surfaces,material_layers`. In an [imported surface pack](surfaces.md), set `surfaceLayers` to one object or `null` per material. Omitting the array preserves the original GPU table. A bad count, range or texture index fails mounting before image reads.

```js
pack.surfaceLayers = pack.materials.map(() => null);
pack.surfaceLayers[0] = {
    coat: 0.7, coatRoughness: 0.2, anisotropy: -0.5, direction: 0.25,
    detail: 1, repeat: [6, 8], detailStrength: 0.4,
    coverage: 0.32, contrast: 0.7, baseHeight: 0.5, wetness: 0.19
};
await engine.mountSurfaces(pack, readBytes);
```

The example requires a second texture layer. `detail` selects a zero-based index into the existing A/B/C arrays. Its default of −1 selects no texture. Scale the original UVs with `repeat`, two positive factors from 0.001 to 4096. `detailStrength` scales the tangent slope from 0 to 8, defaulting to 1. This normal detail works independently of pigment coverage.

`coverage` defaults to 0. A positive value blends the detail layer's A colour and AO, B roughness and metallic, using C alpha for height. `contrast` defaults to 0 and `baseHeight` to 0.5. All three are in [0, 1]. Explicit texture gradients select the mip at the scaled footprint. Roughness blends in squared GGX width. The original opacity still governs cutout coverage. Dynamic puddles supply additional wetness, and combining `material_layers` with `coatings` adds a film over style 8 paint.

The existing 24-float decal projector keeps its depth fade and premultiplied colour flags at indices 20 and 21. Index 22 fades paint at grazing angles, reaching full opacity at the supplied absolute normal cosine. Index 23 controls how much opaque paint removes the underlying film and brushing. Both default to zero. Projection coverage integrates the projected pixel bounds at all six box faces. The paint lookup retains its explicit UV gradients.

## Rendering and limits

* Sun, point and spot lights use an elliptical GGX distribution and height-correlated Smith masking. Stretch preserves the product of the two width axes. The minimum width limits unstable highlights. The broad scattering term still uses the isotropic fit.
* The dielectric film has its own GGX lobe. Light entering and leaving the substrate loses the corresponding directional reflection at each interface. The film blends normal-incidence reflectance from 0.04 for clear coat to 0.0204 for water. Both lobes share one perturbed normal. This model omits internal bounces between the film and substrate and thin-film interference.
* Panel lights approximate the film with the integrated response. Environment and screen reflections share a single filtered ray for both lobes, with more weight on the lower lobe for metals. The replacement pass removes the same weighted environment response that the lighting pass added.
* An RGBA8 target costs four bytes per rendered pixel when the surface module has not already allocated it. The main and optional mirror views use slots 39 and 40. Alpha byte 1 marks an optical record. RGB stores 5 bits each of coverage, roughness and stretch, 2 of water fraction and 7 of brush direction. Lightmaps start at alpha byte 2. Baked lighting, canopy transmission and stored emissive hue take precedence. Those pixels still get the geometric and substrate changes but cannot carry a second optical record.
* The browser pack sends three optional RGBA32F texels per material after decal references. The unused actor-zero rectangle points to them. Older packs retain their original byte offsets and need no conversion.
