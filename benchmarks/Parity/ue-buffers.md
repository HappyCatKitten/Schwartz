# Lower Sector material observations

[Spectator captures](ue-buffers-clean.json) · [Player-body check](ue-spectator.json) · [TSR at native resolution](ue-buffers.json) · [Unjittered diagnostics](ue-buffers-static.json) · [Camera audit](lower-inputs.md) · [Packaged runtime](ue_cook.md)

UnrealEditor 5.9.0 ran the original MA_Mod03 map with `-game` in offscreen Vulkan SM6. Two cameras and five material buffers per camera were captured at 1920 × 1080. Each capture used the same frame for all five attachments. This path supplies the debug visualisation materials that the smaller cooked project excludes. Use standalone UnrealGame for the final-image and performance comparisons.

All runs selected High across all 11 quality groups, software Lumen, virtual directional shadows and native internal resolution. Texture streaming was disabled to retain all mip levels for inspection. The first run used TSR. The second explicitly disabled anti-aliasing to isolate subpixel jitter when comparing surfaces. The third run retained unjittered rendering and used a spectator to remove the default player sphere. The terrain, vehicles and camera framing are unchanged. Exposure, sky and final grade can differ across engines. A close match in camera geometry does not establish a match in illumination or tone mapping.

## Capture

Use the trusted project input, local Engine directory and Linux prerequisites from the [cook guide](ue_cook.md), plus FFmpeg, FFprobe, NumPy and SciPy. Set `LOWER` to the directory containing `Content/LS_Mod`. Choose new scratch directories outside both inputs. Supply `--seed` only for a trusted local filesystem cache. Omit it for a cold rebuild. An empty cache can take longer. These commands create three independent captures.

```sh
ulimit -c 0
python3 benchmarks/Parity/ue_buffers.py --engine "$UE_ROOT/Engine" \
    --source "$LOWER" --work "$WORK/diag" > diag.json
python3 benchmarks/Parity/ue_buffers.py --engine "$UE_ROOT/Engine" \
    --source "$LOWER" --work "$WORK/stable" --stable --seed "$WORK/diag/ddc" > stable.json
python3 benchmarks/Parity/ue_buffers.py --engine "$UE_ROOT/Engine" \
    --source "$LOWER" --work "$WORK/clean" --stable --spectator --seed "$WORK/diag/ddc" > clean.json
python3 benchmarks/Parity/ue_spectator.py --original "$WORK/stable" \
    --spectator "$WORK/clean" --media "$WORK/media" > ue-spectator.json
python3 benchmarks/Parity/ue_buffers.py --work "$WORK/stable" --stable --verify > repeat-check.json
python3 -m unittest discover -s benchmarks/Parity -p test_ue_buffers.py
```

The script checks the map digest, creates an isolated project, temporarily links its LS_Mod content folder to the input and launches the editor only with `--engine` and `--source`. It never requests package saves or imports the project's code, configuration or plug-ins. Treat editor input as trusted. Verification compares logged camera poses and FOV against the [reference input report](lower-inputs.json). It requires logged quality settings, exact dimensions, floating-point EXR streams and distinct files for the two cameras. SHA-256 values identify the captured files. Another GPU or sample phase can change individual pixels.

## Player-body control

Passing `/Game/LS_Mod/MA_Mod03?SpectatorOnly=1` starts the same map with a spectator. The log checks require `Pawn = None` and a populated `SpectatorPawn` on a single player controller. The captures use the same two camera actors and settings as the previous unjittered run.

The [depth control](ue-spectator.json) compares all radial depth samples from the original and spectator EXRs. The changed pixels coincide exactly with the original 40 cm radius mask at PlayerStart_0. All 2,892 Street pixels and 305 Bridge pixels changed. No depth samples outside the original player region changed. The [new measurements](lower-comparison-clean.json) retain the original Schwartz captures and thresholds. The optional preview is a 640 × 360 crop of each native Street PNG. Lighting may vary between runs.

## Buffer conventions

Inside each work directory, files live under `SectorRef/Saved/Screenshots/LinuxEditor`. Frame prefix `ScreenShot00000` is Street and `ScreenShot00001` is Bridge. The unsuffixed PNG is the editor diagnostic final image. The suffixes below use the original EXR channels, before any presentation transform.

| EXR suffix | Interpretation |
| --- | --- |
| `_BaseColor` | Linear RGB. Compare with linearised Schwartz base colour. |
| `_WorldNormal` | Decode `normalize(2 × RGB − 1)` in Unreal world XYZ, with Z up. The Schwartz basis changes from X,Y,Z to X,Z,Y. |
| `_Roughness`, `_Metallic` | Scalar in red. Compare without display gamma. |
| `_SceneDepthWorldUnits` | Red stores eye-to-surface distance in metres. Use radial distance from the inverse projection. Forward-axis depth differs increasingly towards the frame edge. |

The supplied runs contain RGBA half-float EXRs. FFmpeg reports `gbrapf16le` in this environment. Native planar readback orders channels G, B, R, A. Reorder them before comparison. Ignore alpha, exclude background and compare like surfaces before interpreting colour differences. Half-float depth loses precision with distance. Final-image errors, shader cost and frame timing require separate checks.
