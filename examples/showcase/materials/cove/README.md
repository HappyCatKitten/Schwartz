# Smuggler’s Cove materials

These maps come from [Poly Haven’s original UE5.5 scene](https://dl.polyhaven.org/file/ph-assets/Scenes/smugglers_cove_ue5.5.zip) and its matching public [CC0 assets](https://polyhaven.com/license). The browser package includes 42 mesh materials, five landscape surfaces and parameters for the ocean shader.

## Rebuild

With Python 3.12, pip and curl available, run from this directory

    python -m pip install -r requirements.txt
    python cook.py --out cooked
    python verify.py --out cooked
    python sky.py --out cooked

The cooker needs cook.py, recipe.py, pixels.py, discover.py, fetch_asset.py, requirements.txt, sources.json, ue_sources.json and overrides/. Add verify.py for offline checks and sky.py plus lighting.py for the environment. The two profiles share one download pass. Use --resume on cook.py to reuse completed layers with matching source selections and output hashes.

The cooker reads 75 individual public PNGs totaling 270,949,822 bytes using pinned URLs, byte lengths and checksums. Downloads are throttled and processed in memory. The 66 reduced maps in overrides/ cover project-specific texture layouts and masks. Their archive names, ZIP checksums, source resolutions and reduced PNG digests are recorded in ue_sources.json. Several public rock and bark assets use newer UV layouts, so those layers use UE exports. The rebuild needs no local Unreal installation. Runtime requires no connection to Poly Haven.

## Load a profile

Use index.json and its three sets of 47 WebP images. The default profile is 1024², and compact/ is 512² with identical IDs. All three arrays with mip chains occupy about 752 MiB or 188 MiB in RGBA8.

| Array | RGB | Alpha |
|---|---|---|
| A | sRGB base color | ambient occlusion |
| B | linear DirectX normal XY, roughness | metallic |
| C | linear subsurface color | opacity |

Decode from the top left with straight alpha and browser color conversion disabled. Upload A as SRGB8_ALPHA8 and B/C as RGBA8. Every alpha value is at least 1/255 to protect the RGB data. Treat that minimum as zero where exact black matters. Base color uses WebP quality 92, normal XY uses 7 bits and AO and roughness use 6 bits. All independent channels in B and C are compressed losslessly after packing.

Use UV0 for meshes and index.materials for the mapping from UE object names. A primitive’s material is given by the exported primitive_materials array. Some shrub meshes have empty UE sections and therefore skip slots. Cut out C.a below .3333 in the depth, shadow and color passes for IDs 13, 24, 25 and 31. The leaf layers 24, 25 and 31 already contain the baked linear transmission color in C.rgb. The specular property follows UE’s scalar convention.

Unpack B.rg into [−1,1] and reconstruct a nonnegative Z. The original GLBs require a bitangent of −cross(N,T.xyz) × T.w, equivalent to negating DirectX green once for a conventional OpenGL basis. Account separately for reflections applied when changing coordinate systems.

Landscape IDs 0–4 are coast, sand, cliff, ocean and grass in weightmap order. Compute texture coordinates from UE XY in meters relative to (−508,−508), multiplied by each layer’s repeatsPerMeter. The ocean surface uses separate shader parameters in index.water. Supply a procedural surface normal for the waves. The Epic water normal texture is excluded.

## Environment

The UE scene uses procedural SkyAtmosphere and VolumetricCloud actors. For the browser, [Kloofendal 48d Partly Cloudy (Pure Sky)](https://polyhaven.com/a/kloofendal_48d_partly_cloudy_puresky) by Greg Zaal and Jarod Guest gives an open horizon, cumulus clouds and a 47.89° sun. An alternative from the original project’s Poly Haven collection, [Secluded Beach](https://polyhaven.com/a/secluded_beach) by Greg Zaal, has shore trees and a 31.94° sun close to the UE scene’s 31.53°. Generate that option with

    python sky.py --sky beach --out beach

Each output includes the original 4096×2048 Radiance HDR, sky.json with source, peak and sun center, and lighting.json with diffuse spherical harmonics. In sky space Y is up, U=.5 faces +X and U=.75 faces +Z. Apply the same world-to-sky rotation to light vectors, surface normals and background lookups. The solar peak exceeds 65,504, so scale radiance before half-float storage.

Evaluate the nine RGB coefficients against [1,x,y,z,xy,yz,3y²−1,zx,x²−z²] at a unit normal. With separate sun shadows, use ambient plus sun.overPi × max(dot(N,sun.direction),0) × visibility. For a single unshadowed evaluation use full. Both options include the Lambertian division by π. Apply albedo and exposure afterward.
