# Transient storage and history

[Inspect the glass and camera-cut comparison](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/pool-glass) or read the [recorded runs and per-pass memory](lifetimes.json).

Each test created independent WebGPU devices with and without the graph on the same AMD RDNA 2 adapter. The test reads the outputs back before display and checks for exact agreement. The four modes compared **550,699,204 bytes in 112 frames**, including pinned resources, glass, resets and lighting. The 128 CPU combinations also cover allocation, lifetime overlap, late reads, disposal and history preservation.

| Mode | Frames | Bytes compared |
| --- | ---: | ---: |
| Prefix | 7 | 32,604,816 |
| Extended | 41 | 179,109,416 |
| Lean | 6 | 17,252,448 |
| Lightwell | 58 | 321,732,524 |

## Interpreting the memory counters

At 384 × 216 the four-layer glass fixture needed 60,751,472 bytes of nominal target storage before reuse, and 60,046,440 after. The camera-cut frame used 59,382,888 after reuse. These values include inactive, history and fixed-resolution targets. The debug view removed six unused passes. In the prefix fixture the depth pyramid and reflection hierarchy could reuse the same scratch buffer. Those two allocations fell from 160,280 to 131,040 bytes.

The harness intercepts texture and buffer creation and destruction on the GPU device to verify the descriptor totals. The `memory.passes` array shows which bytes are live at each pass. The glass peak was 59,758,144 live bytes. This is below the total allocated storage because consumers finish at different times. Browser WebGPU does not provide physical heap usage here, so `measuredDeviceBytes` is null. The counters exclude driver overhead and GPU resources outside the tracked targets and scratch sets.

## Reproduce

See the [graph API](../../docs/render_graph.md) and [browser test environment](../../tests/showcase/README.md).

```sh
node tests/render_graph_unit.mjs
for mode in prefix extended lean lightwell
do
  SCHWARTZ_GRAPH_EVIDENCE="dist/lifetimes/$mode" node tests/render_graph.mjs --hardware --"$mode"
done
```

The [harness](../../tests/render_graph.mjs) saves a preview for individual inspectable frames. The JSON report on stdout covers the full set of checks. A saved PNG is only a preview of the presentation target.
