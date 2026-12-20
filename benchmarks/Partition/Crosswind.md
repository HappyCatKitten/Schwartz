# Crosswind flight measurements

[Streaming guide and reproduction commands](../../docs/city_stream.md) · [Measured data and file hashes](crosswind.json) · [Browser test](../../tests/city_stream.mjs)

Crosswind uses deterministic generated assets for a streaming test. Its 128 × 128 blocks span 12.8 × 12.8 km. The map contains 1,048,576 placements, 325 detail meshes, 320 texture layers at 64 pixels per side, 14 low-detail templates and 196,608 proxy placements. A large share of the placements are the same parked vehicle models. Counts refer to the full map. Each frame draws a subset.

## Continuous flight

A local HTTP server served exact ranges from a 21,776,016-byte archive. The test flew 12 km in 1,800 updates at 1920 × 1080 on WebGPU. The initial view was allowed to settle. The measurements include the data needed to open the archive. The flight runner rejects requests for the full file.

| Measurement | Recorded value |
| --- | ---: |
| Bytes received in 833 range reads | 8,218,836 |
| Requested detail ready, summed over frames | 97.79% |
| Frames with zero detailed cells | 0 |
| Omitted proxy placements | 0 |
| Transfer errors | 0 |
| Hits on verified compressed pages | 2,460 |
| Peak staging reservation | 704,792 bytes |
| Peak Wasm linear memory | 18,087,936 bytes |
| Median / p95 synchronous streaming time | 0.4 / 3.7 ms |
| Median / p95 host draw submission | 1.5 / 4.6 ms |

The test reserved up to 24 cells, 128 meshes, 96 texture layers, 2,048 detail placements and 9,600 proxies. Geometry, texture and encoded page budgets were 8 MiB each, with 2 MiB staging and 12 pending transfers. The interactive viewer has more generous defaults.

Readiness is the sum of resident cell counts divided by the sum of selected cell counts. It excludes candidates that exceed budgets. It does not measure pixel coverage. The streaming timer surrounds the synchronous update. GPU execution, deferred decoding and network waits are outside this timer. Wasm memory excludes JS allocations, browser memory and GPU resources. Results characterize this local test and machine. A city with distinct buildings, dense materials and higher-resolution textures will require separate measurements.

## Camera jumps, eviction and recovery

Both native WebGPU and software WebGL 2 produced the following results on the same archive.

| Checkpoint | Bytes read from source so far | Ready cells |
| --- | ---: | ---: |
| Header and directory, two reads | 2,424,126 | 0 / 18 |
| First detailed view | 3,596,885 | 18 / 18 |
| Three additional viewpoints | 5,540,128 | 16 / 16 |
| Return to start | 5,540,128 | 18 / 18 |

The return used 123 more cached pages and zero new source bytes. The browser then fetched a separate full copy for corrupt-page and cancellation tests. Those bytes are excluded from the table. The runner checks that a failed mount preserves the active scene, a damaged page retries, and late responses cannot alter the replacement scene.

With a four-cell limit, a 50,000-byte cache and smaller geometry and texture budgets, each backend completed three circuits of 12 camera jumps. At all three checkpoints, Wasm linear memory was 29,556,736 bytes. This check also exercises remounts and fault handling, so its memory profile differs from continuous flight.

## File offsets above 4 GiB

The [wide archive fixture](../../tests/city_wide.mjs) adds descriptors for repeated, unused texture pages ahead of the actual payload. It rebuilds the directory and checksums, then maps reads back to the original archive. The server rejects attempts to download the whole file, read an unused page or wrap a file address into the first 4 GiB. Every requested detail page and the directory are beyond 6 GiB. This checks addressing independently of storage throughput.

WebGPU issued 264 ranges and WebGL 2 issued 266. Both read 5,842,381 bytes from the virtual 6,464,593,909-byte archive. Both finished the four views and return with 18 of 18 selected cells ready and zero faults. The backing archive is still 21,776,016 bytes on disk.

Running the 1,800-frame 1080p WebGPU flight with both `--flight` and `--wide` read 8,521,089 bytes in 835 ranges. It again reached 97.79% summed readiness, with zero empty detail sets, omitted proxies or transfer faults. Peak Wasm memory increased to 22,413,312 bytes with the larger index.
