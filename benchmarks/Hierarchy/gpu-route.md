# GPU visibility on a moving route

On a WebGPU AMD RDNA 2 adapter, **all 2,564 frames that used virtual geometry matched the reference** in depth and all four solid colour attachments. This covers the Compact and Full profiles of Smuggler’s Cove, each with normal streaming and a cache restricted to the six root meshes. The [recorded results](gpu-route.json) include the budgets, per-shot counts and SHA-256 digests of the final RGBA captures.

## Cove route

Each run sampled the 32-second tour at 30 poses per second and 960 × 540. The test added a 33-frame pan with an immediate reversal and eight teleports. Four jumps kept history and four explicitly reset it. No preparatory draw ran between the jump and the check.

Each run had 1,001 frames. Shots two through six and the 41 added poses exercised virtual geometry. Shots one, seven and eight used only conventional geometry, so their 360 frames per run are excluded from the visibility comparison.

| Profile and budget | Virtual frames | Selected page draws | Depth rejections | Peak pages | Peak mesh bytes | Detail requests | Compressed detail bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full, six roots | 641 | 2,289 | 0 | 6 | 1,881,504 | 0 | 0 |
| Full, 0.5 px | 641 | 26,749 | 856 | 174 | 35,223,576 | 168 | 10,871,445 |
| Compact, six roots | 641 | 1,803 | 0 | 6 | 1,881,504 | 0 | 0 |
| Compact, 2 px | 641 | 16,716 | 786 | 124 | 28,210,812 | 118 | 8,483,381 |

Draw and rejection counts include repeated instances across frames. Transfers cover compressed detail chunks requested during the run, excluding the initial roots. Arrival order can change the number of submitted pages while the camera moves.

The [probe](../../tests/showcase/cove_route_probe.mjs) renders both paths in the same frame encoder. With six roots it submits every admitted root to hardware clipping, ignoring page frustum and depth decisions. With streaming it evaluates the same admitted level of detail using scalar compaction before depth rejection. All 32 teleports drew a valid root on the first frame. Across the four runs the probe checked 1,329,177,600 pixel positions in five attachments, with zero differences.

Jetty and Lagoon captures at five and 21 seconds use the six-root cap, equal camera times and eight draws each. Before uses scalar assembly without depth rejection. After enables grouped traversal and current-frame depth. The final RGBA bytes matched at both cameras in both profiles.

## Moving occluder

The Cove shots exercised page culling but did not fully hide an expanded root. A second test used 151 repeated Windward outcrops at 640 × 360. A wall reduced the visible placement count from 151 to 70. Grouped rejection removed 72 entire placements and skipped 329 page depth tests. All 81 hidden placements returned on the next frame when the wall moved away. With two roots in the cache, turning to the reverse viewpoint and back kept all 151 placements visible in both frames.

Both paths shared CPU admission. The streamed comparison also shared the level of detail. These checks isolate GPU visibility and draw ordering. They cannot detect an asset omitted before admission or assess similarity to a source mesh. Extra diagnostic renders and readbacks make this a correctness test. Grouping stays opt-in pending performance measurements on the intended device.

## Reproduce

Use the [six-scan site and module setup](../../docs/gpu_geometry.md#verify-a-full-camera-route). Set `SITE` to the unpacked scene directory and use a local WebGPU-capable browser.

```sh
node tests/showcase/cove_route_unit.mjs
node tests/geometry_residency.mjs --groups --hardware
node tests/showcase/cove_route.mjs --site "$SITE" --hardware --profile full \
    --hz 30 --width 960 --out full.json --save full-frames
node tests/showcase/cove_route.mjs --site "$SITE" --hardware --profile compact \
    --hz 30 --width 960 --out compact.json --save compact-frames
```

The runner writes every pose to the local JSON. The published summary omits those rows and keeps the counters and paired image hashes.
