# Native world streaming in Meridian

The opening frame after 12 updates matched across three delivery paths, with **four of 575 cells resident**. The player read 316,528 of 5,127,208 partition bytes, or 6.17%. The separate 3,980,956-byte level holds the 56 shared meshes and is included in each player. Both builds ship the whole city. The external option lets the player open individual portions of it from disk.

## Reproduce

Run from the [engine directory](../../Cargo.toml). Use Python 3.11 or later and stable Rust. The image tests also need Linux with EGL, OpenGL, X11 and WebP libraries. Choose a new destination directory. The script leaves the cooked assets, raw updates, captures, player logs and JSON there.

```sh
python3 benchmarks/Partition/native.py benchmarks/Partition/trial-full
python3 benchmarks/Partition/native.py benchmarks/Partition/trial-cpu --cpu-only
```

The second command skips graphics and runs just the residency and CPU tests. All assets come from the [Meridian generator](../../examples/meridian.rs). See [the recorded JSON](native.json) for input hashes, module names, hardware, driver, compiler, per-round statistics and capture hashes. The figures are one Linux run on an AMD Ryzen 7 PRO 6850U with integrated Radeon graphics. Changed compiler versions, drivers and engine revisions can change the results.

## Delivery and pixels

The [runner](native.py) packages two release players. Each captures 960 × 540 RGB pixels after 12 offscreen frames at quality 2. A third pass replaces the embedded scene and partition with the same files using `--level` and `--partition`. All 1,555,200 RGB bytes and the corresponding counters matched on this driver.

| Build | Executable bytes | External pack bytes | Total bytes |
| --- | ---: | ---: | ---: |
| Embedded | 10,136,792 | 0 | 10,136,792 |
| External file | 5,010,728 | 5,127,208 | 10,137,936 |

The default camera saw 359 active detail actors and 870 active proxies before frustum culling. The frame drew 321,166 primary triangles. Its four detail cells occupied 48,824 decoded actor bytes. This figure excludes the directory, spatial index, flattened views, base meshes, graphics allocations and other engine memory.

The budget check sets `--cell-near 160 --cell-far 320 --cell-limit 2 --cell-requests 1`. Two cells loaded, eight close cells retained their proxies and the frame drew 129,660 primary triangles. A separate control replaces the scene with `--level` alone. The attached partition disappears and this base scene has no visible actor triangles. Both controls changed the captured image.

## Moving through the city

The [Rust probe](native.rs) measures `Stream::update` on a continuous 2,642 m return trip, moving 5.16 m per update along the z axis. It starts at (0, 8, 48), turns at (0, 8, −1273) and returns to the harbour. Each pass begins with a fresh mount and includes the initial detail fill. Four rounds alternate file and memory order. The runner compares every step’s residency, active counts, reads and evictions across all eight passes.

Each 513-update pass made 202 requests and evicted 189 cells. It consumed 2,011,816 logical bytes including the 286,372-byte directory and any repeated ranges on the return trip. Peak residency was 21 cells, 2,160 active details and 293,760 decoded detail bytes. The busiest update admitted four cells. No update exceeded its budget or reported a fault.

| Backing store | Updates | Median µs | p95 µs | Median with reads µs | p95 with reads µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| File | 2,052 | 45.86 | 125.81 | 116.08 | 146.83 |
| In memory | 2,052 | 45.39 | 120.46 | 111.86 | 136.37 |

There were 384 updates with reads per profile. Times include selection, synchronous range reads, decoding, eviction and publication of actor slices. They exclude opening the file, allocating the initial pack, constructing the directory, drawing, physics and CSV logging. The memory profile holds the complete source in a byte vector. The file profile benefits from the operating system’s warm cache. These are CPU measurements of the streaming subsystem. They cannot predict network latency, cold disk performance or game frame rate.

`updates.csv` contains the raw measurements. For the `tour` rows, `round` identifies the stop and `frame` counts updates to settle. The [world streaming guide](../../docs/partition.md) shows the four results. For `file` and `memory` rows, `round` identifies the pass pair and `frame` ranges from 0 to 512. The runner pools samples for each profile and reports the median and nearest-rank p95. The timing interval surrounds only the Rust update call.
