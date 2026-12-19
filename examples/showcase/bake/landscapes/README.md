# Static terrain lighting for Poly Haven environments

This offline baker reads the exported [Namaqualand and Smugglers Cove](https://polyhaven.com/collections) scenes and their cooked material maps. Each distinct mesh has its own ray-tracing subscene. The instance hierarchy preserves the authored transforms, including nonuniform and mirrored scales. At runtime the game only needs a data texture for each surface and optional placement coefficients.

## One-command recipe

On a little-endian Linux host install a C++17 compiler with OpenMP and Embree 4 development files. The reference bake used GCC 15.2, Embree 4.3.3 and Python 3.12. The Python dependencies are pinned in `requirements.txt`. From this folder, with your virtual environment active, run

```sh
python3 -m pip install -r requirements.txt
BAKE_NATIVE=1 bash bake.sh ../lab ../materials ./generated 5
```

`build.sh` compiles the helper programs and runs the synthetic tests. `bake.sh` includes the build and tests, then bakes the supplied level. Its arguments are the exported level directory, cooked material directory, output directory and optional thread count. Paths are relative to the calling directory. These scripts do not install packages or download scene data.

Set `EMBREE_ROOT` to an installation prefix if the headers and libraries are outside the compiler search paths. For separate paths, set `EMBREE_INCLUDE_DIR` to the parent of `embree4/` and `EMBREE_LIBRARY_DIR` to the directory containing the library. `PYTHON` and `CXX` select alternative interpreters and compilers. `BAKE_NATIVE=1` enables the reference build's CPU-specific optimizations. Omit it for a generic binary. Inputs, sequence seeds and sample counts are deterministic. Different CPU instruction sets and library builds can cause small floating-point or encoded-byte differences.

See [source and dependency notices](LICENSES.md) for asset provenance and upstream licensing.

## Inputs and outputs

Use a separate output directory per level. Each export needs `scene.json`, `instances.bin`, `terrain/terrain.json`, the heightfield and painted layer files. The material directory needs `index.json`, A and B maps for reflectance, and C maps for the masked layers. The cooker detects the landscape from its exported metadata.

| Scene | Geometry and terrain inputs | Output textures |
| --- | --- | --- |
| Namaqualand | `lod_report.json`, `lod/`, `terrain/edit_0.r16` and four `edit_0_*.r8` fields | `atlas.webp` at 3072 × 3840 |
| Smugglers Cove | `glb/`, `dense/`, `terrain/merged.r16` and five `merged_*.r8` fields | `atlas.webp` and `water.webp` at 4096 × 4096 |

`atlas-info.json` and `water-info.json` record the exact original sun direction, azimuth measured from +X toward +Z, elevation, UV mapping, sampling budget and placement counts. The default uses 256 hemisphere paths and 128 area-sun samples per ground texel, plus 64 sky rays per sampled point on each mesh. The directional light sets the world-space direction toward the sun. The export omits the solar radius so the baker assumes 0.27 degrees.

For direct CLI use, compile with `bash build.sh` first. The following commands build a quick preview, an alternate lighting pass and a tide-only map.

```sh
python3 terrain_bake.py --source ../lab --materials ../materials --width 512 \
  --samples 16 --sun-samples 12 --probe-rays 16 --output draft
python3 terrain_bake.py --source ../lab --materials ../materials \
  --sun -0.75 0.50 -0.4 --sun-radius 0.5 --output afternoon
python3 terrain_bake.py --source ../lab --materials ../materials \
  --surface water --output tide
```

The tide-only option requires Cove. `--surface ground` skips the tide pass. The terrain step also writes placement coefficients.

## Texture coordinates and light channels

Load the WebP files as lossless RGBA8 data with straight alpha, no vertical flip and no color conversion. Use clamp-to-edge and linear filtering. The image edges correspond to the world bounds, so do not add another half texel. The water and ground atlases use the same coordinates.

| Scene | Origin XZ (m) | Extent XZ (m) | Terrain samples and spacing |
| --- | --- | --- | --- |
| Namaqualand | −63, −94.5 | 126, 157.5 | 505 × 631 at 0.25 m |
| Smugglers Cove | −508, −508 | 1016, 1016 | 1017 × 1017 at 1 m |

For both landscapes, Y equals `1 + (height16 - 32768) * step / 128` metres. Cell diagonals run from minimum X and Z to maximum X and Z. The tracer uses the same piecewise planar height for its ground triangles and jittered direct shadow samples.

```glsl
vec2 uv = (worldPos.xz - originXZ) / extentXZ;
vec4 light = texture(terrainLight, uv);
float direct = light.g * max(dot(normal, sunToward), 0.0);
vec3 irradiance = skyRadiance * light.r +
                  keyRadiance * (direct + light.b * light.b);
```

| Channel | Quantity |
| --- | --- |
| Red | Cosine-weighted sky visibility over the upper hemisphere. A fully exposed horizontal surface receives 1. |
| Green | Direct solar visibility through the landscape and alpha-tested geometry. Apply the normal cosine at runtime. |
| Blue | Square root of directional irradiance from one diffuse bounce, weighted by linear material luminance. Square the sample before adding it. |
| Alpha | Local visibility with smooth falloff over two metres and minimum byte 1. |

When the ambient function already accounts for surface orientation, divide red by `max(0.1, 0.5 + 0.5 * terrainNormal.y)` and clamp the ratio before attenuating ambient. Use the smooth terrain normal for this correction.

## Placement coefficients

`sky.f32` and `sun.f32` each hold one little-endian float32 in [0,1] per placement. First come visible static mesh actors in scene order after excluding non-art geometry. Transforms from `instances.bin` follow in original byte order. Preserve this order before batching or spatial sorting.

| Scene | Static | Instanced | Total |
| --- | ---: | ---: | ---: |
| Namaqualand | 1,025 | 33,689 | 34,714 |
| Smugglers Cove | 164 | 463 | 627 |

The estimator samples triangle surfaces by area, rejects points underground or in cutout holes, and compensates for nonuniform scaling. `sky.f32` measures the unobstructed fraction of eligible upper-sky rays at these points. `sun.f32` measures solar visibility averaged over sun-facing surface samples. The highest vertex provides a fallback when a mostly buried or masked mesh yields no useful samples. Both include self-occlusion, which can be strong in shrubs. These are coarse per-instance estimates. Use them as lighting modulation with a reasonable fill or ambient floor. A runtime shadow pass can supply finer detail.

## Geometry and limitations

Namaqualand uses LOD 1 on rocks and LOD 2 on foliage, falling back to the last usable non-impostor level where necessary. Pass `--detail -1` for one finer level or `--detail 1` for one coarser level. A single authored cliff (`StaticMeshActor_256`) has a zero scale on one axis. The bake retains that placement with a 0.001 scale on that axis so the transform stays invertible.

Cove uses the exported mesh sections and higher-detail shrubs in `dense/`. Pass `--detail 1` to skip the dense variants. The ocean plane is a receiver at the original waterline, about 0.456 m above zero. It never occludes the ground. The separate tide map records visibility at this height before wave displacement. Areas covered by more than 0.5 m of dry terrain are skipped in the tide pass. To conserve work offshore, depths below −4 m use up to 48 hemisphere and 32 solar samples, except within 8 m of geometry and projected shadow bounds. Mask the water lookup outside the level bounds to avoid stretching edge texels over open sea.

The tracer uses bilinear C-channel alpha cutouts for intersections and shadow rays. Ground reflectance uses the painted layer weights and base texture frequencies. The indirect estimate omits runtime variation noise, detailed normal maps, transmission, water refraction and specular transport. The static bake does not follow wind or moving objects. Rebuild when changing the sun direction, landscape or placements.
