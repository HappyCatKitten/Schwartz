# Static lightmaps for Lower Sector

This optional offline step runs after the level exporter and material cooker. It uses Python 3, NumPy, Pillow with WebP support, a C++17 compiler with OpenMP, and an installation of [Embree 4](https://www.embree.org/). The browser only needs the baked data.

## One-command recipe

On a little-endian Linux host install a C++17 compiler with OpenMP and Embree 4 development files. The reference bake used GCC 15.2, Embree 4.3.3 and Python 3.12. The Python dependencies are pinned in `requirements.txt`. From this folder, with your virtual environment active, run

```sh
python3 -m pip install -r requirements.txt
BAKE_NATIVE=1 bash bake.sh ../lab ../materials ./generated 5
```

`build.sh` compiles the helper programs and runs the synthetic tests. `bake.sh` includes the build and tests, then bakes the supplied level. Its arguments are the exported level directory, cooked material directory, output directory and optional thread count. Paths are relative to the calling directory. These scripts do not install packages or download scene data.

Set `EMBREE_ROOT` to an installation prefix if the headers and libraries are outside the compiler search paths. For separate paths, set `EMBREE_INCLUDE_DIR` to the parent of `embree4/` and `EMBREE_LIBRARY_DIR` to the directory containing the library. `PYTHON` and `CXX` select alternative interpreters and compilers. `BAKE_NATIVE=1` enables the reference build's CPU-specific optimizations. Omit it for a generic binary. Inputs, sequence seeds and sample counts are deterministic. Different CPU instruction sets and library builds can cause small floating-point or encoded-byte differences.

See [source and dependency notices](LICENSES.md) for asset provenance and upstream licensing.

## Individual steps

Run these commands from the directory containing `lightmap.py`. Use a compiler that can find the Embree headers and library. For a custom install pass `-I/path/to/include -L/path/to/lib -Wl,-rpath,/path/to/lib` to the compiler too.

```sh
bash build.sh
python3 lightmap.py --source ../lab --materials ../materials --output .
python3 local.py --source ../lab --materials ../materials --atlas . --output . \
  --lights lights.json --samples 256 --area-samples 128 --patch-samples 16
```

The source directory holds `scene.json` and the exported `glb/*.glb` files. The materials directory holds the index and packed WebP maps. The default bake uses eight CPU threads, 256 cosine-weighted rays and 64 solar samples per shaded texel. It takes the key direction from the original directional light.

A quick preview and a second lighting setup can be built independently.

```sh
python3 lightmap.py --size 1024 --samples 16 --sun-samples 8 --output draft
python3 lightmap.py --sun -0.75 0.50 0.42 --sun-radius 0.8 --output afternoon
```

The override vector points from the surface toward the sun in right-handed world coordinates with Y up. The angular radius is in degrees. Changing either the sun direction or the static geometry requires a new bake. Intensity and tint can vary at runtime. Each atlas must use its matching layout.

## Runtime contract

* `atlas.json` maps each receiving actor's `name` to `[biasU, biasV, scaleU, scaleV]`. Evaluate `bias + scale * TEXCOORD_1`, with the same top-left origin as the GLB and texture images. The procedural ground maps local XZ through `xz / 10 + 0.5` and tiles its base UVs 16 times. Generic cube lights cast shadows without consuming atlas space. Both lighting passes let rays travel through the six glass panes without attenuation. The sky is excluded.
* `atlas.webp` is lossless linear RGBA8 data. Disable premultiplication, image color conversion and vertical flips. Use bilinear sampling at mip level zero to avoid leaking between adjacent islands.
* `atlas-info.json` records the exact normalized world-space sun direction, ray counts and UV coverage. The baker verifies every output byte after encoding.

| Channel | Quantity |
| --- | --- |
| Red | Cosine-weighted visibility of the upper sky hemisphere. An isolated upward surface gets 1 and a vertical surface gets 0.5. |
| Green | Soft directional visibility. Multiply by the runtime normal cosine. |
| Blue | Square root of directional irradiance from a single diffuse bounce, scaled by the hit material's linear diffuse luminance. Square the sample before use. |
| Alpha | Local visibility with smooth falloff over two metres. The minimum byte is 1. |

A minimal lighting expression in linear units can use the following terms. The AO channel can drive local ambient or specular occlusion separately.

```glsl
vec4 light = textureLod(lightmap, bias + scale * uv1, 0.0);
float direct = light.g * max(dot(normal, sunToward), 0.0);
vec3 irradiance = skyRadiance * light.r +
                  keyRadiance * (direct + light.b * light.b);
```

## Optional colored local lighting

`local.py` reads the selected day layout and computes diffuse illumination from the original point, spot and rectangular lights. It projects the mesh emission textures onto their surfaces, combines nearby samples into oriented luminous disks, and subdivides large strip emitters. It integrates area shadows directly into a temporary atlas. A second cosine-weighted ray pass gathers the reflected radiance from that atlas using RGB diffuse maps. Six glass panes are transparent in this pass so light can escape the windows.

The matching `local.webp` is lossless RGB8 with no alpha. Use the same coordinates and texture settings as the day atlas. `local-info.json` records light and sample counts, the encoding and any clipped values. The decoded value already includes incident cosine, occlusion and Lambertian division by π. Multiply once by the receiver's linear diffuse albedo. When the runtime also evaluates these lights, use its specular term alone to avoid doubling diffuse illumination.

```glsl
vec3 encoded = textureLod(localMap, bias + scale * uv1, 0.0).rgb;
vec3 localDiffuse = diffuseAlbedo * (exp2(encoded * 14.0) - 1.0) / 32.0;
```

Omit `--lights` to use only the original lights and the authored luminous materials. The supplied `lights.json` adds 17 creative lighting accents. Edit the array to experiment, then rerun the local command. The direct-only preview skips the second ray pass.

```sh
python3 local.py --atlas draft --output draft --lights lights.json \
  --area-samples 16 --patch-samples 4 --direct-only
```

| JSON key | Meaning |
| --- | --- |
| `originalGain` | Multiplier of the original candelas, default 325. Original rectangular lights also use a 0.70 multiplier. The scene color conversion is (channel / 255)². |
| `emissiveGain` | Multiplier of original emission maps and glowing strips, default 37. The red flicker uses its positive time-average. |
| `lights[].p` | World-space position in metres, Y up. |
| `lights[].color` and `power` | Linear RGB and scalar luminous intensity. A zero power entry is ignored. |
| `lights[].range` and `radius` | Finite support and optional emitter radius, in metres. The distance law is (1 − (distance/range)⁴)² / (0.18 + distance²) within range. |
| `lights[].direction` | Emission axis. Omit for an omnidirectional lamp. |
| `lights[].inner` and `outer` | Spot cone half-angles in degrees. |
| `lights[].width`, `height` and optional `up` | With a direction these describe a rectangular emitter in metres. |

## Assumptions and limits

The offline helper traces original level triangles at their individual transforms, compensates for mirrored scales, and uses the exported secondary UVs. Packing favors the two authored cameras and the street. The importer validates transformed geometry against each actor's bounds. A conservative edge raster extends the nearest chart by up to one bilinear footprint. If source UVs coincide, the first interior triangle wins and the overlap count appears in the metadata.

The day pass treats all exported geometry except the sky as opaque. Both bakes use 128² diffuse reflectance maps and omit specular transport, decals and secondary sky bounces. The isolated local pass includes emissive material lighting and approximates small luminous details with spatial patches. Neither bake follows a moving caster.
