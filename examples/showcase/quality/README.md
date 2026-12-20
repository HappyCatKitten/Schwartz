# Rendering progress

[Open the live report](https://happycatkitten.github.io/Schwartz/extras/quality.html) · [Check the scene measurements](../../../benchmarks/Parity/README.md)

The report uses the 13 stages and 65 acceptance tests in [plan.json](plan.json). Edit [progress.json](progress.json) to record new evidence. A verified item must link to a file in the source tree. Quantify what ran and record exceptions or failures. A check covering one view cannot establish overall parity.

Build the [gallery](../REBUILD.md) and then run the following command. The gallery supplies the fonts and existing preview images. Use four original 1920 × 1080 captures named `UE Street.png`, `UE Bridge.png`, `Schwartz Street.png` and `Schwartz Bridge.png`.

```sh
python3 examples/showcase/quality/build.py dist/site --captures "$FRAMES" --checklist dist/checklist.md
node tests/showcase/quality.mjs dist/site
```

The generated report goes in `extras/quality.html`. The two sliders load their WebP pairs on demand. Subsequent builds can omit the captures if the four generated files are present in `media`. Each public release has a separate before and after gallery for Schwartz improvements.
