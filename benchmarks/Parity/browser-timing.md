# Lower Sector browser measurements

[Inspect the two traces](https://happycatkitten.github.io/Schwartz/extras/quality.html#performance/street) · [Reproduction commands](cadence.md) · [GPU passes and packaged game results](profiles.md)

Each run used a fresh headless Chromium 155.0.8059.40 process with native WebGPU on AMD RDNA 2. Both 1920 × 1080 routes used Full quality, TAA, 32 warm-up frames and 1,200 measured frames with fixed simulation steps. The camera, lamp, scene build and route hashes matched the corresponding serialized run settings. The warm-up and final probe hashes matched across timing modes for each route. No timed frame used pixel readback.

## Detached canvas throughput

| Route | Draws/s | Wall ms/draw | p95 batch mean ms/draw | Median submit ms |
| --- | ---: | ---: | ---: | ---: |
| Street | 32.25 | 31.01 | 33.60 | 0.52 |
| Bridge | 31.44 | 31.81 | 37.34 | 0.60 |

This test issued batches of eight draws and drained the queue 150 times. Each batch contributed one average to the p95. The test excluded presentation.

## Attached canvas callback cadence

| Route | Callbacks/s | Median gap ms | p95 gap ms | p99 gap ms | Worst gap ms | Gaps >50 ms | Median submit ms | Median completion ms | p95 completion ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Street | 31.59 | 16.86 | 74.80 | 92.94 | 130.70 | 370 | 1.12 | 153.08 | 210.97 |
| Bridge | 31.51 | 16.84 | 70.45 | 92.21 | 104.07 | 378 | 1.11 | 149.78 | 207.14 |

Each animation callback drew one frame. Gaps describe JavaScript callback execution. Submit time includes per-frame engine work and browser calls. Completion includes queue backlog and the time until JavaScript received the completion notification. Neither test measures physical display refreshes or isolates GPU execution.

## Shared host conditions

| Raw data in run order | Min available GiB | CPU stall % | I/O stall % | Memory stall % | Pages swapped in | Pages swapped out |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [bridge-raf.json](bridge-raf.json) | 6.60 | 0.60 | 1.30 | 0.07 | 24210 | 0 |
| [bridge-queued.json](bridge-queued.json) | 6.19 | 1.67 | 2.09 | 1.05 | 4157 | 25406 |
| [street-raf.json](street-raf.json) | 6.54 | 1.18 | 2.24 | 0.16 | 14096 | 0 |
| [street-queued.json](street-queued.json) | 8.84 | 2.77 | 15.09 | 1.15 | 136 | 0 |

The [host samples](browser-host.json) include unrelated processes. The pressure percentages are peak sampled Linux ten-second averages for time when some work was stalled. Memory availability was sampled every 250 ms, other counters about every three seconds. These are individual runs on a shared host. The table excludes an earlier unguarded Street queue trial (29.21 draws/s) and two interrupted runs, one per route. Each included run started with more than 5 GiB available. The process monitor stopped trials when availability dropped below 2.45 GiB. The differences between these modes cannot establish which engine is faster.
