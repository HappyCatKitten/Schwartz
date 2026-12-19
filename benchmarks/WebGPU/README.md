# Browser rendering checks

Linux x86-64, Brave with Vulkan on AMD RDNA 2. The tests used real hardware adapters for both WebGPU and WebGL 2. Tests that challenge adapter selection separately use controlled failures. These are image and state checks. No speed ranking is implied.

* [Highline](results.json) at 640 × 360. Six display modes, 72 moving frames, internal resolution changes, four quality settings and a resize to 517 × 301. Checkpoints matched across the two devices at 12-frame intervals. The lit image differed by a mean 2.57 of 255 per RGB channel in the initial view. 5.65% of pixels had a channel more than 16 apart. The largest single-channel difference was 217. The WebGPU backend filters edges in HDR and the rasterizers can disagree on triangle boundaries. Each diagnostic view stayed under 0.37 mean error.
* [Geometry](geometry.json) at 1024 × 576. Two streamed mesh archives, 60 instances. The WebGPU builds loaded 1,629,460 bytes of geometry data and settled at 158 resident pages. The final 589,824 pixels matched exactly between offline and HTTP. Reducing the cache to its two root pages produced a visibly different, valid coarse frame.
* [Shadow pages](shadow.json) covers 16 paired views, from the first coarse fallback to warm fine shadows, camera motion, a teleport, resizing and static edits. Both renderers resolved 17 full light and dark cycles across a floor patch. [Run the comparison](../../docs/shadow_pages.md#compare-the-browser-backends).
* [Fallback](fallback.json) covers missing API, absent adapter, rejected adapter request, fallback adapter, denied device and cancellation during startup. The browser also drew Highline through WebGL 2 on an actual run without a WebGPU adapter. Unsupported module coverage uses a game requesting temporal upscaling.

## Repeat the checks

```sh
python3 build.py --compact --game games/highline/game.toml \
  --modules webgpu,gameplay,checkpoint,shadows,bloom,occlusion,jobs \
  --out dist/play.html --sdk dist/play.mjs --report dist/play.json
python3 build.py --compact --game games/highline/game.toml \
  --modules webgpu,gameplay,upscale --sdk-only --sdk dist/gl.mjs
features=webgpu,terrain,shadows,skies,textures,occlusion,jobs,virtual_geometry,bloom
python3 build.py --compact --game games/windward/game.toml \
  --modules "$features" --sdk-only --sdk dist/pages.mjs
python3 build.py --compact --game games/windward/game.toml \
  --modules "$features" --stream --sdk-only --sdk dist/streamed.mjs
cp tests/webgpu_web.mjs dist/
printf '<!doctype html><title>Renderer checks</title>' > dist/index.html
python3 tools/serve.py dist --port 8000
```

On [the local server](http://127.0.0.1:8000), open the browser console and run

```js
const checks = await import("./webgpu_web.mjs");
const sdk = await import("./play.mjs");
console.log(await checks.testRendering(sdk));
console.log(await checks.testFallback(await import("./gl.mjs")));
console.log(await checks.testPages(await import("./pages.mjs"), await import("./streamed.mjs"), 1024, 576));
```

On a browser without hardware WebGPU, run `await checks.testFallback(sdk)` instead of requiring a hardware render. Run `node tools/audit.mjs dist/play` for a separate ABI and fallback check. The graphical tests require working acceleration, a supported browser and a secure context such as localhost. Network scheduling can vary the number of HTTP requests.
