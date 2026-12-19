# Namaqualand materials

These maps come from [Poly Haven](https://polyhaven.com) and the [original Unreal scene](https://dl.polyhaven.org/file/ph-assets/Scenes/namaqualand_ue5.zip). The original assets are [CC0](https://polyhaven.com/license). The browser package uses matching public 1K maps and selected channels from the original UE project.

## Rebuild

With Python 3.12, pip and curl available, run from this directory

    python -m pip install -r requirements.txt
    python gather.py
    python cook.py --out cooked
    python cook.py --size 512 --out cooked/compact
    python sky.py --out cooked

The material recipe needs cook.py, gather.py, fetch_asset.py, discover.py, sources.json, source_materials.json, switches.json, overrides/ and requirements.txt. The sky scripts additionally use sky.py and lighting.py. Download records are pinned locally. The downloader identifies itself to [Poly Haven](https://polyhaven.com) and limits request frequency. The application needs no API connection at runtime.

The 129 PNG downloads are pinned by URL, byte length and digest. They need about 416 MiB in raw/, which can be removed after cooking. The 4 MiB overrides/ folder preserves the needed B-channel translucency, grayscale tint, fog, variation noise and cutout channels from the exported scene. These twenty selected UE textures were verified through the archive's ZIP checksums. The remaining original project is unnecessary to reproduce the browser maps. The 220 WebPs across the two profiles were rebuilt and verified byte-for-byte using this recipe.

## Loading

Use one profile's index.json, a*.webp, b*.webp, c*.webp, variation_noise.webp and fog_mask.webp. The normal profile uses 36 layers per array at 1024², the compact profile 512². Their IDs agree. Including mip chains, all three RGBA8 arrays require 576 MiB or 144 MiB respectively. The 4K Radiance HDR, sky.json and lighting.json sit beside the default profile and can be shared by both profiles.

| Texture | RGB | Alpha |
|---|---|---|
| A | sRGB base | linear ambient occlusion |
| B | linear DirectX normal XY, roughness | linear metallic |
| C | linear displacement, tint mask, translucency | linear cutout opacity |

Decode top-left, straight alpha, no browser color conversion. A uses SRGB8_ALPHA8 and B/C use RGBA8. Hardware sRGB sampling performs the sole color decode. Alpha is clamped to at least 1/255 to prevent loss of data in transparent texels. The source material's hue, saturation, brightness, contrast, active tints, AO, roughness and normal intensity are baked. The values in layers are provenance and wind parameters. Avoid a second color or tint adjustment.

Mesh normals use the same convention as Lower Sector. Unpack B.rg into [−1,1], reconstruct positive Z, then use the negative of cross(N,T.xyz) * T.w for the bitangent of the UE-exported GLB. This equals inverting DirectX green once for a conventional OpenGL basis. Account separately for any reflection applied after import.

Terrain layers 0–3 use Gravelly Sand, Sandy Gravel 02, Rock Face and Tiger Rock. The actor origin is (−63,−63) meters in UE XY and each quad spans 0.25 m. Use repeatsPerMeter (.12 or .16) on world coordinates relative to that origin, or uvScale (.03 or .04) on grid coordinates. The original variation map samples each RGB channel at its own grid-space frequency. Layer indices 4–22 are opaque. Indices 23–35 are two-sided, with C.a cut at .3333 in both color and shadow passes. Backlit subsurface color is A.rgb * pow(C.b,subsurfacePower) * subsurfaceGain in linear space.

The default texture budget uses WebP quality 92 on base color, 7-bit normal XY and 6-bit roughness/AO. Independent data channels use lossless WebP to avoid chroma filtering. Pass --archival for full 8-bit packed channels and lossless color.

## Sky

The 4096×2048 [Klippad Sunrise 2](https://polyhaven.com/a/klippad_sunrise_2) HDR is unrotated linear radiance. In sky space, Y points upward, U=.5 faces +X and U=.75 faces +Z. Apply the same world-to-sky rotation to surface normals and background directions. sky.json stores the luminance-weighted sun center, peak and original UE sky settings.

For diffuse ambient lighting evaluate lighting.json's nine RGB coefficients against [1,x,y,z,xy,yz,3y²−1,zx,x²−z²] at a unit normal. With a separate sun, use ambient plus sun.overPi * max(dot(N,sun.direction),0) times shadow visibility. Without one use full by itself. Both modes incorporate the Lambertian division by π. Apply albedo and exposure afterward. Angular integration excludes a 0.6° disk and immediate glare in the separated variant. Its mean absolute RGB error at eight reference directions was 0.013 against direct integration.
