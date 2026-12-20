# Running the Lower Sector reference on Linux

This is a recipe for a local, loose-file **Development UnrealGame** stage. The cook uses UnrealEditor-Cmd for asset and shader processing. The renderer that opens the cooked map is the standalone Linux game executable. During reference capture there is no editor, editor viewport or custom graphics harness. Keep the staging area private and outside the source repository. The stage depends on the local installation and cook cache. It is not a distributable game package.

## Inputs

- A compatible licensed UE 5.9.0 Linux installation with UnrealEditor-Cmd, ShaderCompileWorker, UnrealGame and its Development receipt. Record the exact changelist. The installed engine executable and stage must be on the same filesystem to avoid copying the runtime.
- The [Lower Sector level](../../examples/showcase/export/lower/README.md) already extracted under `Content/LS_Mod`. The loader checks the published MA_Mod03 map hash. Point `INPUT` at the directory containing `Content`. Only map and asset packages enter the private project. The tool ignores the input configuration, scripts and plugins.
- Linux x86-64, Python 3.11 or later, Vulkan SM6-capable graphics and a graphics session for offscreen rendering. Choose a new empty directory owned by the current user as `WORK`.

## Commands

From the repository root, replace the three local paths.

```bash
ENGINE=/opt/UE_5.9.0/Engine
INPUT=/data/LowerSector
WORK=/data/private/sector-qualification
TOOL=benchmarks/Parity/ue_cook.py
settings=(--engine "$ENGINE" --work "$WORK")
python3 "$TOOL" check "${settings[@]}" --source "$INPUT"
python3 "$TOOL" prepare "${settings[@]}" --source "$INPUT"
python3 "$TOOL" cook "${settings[@]}" --cores 4
python3 "$TOOL" stage "${settings[@]}"
python3 "$TOOL" smoke "${settings[@]}" --camera CineCameraActor_1 --timeout 180
python3 "$TOOL" smoke "${settings[@]}" --camera CineCameraActor_0 --timeout 180 --label bridge-hi
```

The [cook commandlet](https://dev.epicgames.com/documentation/en-us/unreal-engine/cooking-content-in-unreal-engine) follows hard and soft dependencies for one Linux map. It writes loose cooked files and a shared shader archive. It selects only Vulkan SM6 and retains versioned packages. The [staging operation](https://dev.epicgames.com/documentation/en-us/unreal-engine/packaging-your-project) builds a local overlay of cached cooked files and the Development target's declared installed runtime dependencies. The executable is a hard link. No build products need to be distributed with the benchmark scripts.

The script redirects the child home, temporary path, user caches and derived data into `WORK`. The default four-core limit requests a bounded number of shader workers. The engine can choose the final worker count, which is recorded in its log. The file-based private derived data store avoids a resident Zen service. UE 5.9 warns that this store is deprecated.

## Reproducing the image

After the first successful reference run, the files are under `WORK/logs` and `WORK/stage/SectorRef/Saved/Screenshots`. Inspect the saved command line, actual device, shading path, quality levels, camera and the image itself. The first smoke requests High, software Lumen, virtual shadows, TSR at 100% input, no dynamic resolution and no texture streaming. Use `--stream` for normal streaming. A steady screenshot is not an end-to-end frame-time benchmark.

A project-level Nanite switch only permits eligible meshes. Verify mesh eligibility separately. Renderer overrides, hardware capability and map volumes can also change the effective result. Treat discrepancies as explicit benchmark exceptions.

For a scripted route pass `--exec-file path/to/local-commands.txt`. Give only trusted local commands, one per line, including a final deferred quit. This replaces the smoke console sequence including its quality queries. File paths and argument arrays remain local. The optional `--fps 60` fixes the simulation step. Measure real presentation cadence and GPU times separately. Keep every comparison's original settings and unedited reference frame.


## Validation on 20 December 2026

The UE 5.9.0 installation at changelist 61469031 completed 798 out of 798 packages for one Linux target. The clean map cook took 159.4 seconds in this run and emitted one file-cache deprecation warning. The cooked output occupied about 780 MiB, including metadata. Plan for additional working space for the original content copy, generated shaders and the cache.

A Development UnrealGame on AMD Radeon Graphics with RADV Rembrandt rendered both 1920 × 1080 camera views. The runtime returned High (2) for the eleven quality controls, 100 for screen percentage, 4 for anti-aliasing, 1 for both the GI and reflection methods and virtual shadows, and 0 for hardware rays, VSync, frame cap and texture streaming. These are configuration observations. They do not prove which assets actually used Nanite or measure frame time.

The first Street run printed two Enhanced Input errors on startup. Explicit player input classes in the private stage fixed them on the subsequent Bridge and repeated Street runs. Both published views use the corrected configuration. The additional texture-streaming test reached simulation time 1.55 seconds at zero-based frame 92 with the optional fixed 60 Hz simulation setting. Keep that run separate from the matched non-streaming pair.

Run the fixture tests with `python3 benchmarks/Parity/test_ue_cook.py`. They cover map changes, linked content, pre-existing destinations, absence of cooked content and separation of source files from the runtime.
