# Imported surfaces

Select `surfaces` to load textured, UV-mapped mesh materials and decal projectors in the WebGL 2 SDK. [Compare the material update](https://happycatkitten.github.io/Schwartz/#upgrades/2) or [run Lower Sector in daylight](https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/2/day). Both cameras also appear in the [Unreal comparison](https://happycatkitten.github.io/Schwartz/#compare).

## Loading

Build a surface pack using the [Lower Sector cooker](../examples/lower-sector/cook.py) or a [landscape recipe](../examples/showcase/REBUILD.md). Pass the decoded `pack.json` and a callback that returns bytes for each filename. The renderer swaps the texture arrays only after every layer has loaded.

```js
await engine.mountSurfaces(pack, readBytes, (loaded, total) => {
    progress.value = loaded / total;
});
engine.setIllumination({sky: meta.skyTint, sun: meta.solarTint});
```

`setIllumination` accepts two optional linear RGB multipliers in the range [0, 16]. The sky multiplier affects illumination and the environment term used for reflections. The sun multiplier modulates the warm directional light. The `radiance` feature consumes the same tints. Call `engine.setIllumination()` to return to the default sky and sun. Rust hosts can set `renderer.illumination` to `Some([sky, sun])` or `None`. The image loader is specific to the WebGL 2 host.

Use `surfaces,material_layers` to supply optional [layer records](material_layers.md#imported-meshes) in a browser pack. They add repeating normal detail, height-weighted deposits, clear coat, wet films and directional highlights. The two final projector fields control angle fade and local film removal.

## Colour and detail

* The GPU decodes base colour, emissive colour and decals from sRGB before interpolation. Alpha stays linear. Landscape packs use a linear height field in the third array, so it has its own decoding path.
* The deferred lighting pass keeps a sign’s emitted colour separate from its base colour when space permits. The identity attachment’s blue byte stores the logarithmic peak intensity. An unbaked surface stores peak-normalised RGB in the fourth attachment if canopy transmission is off.
* With baked lighting, ordinary static emitters use identity alpha codes 195–254. They represent 60 colours on the outer faces of a 5 × 6 × 4 square-root RGB grid. Codes 3–194 still identify rigid motion records and 255 rejects history. When both the fourth attachment and the alpha code are occupied, the renderer approximates emission by blending its hue into the base colour.
* A temporary renderbuffer builds mipmaps for the packed tangent normals, roughness and metallic channel. Each level filters the squared GGX width. Normal variation broadens the highlight as features shrink on screen. The filter weights fractional edge texels at odd resolutions. No texture readback is needed during gameplay.
* A reciprocal GGX model weights direct lighting, the environment and reflections. A second lobe approximates repeated microfacet scattering. See the [calibration sweep and limits](../benchmarks/Surface/brdf.md).
* A 24-float projector record can set a depth fade slope at index 20. A positive value scales the distance to the end of the projection volume. Index 21 selects RGB premultiplied in linear light. Both fields default to zero for legacy packs. See the [decal specification](../examples/showcase/materials/lower/README.md).

The Lower Sector daylight scene uses the source sun colour and scales imported emission relative to the directional light. Its daylight power, contrast and sign intensity are art-directed. The night tour uses its own lights and wetness. These are conversions of the source scene, with no attempt to run Unreal material graphs at runtime.

## Checks

```sh
python3 tests/microfacet.py
python3 tests/lower_sector_materials.py
node tests/showcase/check.mjs --site dist/site --profile both --materials --strict-views
```

The [browser checks](../tests/showcase/README.md) include sRGB mip filtering, opposing and flat normals, odd dimensions and the average width of mixed glossy and rough surfaces.
