# Matching the two moving cameras

[Street measurements](street-motion.json) · [Bridge measurements](bridge-motion.json) · [Independent offset probe](motion-probe.json) · [Paths and browser captures](route.md)

The packaged UnrealGame and the Full Schwartz WebGPU player agreed at **48 sampled frames per route**. Each 20 s path contains 1,200 scripted poses at 60 Hz. The tests include both sides of each camera cut and light switch. They check camera registration and event timing. They leave the remaining 1,152 frames per route unmeasured.

| Worst discrepancy | Street | Bridge |
| --- | ---: | ---: |
| Eye position | 0.0095 mm | 0.0052 mm |
| Pitch, yaw or roll | 0.000039° | 0.000040° |
| Horizontal field of view | 0.0000014° | 0.0000014° |
| Equivalent projection at 1 m and 100 m | 0.01872 px | 0.01284 px |
| Additional 27 cm projection test | 0.07043 px | 0.04902 px |
| Route clock | 0.134 ms | 0.134 ms |
| Lamp intensity relative to the script | 0.000001 cd | 0.000003 cd |

## What the logs establish

- **Timing.** A separate short Street run compared nine measured eye positions against candidate launch offsets. CSV event 91 is frame 0, after 90 hold frames. This gave 0.000155 mm RMS error. The next best offset gave 32.07 mm. Both scored runs use the same fixed offset. The tool pairs a runtime CSV command event with a printed property on the same engine tick, then uses the full CSV event number across the wrapping three-digit log counter. It rejects missing and duplicate observations.
- **Lens and output.** Each UE camera cache reports the position, pitch, yaw, roll, perspective FOV, aspect and timestamp. Both configurations use 1920 × 1080. The UE viewport and system resolution agree and UE reports 100% screen percentage with dynamic resolution disabled. The browser reports its post-draw dimensions, float32 pose and unjittered world-to-clip matrix. UE records a horizontal 87.467575° FOV and Schwartz uses a vertical 56.575756° FOV.
- **Cuts and light.** Measured eye positions jump by 17.114 m at Street frame 720 and 13.118 m at Bridge frame 600. That locates each edit. The cache cannot tell us whether every temporal pass discarded its old history. For each run, 13 measured UE lamp intensity values agree with the 0 or 0.055 cd script within 0.00001 cd. Small residuals remain adjacent to the switches. Browser lamp records encode commanded state. The [controlled pixel test](route-lamp.json) separately confirms a visible response in Schwartz.
- **Seeds.** Neither path generator uses randomness. The browser stage header records world seed 0, extracted from the player manifest and verified against content hashes. UE reports the `-FixedSeed` launch option. Neither runtime exposes the live random-stream state here. The concrete UE seed and matching sample patterns remain unverified.
- **Run status.** Both recorded UnrealGame runs reached normal exit. Each emitted three Vulkan unfreed-buffer warnings at shutdown. These observations do not test resource cleanup or rendering performance.

## Matrix comparison

[The checker](motion_check.py) constructs a camera basis directly from the measured UE pitch, yaw and roll. It converts the UE Z-up centimetres to Schwartz Y-up metres, derives focal scale from horizontal FOV and uses the [Schwartz depth convention](../../src/scene.rs) with 0.115 m near and 4,150 m far planes. The resulting column-major `equivalentClip` is reconstructed. The native UE GPU view-projection matrix, its temporal jitter and its depth convention were never read back.

Each measured pose defines nine rays through the screen centre, corners and edge midpoints. The tool projects points at 1 m and 100 m on those rays through the actual unjittered browser matrix. The 27 cm stress check is recorded separately. These are geometric probes, independent of lighting, textures and any image warping. The [static landmark audit](lower-inputs.md) covers the original map vertices.

The sample gate allows 1 mm of eye displacement, 0.001° per orientation axis, 0.0001° horizontal FOV difference, 1 px projected displacement, 0.002 absolute matrix coefficient difference and 0.5 ms clock discrepancy. The clock comparison spans nominal route time, browser simulation time and UE timestamps relative to event 91. A missed cut or lamp edge fails the run. The two clocks advance on fixed steps regardless of rendering throughput.

## Repeat the check

Use Python 3.12 and NumPy. Keep the generated maps, private logs, player and screenshots outside the repository. Follow the [packaging recipe](ue_cook.md) and the [browser replay recipe](route.md). Save the JSON from `make_sequences.py` as `$GENERATED`. Use a fresh run label with `play_sequence.py`. The checker reads stdout logs from the packaged player. It does not launch a renderer.

```sh
P=benchmarks/Parity
RUN=$(mktemp -d)
python3 "$P/play_sequence.py" --work "$WORK" --route street --mode probe --label offset
python3 "$P/motion_check.py" street --probe --generated "$GENERATED" \
  --ue-log "$WORK/logs/offset.stdout" > "$RUN/probe.json"
SHIFT=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["shift"])' "$RUN/probe.json")
for route in street bridge
do
  python3 "$P/play_sequence.py" --work "$WORK" --route "$route" \
    --mode verify --label "$route-verify" --shift "$SHIFT"
  python3 "$P/motion_check.py" "$route" --generated "$GENERATED" --shift "$SHIFT" \
    --ue-log "$WORK/logs/$route-verify.stdout" --site "$SITE/scenes/lower-sector" \
    --replay "$BROWSER_RUN/$route/replay.json" > "$RUN/$route-motion.json"
done
python3 -m unittest discover -s "$P" -p test_motion_check.py
```

Omit `--replay` to check against the committed browser samples from the identical player build. Keep the 48-frame stamp list unchanged. A measured mismatch returns exit code 2 and a report. A malformed or incomplete run raises an error. Re-run the separate offset probe after any launch change.
