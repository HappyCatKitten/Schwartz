# Early passes in the render graph

[Trace the recorded frame](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/early) or inspect the [raw graph](early.json). The recording follows a 384 × 216 diagnostic scene on AMD RDNA 2 through 48 stages, starting with uploads and ending with main lighting. Each texture or buffer has a version. Zero means imported data. Each new write increments the version. A load retains information from the preceding version of that attachment.

For example, the first panel pass writes version 1 of shadow texture 43. The second panel pass receives the old atlas and the next tile's commands before writing version 2. Lighting consumes version 9. There are nine separate panel passes in this test. The next stage of the work measures whether combining them is worthwhile.

## Correctness

The [five-frame comparison](early-checks.json) examined 22,233,656 bytes from independent WebGPU renders with the optional graph disabled and enabled. The first pair alone included 19 attachments and 5,185,580 bytes. The presentation PNGs have matching digests. The suite also changed the camera extent and exercised persistent inputs, visibility and disabled effects.

* [CPU tests](../../tests/render_graph_unit.mjs) rejected 30 malformed command sequences including stale versions, conflicting writes and missing producers.
* [Live layout tests](../../tests/render_prefix.mjs) rejected 18 hazardous combinations, including invalid atlas updates and early reuse of a persistent texture.
* Capture pins retain the latest requested output and its producers. They do not reconstruct an effect the scene never submitted. A graph-disabled frame is the reference.

These results apply to the exercised feature combinations on one adapter. Validation and version tracking do not imply a performance improvement. The counters report descriptor sizes, without driver allocation measurements. See [graph semantics and limits](../../docs/render_graph.md).

## Reproduce

Use the [browser test environment](../../tests/showcase/README.md) with the Rust and Wasm toolchain. The test uses the in-repository Windward outcrop.

```sh
node tests/render_graph_unit.mjs
SCHWARTZ_GRAPH_EVIDENCE=dist/early node tests/render_graph.mjs --hardware --prefix
```

The captured graph is the first frame from the unbatched implementation. Compare against the same source revision when auditing the stage count. Later changes can combine stages and alter program labels.
