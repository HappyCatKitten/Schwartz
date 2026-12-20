# Lower Sector texture cook

Michael Altuna authored the CC0 source project. The installed files are a render conversion for Schwartz. The source archive is external and pinned by SHA-256 in cook.py.

## Rebuild

Download [the original Lower Sector project](https://michaelaltuna.com/lowersector) as LowerSector.zip. If you're working from a Git checkout, unpack `lower/overrides/` from the [CC0 input kit](../../REBUILD.md) into this directory as `overrides/`. With Python 3.12 and pip, run

    python -m pip install -r requirements.txt
    python cook.py --source /path/to/LowerSector.zip --decals overrides --out cooked
    python cook.py --source /path/to/LowerSector.zip --decals overrides --size 512 --out compact

The required recipe is cook.py, material_parameters.py, requirements.txt and overrides/. The twelve included PNGs preserve every channel of UE's original CC0 decal texture exports. To substitute direct Texture2D exports, point --decals at their TGA directory. The primary PBR images come directly from the artist's ZIP. Every supplied TGA and PNG source matched the original UE texture import metadata. The compact profile preserves all material and decal IDs, using 512² A/B/D and 256² C.

Both default and compact packages were rebuilt with the PNG overrides and verified byte-for-byte against the TGA-based versions.

## Loading

Use index.json and the files referenced by its layers and decalLayers. Each layer has an explicit, zero-based index. All images are top-left origin and lossless by default. Disable browser alpha premultiplication and color conversion on upload. Use UV0 and repeat for mesh textures, applying one sRGB transfer to the RGB of A, C and D. WebGL SRGB8_ALPHA8 handles conversion for A and D while leaving alpha linear. Use RGBA8 for B. Generate mips after filling each array. Array layers have no gutters and UVs are per-layer.

| Array | Size at default settings | RGB | Alpha |
|---|---|---|---|
| A | 25 × 1024² | sRGB base | linear ambient occlusion |
| B | 25 × 1024² | DirectX normal XY, linear roughness | linear metallic |
| C | 25 × 512² | sRGB emissive color | linear paint mask |
| D | 12 × 1024² | sRGB encoding of linear color × opacity | linear opacity |

Packed scalar alpha A/B/C has a minimum encoded byte of one to protect RGB in image pipelines. Treat values at 1/255 as zero for exact black. C alpha is white on all layers without a mask. D retains transparent alpha. A, B and C consume 300 MiB with full RGBA8 mip chains. D adds 64 MiB if loaded.

## Shading

The materials lookup maps the UE object name to a zero-based array layer. Each exported mesh has one material slot. An actor can override its mesh's default material. For instances, the scene's parent and paint override take priority over the texture index defaults. All original material graphs sample UV0 at scale 1. The substitute street mesh repeats its UVs 16 times per axis.

Decode normal XY from B.rg * 2 - 1 and reconstruct positive Z from sqrt(max(1 - dot(xy,xy), 0)). For the original exported GLBs use the negative of cross(N, T.xyz) * T.w as the bitangent, or invert the sampled green once. If reflecting coordinate systems, account for the transform determinant. In the exported geometry the original bitangent points opposite increasing V on 58,834 out of 58,836 nondegenerate comparisons. Ground uses the same normal convention as other layers.

The linear material base color is A.rgb * C.a * paintColor. The default paint color is white, with explicit overrides in instances. Both mask textures use sRGB sampling in UE and have been converted to linear alpha at cook time. The multiplication darkens unpainted areas in the original material graphs. Changing this to a mix would be an artistic adjustment. Emission is C.rgb * layer.emissionGain. The disconnected RollDoor emission node in M_Pipes1 contributes nothing. Glass, hose, blue lights and the red flickering light have standalone values in special. The red fixture's emission gain is multiplied by sin(2*pi*time*sineHz). Emiss_blue has an unused flicker path. Sky lighting is handled outside the material library.

## Emission and exposure

The scene cooker writes `emissionGain` and `sourceSunIlluminance` to `meta.json`. The gain is the value of `--gain` (37 by default) already included in material and decal records. To apply a different exposure to emissive surfaces at load time, multiply the records by the desired gain divided by that stored gain. The light field follows the material multiplier.

The source sun intensity is filtered by its authored sRGB light color. Decoding the RGB values 58, 61 and 60 to linear light and multiplying the Rec. 709 luminance by 0.30 lux gives about 0.01369 lux. The daylight preset can scale the emission by the ratio of rendered to source sun illuminance. This preserves the relationship between the signs and the sun when changing renderer units.

`solarTint` stores the directional light's linear RGB normalized to unit luminance. This preserves its color while keeping sun intensity an independent scalar. `skyTint` stores the sky light's linear RGB at the original brightness. Missing or black tints fall back to white.

## Decals

Each visible decal actor's material name indexes decals. Project onto its local Y/Z plane using local X for depth. Clip outside the projector, use clamp-to-edge and preserve layer order. The outer quarter of the projector fades linearly. Record element 20 holds the slope, 4 for Lower Sector and 0 to disable the fade. This gives the wall graphic about 27% opacity on the two wall panels and 5.8% on the road.

When `decalAlpha` is `premultiplied-linear`, record element 21 is 1. Divide the filtered linear RGB by coverage before applying the depth fade. Earlier material indexes omit this marker and use straight RGB. Use the recovered color with the tint and additive emission, and use its red channel for `roughnessFromRed`. Anisotropic filtering helps preserve the narrow strokes of the tall signs.

The projector restores the original aspect ratio of non-square sources. DecalFace03 uses authored G as grayscale. CC0 and CC01 take opacity from the linear red channel. The unused Decal_Face05 asset is excluded.

The resulting conversion covers all 1,327 PBR material slots and all 51 placed decals, plus five special non-texture materials. It approximates UE rendering and does not recreate its lighting, tonemapping or temporal effects.
