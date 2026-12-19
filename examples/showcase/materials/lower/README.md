# Lower Sector texture cook

Michael Altuna authored the CC0 source project. The installed files are a render conversion for Schwartz. The source archive is external and pinned by SHA-256 in cook.py.

## Rebuild

Download [the original Lower Sector project](https://michaelaltuna.com/lowersector) as LowerSector.zip. In this directory with Python 3.12 and pip, run

    python -m pip install -r requirements.txt
    python cook.py --source /path/to/LowerSector.zip --decals overrides --out cooked
    python cook.py --source /path/to/LowerSector.zip --decals overrides --size 512 --out compact

The required recipe is cook.py, material_parameters.py, requirements.txt and overrides/. The twelve included PNGs preserve every channel of UE's original CC0 decal texture exports. To substitute direct Texture2D exports, point --decals at their TGA directory. The primary PBR images come directly from the artist's ZIP. Every supplied TGA and PNG source matched the original UE texture import metadata. The compact profile preserves all material and decal IDs, using 512² A/B/D and 256² C.

Both default and compact packages were rebuilt with the PNG overrides and verified byte-for-byte against the TGA-based versions.

## Loading

Use index.json and the files referenced by its layers and decalLayers. All images are top-left origin and lossless by default. Preserve all channels with unassociated alpha and browser color conversion disabled. Use UV0 and repeat for mesh textures, with one sRGB transfer applied to the RGB of A, C and D. WebGL SRGB8_ALPHA8 handles conversion while leaving alpha linear. Use RGBA8 for B. Generate mips after filling each array. Array layers have no gutters and UVs are per-layer.

| Array | Size at default settings | RGB | Alpha |
|---|---|---|---|
| A | 25 × 1024² | sRGB base | linear ambient occlusion |
| B | 25 × 1024² | DirectX normal XY, linear roughness | linear metallic |
| C | 25 × 512² | sRGB emissive color | linear paint mask |
| D | 12 × 1024² | sRGB decal color | linear opacity |

Packed scalar alpha A/B/C has a minimum encoded byte of one to protect RGB in image pipelines. Treat values at 1/255 as zero for exact black. C alpha is white on all layers without a mask. D retains transparent alpha. A, B and C consume 300 MiB with full RGBA8 mip chains. D adds 64 MiB if loaded.

## Shading

The materials lookup maps the UE object name to a zero-based array layer. All original material graphs sample UV0 at scale 1. The engine template floor requires a substitute mesh. For a fine street pattern, choose an appropriate repeat on its UVs.

Decode normal XY from B.rg * 2 - 1 and reconstruct positive Z from sqrt(max(1 - dot(xy,xy), 0)). For the original exported GLBs use the negative of cross(N, T.xyz) * T.w as the bitangent, or invert the sampled green once. If reflecting coordinate systems, account for the transform determinant. In the exported geometry the original bitangent points opposite increasing V on 58,834 out of 58,836 nondegenerate comparisons. Ground uses the same normal convention as other layers.

The linear material base color is A.rgb * C.a * paintColor. The default paint color is white, with explicit overrides in instances. Both mask textures use sRGB sampling in UE and have been converted to linear alpha at cook time. The multiplication darkens unpainted areas in the original material graphs. Changing this to a mix would be an artistic adjustment. Emission is C.rgb * layer.emissionGain. The disconnected RollDoor emission node in M_Pipes1 contributes nothing. Glass, hose, blue lights and the red flickering light have standalone values in special. The red fixture's emission gain is multiplied by sin(2*pi*time*sineHz). Emiss_blue has an unused flicker path. Sky lighting is handled outside the material library.

## Decals

Each visible decal actor's material name indexes decals. Project using the actor transform, local Y/Z plane and X projection depth. Clip outside the projector, use clamp-to-edge and preserve layer order. D.rgb * tint provides base color. D.rgb * emission provides additive emission in linear light. D.a provides coverage. Use the prescribed roughness or D.r for roughnessFromRed. Non-square sources were resized to the square array extent in normalized UV space. The projector supplies their final aspect ratio. DecalFace03 uses authored G as grayscale, already replicated during cooking. CC0 and CC01 use luminance opacity decoded from the red color channel. The unused Decal_Face05 asset is excluded.

The resulting conversion covers all 1,327 PBR material slots and all 51 placed decals, plus five special non-texture materials. It approximates UE rendering and does not recreate its lighting, tonemapping or temporal effects.
