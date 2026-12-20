# Import and prepare assets for Schwartz

Run these commands from the repository root with the toolkit environment active. The import tools use NumPy, SciPy and Pillow. Mesh reduction also needs `fast-simplification==0.2.0`. The shipped game needs none of these Python packages.

## Place a model and check the result

```sh
./schwartz new hangar --empty
./schwartz --project hangar import ../examples/agent/orbiter.glb --name orbiter --size 512 --json
./schwartz --project hangar place orbiter --name scout --at 0,0,0
./schwartz --project hangar inspect --focus scout --angles 4
```

Source paths resolve from the project directory. For MCP, keep the source and its dependencies inside the workspace. `import` registers a reusable asset. `place` gives one instance its own transform and actor name. Use distinct names to retain multiple versions.

The [Orbiter example](../../examples/agent/orbiter.glb) faces +Z. It imports as 10 meshes, 10 materials, 4 texture layers and 59,744 triangles. Check `bounds` in the JSON result before moving the actor. Orbiter's lowest vertex sits about 0.49 metres above its origin, so placing it at ground level leaves it hovering. Inspect `warnings` even on a successful import. For a closer look, add `--view normals`, `--view albedo` or `--view wireframe` to the inspection command.

The original [Blender script](../../examples/agent/orbiter.py) generates the drone and its embedded paint texture. Rebuild a copy with `blender --background --factory-startup --python examples/agent/orbiter.py -- hangar/copy.glb`.

## Prepare the source

| Format | Preparation |
| --- | --- |
| GLB, glTF 2.0 | Export static triangles with dense, uncompressed accessors. Use PNG, JPEG or WebP textures. Bake skinning, morphs and vertex colours before exporting if needed. Expand instancing and disable Draco, meshopt and BasisU. |
| OBJ with MTL | Use metres and Y up. Supply UVs and vertex normals for hard edges. Triangulate concave faces first. Keep MTL files and images in the model folder or its subfolders. |
| FBX, .blend | Install Blender 4.5+ on `PATH` or set `BLENDER_BIN` to the executable path. Make linked libraries local and pack images or keep them under the source folder. The converter exports visible geometry through GLB. Bake unsupported node graphs to textures first. |

Only use trusted Blender and FBX files. The converter disables automatic scripts and runs Blender offline, but Blender still opens the input on your machine. The native glTF and OBJ readers reject external references that resolve outside the source directory.

Schwartz uses metres, Y up, degrees for actor rotation and the source pivot. The importer keeps node names, parent indices and local matrices in `assets/<name>/asset.json`. It applies all node transforms to mesh vertices, including winding correction for mirrored nodes. Actors move the entire model. The hierarchy is metadata for static geometry.

The glTF reader retains base colour, tangent-space normals, metalness, roughness, occlusion, emission and alpha masks. Blended transparency becomes an approximate cutout. Packed textures share the first texture's UV mapping and repeat at the edges. Materials with different transforms or UV channels per texture may need rebaking.

## Make a lower-detail copy

```sh
./schwartz --project hangar optimise orbiter --name orbiter-low --ratio .5 --size 256 --json
./schwartz --project hangar move scout --asset orbiter-low
./schwartz --project hangar inspect --focus scout --angles 4 --out checks/low
./schwartz --project hangar move scout --asset orbiter
```

`--ratio` sets the target fraction of triangles to keep, from greater than zero through 1. The default is 0.5. Use 1 for a texture-only reduction. Open borders, UV seams and small parts can limit simplification. On Orbiter the example retained 51,172 triangles, about 86%. Read `lod.actual_ratio` and compare the silhouette and material seams from the same camera. Swapping the asset is explicit. This command creates a separate version without enabling automatic distance switching.

`--size` sets the square texture edge in pixels, from 1 to 4096. Import, library use and material generation default to 512. Optimisation defaults to 256 and never upscales the original. The web build packs layers at the largest edge among placed surfaces. One high-resolution material can therefore increase the memory cost of every layer. The scene limit is 256 layers and 32 Mi pixels per channel group.

## Generate a material from a tileable image

```sh
./schwartz --project hangar material ../assets/a3.webp --name rust --size 256 \
  --roughness .68 --metallic .1 --strength 3 --json
./schwartz --project hangar place box --name plinth --material rust --at 0,.1,0 --scale 3,.2,2
./schwartz --project hangar inspect --focus plinth --view material --angles 2
```

The example uses [Rust Coarse 01](../../docs/assets.md). The generator treats linear image luminance as height. Painted highlights and shadows can create false bumps. Start with an evenly lit texture and reduce `--strength` if the result looks embossed.

- `--roughness` sets the base value from 0 to 1, default 0.55. Local detail adjusts it.
- `--metallic` is uniform from 0 to 1, default 0.
- `--strength` controls surface slopes, cavities and roughness variation from 0 to 128, default 1.

Inspect `materials/rust/normal.png` and `orm.png` for tangent-space normals and RGB occlusion, roughness and metallic values. The renderer consumes the packed lossless WebP files listed in `material.json`. Their RGBA channels store base RGB and occlusion, normal XY and roughness and metallic, then emission RGB and coverage. An actor override replaces all material slots. Run `./schwartz --project hangar move plinth --material -` to restore the previous surface.

## Keep track of origins and permissions

```sh
./schwartz --project hangar library search lantern --json
./schwartz --project hangar library fetch lantern
./schwartz --project hangar library use lantern --name lamp --size 256
```

The [catalogue](library.json) records source links, credits, licence identifiers, sizes and SHA-256 checksums. Fetch verifies the downloaded GLB. Library use carries its credit and licence into `schwartz.json`. A direct import records the source filename and checksum. Keep separate credits and licence files for direct imports and their textures.

For your own self-contained GLB, use `library add my-model my-model.glb --license LicenseRef-Owned --credit "Creator name"`. Use `CC0-1.0` for assets released under CC0. These labels record provenance. Verify permission to use and redistribute all source assets before publishing a game.

Run [the fixture tests](../../tests/toolkit_assets.py) with `python3 tests/toolkit_assets.py -v`. Set `BLENDER_BIN` to include FBX and .blend conversion.
