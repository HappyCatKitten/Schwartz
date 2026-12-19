# Lower Sector level export for Schwartz

[Michael Altuna’s Lower Sector](https://michaelaltuna.com/lowersector) is a modular city environment created in 2024. The artist releases the kit under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The archive’s `README-License.txt` gives the same attribution and directs users to the `MA_Mod03` map.

This source recipe uses a locally installed Unreal Editor offline. It includes scripts and a temporary project configuration. The editor, engine source, game content and compiled dependencies must be obtained separately. The CC0 dedication above applies to the artist’s kit.

## Obtain the source

Open the artist’s [public download folder](https://drive.google.com/drive/folders/1XVWHz8tEUWJI6DQ_ROUi8vrBQo3XsEBe?usp=sharing) and download the individual file `LowerSector.zip`. The tested file contains 501,655,150 bytes. Its SHA-256 is `09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb`. The staging script checks both values before extracting any packages. Downloading an entire Drive folder creates a different archive.

The map inside is `LS_Mod/MA_Mod03.umap`, with SHA-256 `9191a4b18a4d5ddc352f001470a6fbd3e6617a5fceed52c6a1611c442ff0e673`. Its Unreal package path is `/Game/LS_Mod/MA_Mod03`.

## Export on Linux

The artist lists Unreal 5.4.4 or newer for the project. This extraction uses Unreal Editor 5.9 on Linux with PythonScriptPlugin, EditorScriptingUtilities, GLTFExporter and GeometryScripting. It also needs Bash and Python 3.10 or later. A clean run used about 326 MiB of working disk space in addition to the download and the installed editor. Allow extra space for editor-version differences.

From a clean copy of this folder, run

```bash
export UE_EDITOR=/path/to/UE_5.9/Engine/Binaries/Linux/UnrealEditor-Cmd
bash export.sh /path/to/LowerSector.zip
```

The two commandlets run sequentially with NullRHI, four cores, a memory-only derived-data cache and isolated project, home and temporary directories. The scripts do not edit the installed engine. The staging step reads the archive’s `LS_Mod` tree and extracts the 268 Unreal assets and two maps under `ue/Content`. It omits the loose source images and FBXs. Use a new folder for another full run so that an existing project is never overwritten.

If a commandlet failed after staging, inspect `qa/Scene.log` and `qa/Cameras.log`. To rerun the individual steps in this directory, retain the same `UE_EDITOR` environment variable and use

```bash
bash run.sh Scene
bash run.sh Cameras
python3 validate.py lab
```

## Outputs

| Path | Contents |
| --- | --- |
| `lab/scene.json` | 1,431 original actors, 93 mesh records, 55 material records, transforms, bounds, lights, material slots and 51 decal projectors |
| `lab/cameras.json` | Both original CineCameraActor lens settings, post-processing parameters and the four empty hose component descriptors |
| `lab/glb/*.glb` | 90 distinct Lower Sector meshes, 58,926 unique triangles, positions, normals, tangents, texture coordinates and lightmap coordinates |
| `lab/decals/*.tga` | 13 exported texture assets from the kit’s decal folder |

World positions are Unreal centimeters with Z up. Quaternions are ordered x, y, z, w. glTF vertex positions are Y-up meters. The level has 1,353 static mesh actors. Four hose actors have no assigned static mesh in the original map. The scene records also reference the built-in floor, cube and sky sphere by name. Their geometry and textures are excluded. The Schwartz cooker creates boxes for the floor and 19 cubes, and uses its own sky.

The GLBs preserve surface geometry. Source textures, UE shader behavior and lighting are handled separately. Keep the downloaded ZIP for the material cooker, which reads its original images. The 13 TGAs include auxiliary textures and are sufficient to rebuild the 12 packed decal layers.

## Connect the other tools

Use this folder as the source root. The independent material recipe should produce `materials/index.json` and its images alongside `lab`. The optional static lighting recipe accepts the exported `lab` and that `materials` directory. Put its generated atlas files under `bake`. The Schwartz scene cooker then accepts this root and a destination directory.

```bash
python3 /path/to/Schwartz/examples/lower-sector/cook.py . cooked
```

This last command uses the Schwartz cooker’s own Python dependencies. The reference export reproduced all 1,348 cooked scene instances, 312,566 placed triangles and 51 decal projectors. For regression checks, run `python3 compare.py lab /path/to/other/lab`. The comparison ignores transient editor memory addresses in text and binary alignment gaps between glTF buffer views. It checks every geometry buffer view and all decal files.
