# Rendering progress

[Open the live report](https://happycatkitten.github.io/Schwartz/extras/quality.html) · [Check the scene measurements](../../../benchmarks/Parity/README.md)

The report uses the 13 stages and 65 acceptance tests in [plan.json](plan.json). Edit [progress.json](progress.json) to record new evidence. A verified item must link to a file in the source tree. Quantify what ran and record exceptions or failures. A check covering one view cannot establish overall parity.

Build the [gallery](../REBUILD.md) and then run the following command. The gallery supplies the fonts and existing preview images. Use four original 1920 × 1080 captures named `UE Street.png`, `UE Bridge.png`, `Schwartz Street.png` and `Schwartz Bridge.png`.

```sh
python3 examples/showcase/quality/build.py dist/site --captures "$FRAMES" --checklist dist/checklist.md
node tests/showcase/quality.mjs dist/site
node examples/showcase/quality/test_performance.mjs dist/site
```

The generated report goes in `extras/quality.html`. The two sliders load their WebP pairs on demand. Subsequent builds can omit the captures if the four generated files are present in `media`. Each public release has a separate before and after gallery for Schwartz improvements.

## Performance view

The [Street](https://happycatkitten.github.io/Schwartz/extras/quality.html#performance/street) and [Bridge](https://happycatkitten.github.io/Schwartz/extras/quality.html#performance/bridge) links select a route. Choose a clock, then drag the marker or use the arrow keys to inspect its samples. The initial marker locates the slowest sample. Queue samples are means over eight frames. Browser callback intervals and engine frame times have one sample per frame.

The generator embeds the [browser measurements](../../../benchmarks/Parity/browser-timing.md) and [GPU profiles](../../../benchmarks/Parity/profiles.md) from this checkout. Keep both sets of route files and the host sample hashes together when refreshing the baseline. The low-memory Playwright check uses software page rendering and verifies every displayed summary against the local JSON. Supply a deployed showcase URL in place of `dist/site` to test the matching release.
