# Embed Schwartz in a web page

Build an ES module containing the engine, selected assets and WebGL 2 host. Select [`webgpu`](webgpu.md) for a second renderer with automatic fallback. Each canvas owns one WebAssembly instance. Browser input, the game menu and your animation loop stay under your control.

```sh
python3 build.py --compact --game games/highline/game.toml \
  --sdk-only --sdk dist/highline.mjs
```

Save the following as `dist/index.html` next to the generated module. From the project root run `python3 -m http.server 8000 --bind 127.0.0.1 --directory dist` and open [the local page](http://127.0.0.1:8000). ES module imports need an HTTP origin in most browsers. A standalone HTML build runs directly from disk.

```html
<!doctype html>
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Highline preview</title>
<style>body{margin:0}canvas{display:block;width:100vw;height:100dvh}</style>
<canvas aria-label="Highline rooftop preview"></canvas>
<script type="module">
import {createEngine, modules} from "./highline.mjs";

const canvas = document.querySelector("canvas");
const engine = await createEngine(canvas);
console.log(modules, engine.actors.length); // The Highline SDK starts with 233 actors.
let previous = performance.now(), frame;
function render(now) {
    engine.resize();
    engine.draw(Math.min(0.1, (now - previous) / 1000));
    previous = now;
    frame = requestAnimationFrame(render);
}
render(previous);
console.table(engine.resources());
window.addEventListener("pagehide", event => {
    if (!event.persisted) {
        cancelAnimationFrame(frame);
        engine.dispose();
    }
});
</script>
```

This example previews a level. The [player host](../web/main.js) and its [input handler](../web/input.js) are working references for full game controls.

## Select a host

- The renderer SDK exports `Schwartz`, `createEngine(canvas, preset)` and `modules`. A bare renderer starts with a blank stage. A game built with a level or model starts directly with that file. With `worlds`, presets are 0 Relay, 1 Canyon, 2 Range, 3 custom stage and 4 Aurora.
- The [actor helper](actors.md) is optional. It provides named operations, validation, bulk edits, camera targeting and the complete [Wave Machine example](../examples/web). Stop gameplay before editing the source scene.
- With the renderer, the `audio` module exports `Sound`. Create `new Sound(engine)`, call `await sound.toggle()` from a user gesture and call `sound.pump()` after each draw. `engine.dispose()` also disposes the registered sound outputs.
- Without a renderer, the [mixer SDK](audio.md#standalone-webassembly-mixer) exports `Mixer` to generate stereo samples in a worker, a web app or Node. Combine `audio,physics` for a shared instance.
- The [physics SDK](physics-js.md) can run in a Web Worker or Node process. Choose it for custom 2D hosts and server-side simulations. The optional [lifecycle API](lifecycle.md) is available in Rust.

## Drive the renderer

| Member | Contract |
| --- | --- |
| `engine.modules` | Immutable array of compiled module names read from Wasm |
| `engine.resources()` | Counts of linked programs, target groups, texture arrays, resident meshes and Wasm linear memory bytes |
| `engine.resize()` | Size the drawing buffer to the CSS rectangle at device pixel ratio, capped at 4,096 pixels on each axis |
| `engine.draw(seconds)` | Tick and render one frame, update `stats` and clear one-shot inputs |
| `engine.quality` | Integer 0 through 3. Default 2 |
| `engine.resolution` | Positive render scale. The standard player uses 0.35 to 1 |
| `engine.camera` | Preview pose as `[x, y, z, yaw, pitch, verticalFov]`. Angles are radians except FoV, in degrees |
| `engine.reset = true` | Discard history after teleporting the camera |
| `engine.preset(id)` | Replace the scene when `worlds` is present |
| `engine.loadLevel(bytes)` | Parse and install `.scw` bytes when `levels` is present |
| `engine.importModel(bytes, slot, showcase)` | Install a static GLB or OBJ when `models` is present. Use the returned kind for new actors or pass `true` for a new preview scene |
| `engine.dispose()` | Release the instance, GPU handles and associated outputs. Safe to repeat |

The lower-level `engine.api` exposes raw Wasm exports. The internal transfer buffer can move when the heap grows. Copy any data you need to keep and use the public methods instead of holding a typed view through the next engine call.

## Run gameplay

With `gameplay` selected call `engine.play(1)` to start at the spawn point, `play(2)` for free flight, `play(3)` to pause, `play(4)` to resume and `play(0)` to stop. Use a zero delta while paused.

`engine.input` is a reusable Float32Array. Indices 0 through 2 are movement right, forward and up. Indices 3 and 4 are absolute yaw and pitch in radians. Index 5 is sprint. Set indices 6 through 10 to 1 for jump, throw, interact, toggle flight and respawn respectively. Each draw clears these five one-shot inputs.

`engine.stats` contains 64 floats. The Rust [telemetry implementation](../src/engine.rs) is the authoritative layout.

| Indices | Values in order |
| --- | --- |
| 0–7 | Draws, all triangles, visible items, objects, primary triangles, passes, width, height |
| 8–15 | Camera x, y, z, yaw, pitch, FoV, visual time, playing |
| 16–47 | View-projection matrix followed by its inverse |
| 48–55 | Collected, total, won, nearby switch, event mask, elapsed time, thrown count, flying |
| 56–63 | Grounded, swimming, speed, contacts, moving bodies, goal present, feet height, course flag |

`engine.cpuMs` measures CPU time in the Wasm frame call, including graphics submission. `engine.device.gpuMs` is the last available GPU timer sample and can be null. Neither alone is the displayed frame time.
