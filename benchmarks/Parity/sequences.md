# Packaged camera replay

[Camera generator](route.py) · [Browser replay and lamp control](route.md) · [Sequence recipe](level-sequences.json) · [UE frame counters](ue_csv.md)

The two 20-second routes share one camera generator. Each starts at an authored camera from the original MA_Mod03 map. The street route is for development. The second route checks another neighbourhood and turn. The routes exercise occlusion, light switching, a cut and a fast return. The lamp, path, cut points and camera scripts belong to this **benchmark fixture**. No coordinates from this map enter a renderer.

## Recreate the local test

Use the trusted project, compatible installed editor and separate working directory from [the Linux packaging recipe](ue_cook.md). The following commands assume Bash. Use a fresh staging directory. Set `LOWER_WORKSPACE` to the private Lower Sector work area, `ENGINE` to the local Engine directory and `WORK` to a new scratch path on that filesystem. Only the local tools need the editor.

```sh
P=benchmarks/Parity
export UE_EDITOR="$ENGINE/Binaries/Linux/UnrealEditor-Cmd"
python3 "$P/ue_cook.py" prepare --engine "$ENGINE" --work "$WORK" --source "$LOWER_WORKSPACE/ue"
python3 "$P/make_sequences.py" "$LOWER_WORKSPACE/ue" \
    --out "$WORK/SectorRef/Content/Parity" > "$WORK/sequences.json"
python3 "$P/ue_cook.py" cook --engine "$ENGINE" --work "$WORK" --routes
python3 "$P/ue_cook.py" stage --engine "$ENGINE" --work "$WORK" --routes
python3 "$P/play_sequence.py" --work "$WORK" --route street --mode probe --label calibration
```

If the base cook already exists, skip the prepare step and use `cook --routes --iterate` to reuse it. Keep the newly staged copy separate from the original stage. Each route is a new level copy with its own sequence. The generator checks the original map digest, explicitly loads each duplicate before adding actors and rejects a missing sequence reference before handing the map to the cook. The staged game uses the installed Linux Development runtime, without an editor. The original source project is read only.

## Time and axes

The browser camera has a position in metres, Y up, a yaw and pitch in radians and a vertical angle of view. The conversion maps (x, y, z) to 100 × (x, z, y) cm and subtracts 90° from yaw. A 56.575756° vertical lens gives 87.467567° horizontally at 16∶9. The two cuts use separate camera actors with explicit integer samples. An animated point light in each map uses 0.055 cd, 3.85 m range and a cyan tint. The two light attenuation functions differ, so equal positions and intensities do not guarantee equal irradiance.

The sequence holds its first view for 90 ticks. On the tested build, the CSV command dispatched at index 91 sees the camera cache at sequence frame 90, exactly 1.5 simulated seconds. Confirm the offset with the short probe each time the engine or startup path changes. The first moving sample should match route frame 1. The log prefix wraps at 1,000. Match the CSV event and world timestamp instead. The verification pass samples 48 camera poses, including the first and last frame and both sides of each cut. The runtime has a fixed simulation step of 1/60 s. It can take longer or shorter than real time to draw those 1,200 frames.

```sh
for route in street bridge
do
    python3 "$P/play_sequence.py" --work "$WORK" --route "$route" \
        --mode verify --shift 1 --label "$route-verify" --shots 0 510 719 720
    python3 "$P/play_sequence.py" --work "$WORK" --route "$route" \
        --mode timed --label "$route-timed"
done
```

Use a new label for each launch. By default these runs stream textures and start as a spectator to keep the default player out of the image. Use `--resident` for the separate resident-texture test. The browser uses its own texture policy. The timed mode omits log probes, stills and camera reads. For camera alignment use the verification run. For GPU and CPU durations use the [CSV reader](ue_csv.md) on the timed run only. The reported intervals exclude the opening hold and tail. The CSV profiler records queue-dependent results, and simulation rate alone cannot measure throughput.

## What is compared

The browser instrumentation observes the actual WebGPU uniform and the engine's unjittered matrix. The Unreal probe observes camera position, angles and lens from the running game. The validation tool reconstructs a projection from that state. It cannot observe the exact matrix after jitter or read an Unreal GPU constant buffer. The map can retain its original material logic and post-processing while the browser reconstructs only supported material properties. Use the [surface diagnostics](buffers.md) and [still-frame analysis](still-errors.md) to separate these issues.
