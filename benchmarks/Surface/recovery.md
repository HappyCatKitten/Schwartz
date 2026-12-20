# Guard the renderer

Schwartz can replace a lost browser renderer with a fresh engine and canvas. Use the optional SDK entry point for a game that can restore its state. The standalone player retains its existing restart controls. Regular SDK imports keep their previous behavior and omit the guard unless requested.

## Hardware results

The [Lightwell run](recovery.json) used hardware WebGPU and WebGL 2 at 960 × 540 on AMD RDNA 2. Destroying the WebGPU device and restoring it through the explicit WebGPU path produced a byte-identical frame. A warm restart also matched. In automatic mode the same event selected WebGL 2. Losing that context and restoring it produced exactly the same WebGL 2 frame. Each comparison is within its own API.

An explicit memory-pressure signal reduced the backing size to 480 × 270 at quality 1. This was an application request, not a physical out-of-memory event. The unsupported-format and missing-capability checks simulate limitations. The browser loaded just the page, SDK, frame reader and room data once each over the whole run. The test did not simulate the cost of a new level download.

## Opt in

```sh
python3 build.py --modules gameplay,checkpoint,webgpu,taa,profiling \
  --sdk game.mjs --sdk-only --compact --renderer-guard
```

```js
import {createGuardedEngine} from "./game.mjs";

const session = await createGuardedEngine(document.querySelector("canvas"), {
    backend: "auto",
    maxPixels: 1920 * 1080,
    capture(engine) {
        return engine.saveCheckpoint();
    },
    setup(engine, {state, signal}) {
        if (state) engine.loadCheckpoint(state);
        // Bind input to the current canvas. Remove handlers on replacement.
        engine.canvas.addEventListener("pointerdown", () => engine.canvas.focus(), {signal});
    },
    onState(state) {
        if (state.status === "failed") console.error(state.reason);
        if (state.fallback) console.warn(state.fallback);
    }
});

function render() {
    session.resize();  // CSS size × device pixel ratio
    session.draw(1 / 60);
    requestAnimationFrame(render);
}
requestAnimationFrame(render);
```

Set the canvas display dimensions in CSS, or call `session.resize(width, height)` with explicit backing pixels. Stop the animation loop and call `session.dispose()` at shutdown. Catch the initial promise rejection to show an error if no backend can draw the scene.

The API accepts the same backend names as `createEngine` and an optional `preset`. To add the guard to an already built SDK, import both modules and call `guardRenderer(sdk, canvas, options)` from [web/recovery.mjs](../../web/recovery.mjs). Only a newly built SDK contains the host allocation checks and the optional feature retry.

- **Recovery.** In `auto`, device loss switches WebGPU to WebGL 2 with an explanation. Explicit `webgpu` requests stay on WebGPU. A lost WebGL context receives a fresh WebGL 2 canvas. Two automatic retries are allowed across losses and allocation faults. Later faults leave the session failed with a visible reason. `await session.restart()` resets the retry counter and tries the original backend preference.
- **State.** `capture(oldEngine)` synchronously snapshots CPU state. `setup(engine, {state, signal, reason})` runs on every candidate and can be async. Its first `state` is undefined. Restore the correct level, [checkpoint](../../docs/checkpoint.md), input bindings, runtime assets, render graph options and custom pass settings here. Use the signal to cancel pending work. Setup errors propagate. Keep any application-owned data independent of the disposed engine.
- **Publication.** The guard restores camera, field of view, replay time, selection, grid, debug and antialiasing controls. It resets history, draws one zero-step frame and checks GPU validation before replacing the old canvas. Canvas attributes transfer. DOM listeners attached to the old node need rebinding. Resolve `session.engine` and `session.canvas` again after each generation. `session.draw(dt)` returns false during recovery. `await session.ready()` observes the current recovery after a loss notification. `onState` reports backend, fallback, size and optional-feature notes when ready.
- **Bounds.** Backing dimensions are even, at least 16 per side and capped at 4096 or the device limit, with internal resolution at most 1. Hidden elements preserve the last valid size. Pressure reduces the backing pixel budget to a quarter and lowers the quality ceiling by one, subject to the minimums. Use `await session.pressure()` for an application memory warning. Reported allocation failures can also trigger this path. Reduced ceilings persist until a new session. Pixel limits cover screen area only. Texture atlases, resident assets and temporary old/new allocations require additional memory.
- **Host checks.** An incomplete WebGL target or a synchronous WebGPU view failure releases provisional resources and preserves the previous target. The renderer marks a target configuration complete only after every allocation succeeds. Asynchronous WebGPU errors require replacing the device. Missing GPU timers fall back to CPU timing. A refused timestamp feature gets one fresh adapter request without the optional feature. WebGL without float colour attachments uses RGBA8 and can lose highlight range.

The guard ships no supplemental shaders or asset URLs. Games that use streaming still need to remount their explicit sources and can issue fresh requests. The example uses an embedded payload. This is a browser SDK feature. It requires the host to be able to replace a DOM canvas and cannot preserve in-flight GPU work or arbitrary simulation state by itself.

## Reproduce the checks

Run the CPU fault cases with Node, Python and the repository checkout.

```sh
node --test tests/renderer_recovery.mjs
```

These tests inject failed attachments, incomplete framebuffers, denied timestamps, undersized adapters, synthetic memory errors and interrupted remounts. The browser check additionally requires the regular Rust/Wasm build tools, Playwright and a Chromium installation. Set `SCHWARTZ_PLAYWRIGHT` to a Playwright ES module entry point and `CHROME_BIN` to a browser executable if they are outside the default locations.

```sh
node benchmarks/Surface/recovery.mjs --hardware --out /tmp/guard-lightwell
```

Choose a new output directory. Omitting `--hardware` requests SwiftShader for a software smoke test. The default run cooks the Lightwell room, surface cards and a guarded SDK, then routes all inputs locally. Use `--sdk path/to/sdk.mjs` for another self-contained, stationary WebGPU + WebGL 2 scene with TAA and profiling. Pass `--cards path/to/open.bin` only with a matching scene and surface cache module. The runner blocks unlisted URLs and rejects duplicate resource requests.

The runner calls `GPUDevice.destroy()`, waits for the real loss event, and exercises `WEBGL_lose_context` on a separate canvas. It saves the same held view before and after the WebGPU device replacement as `before.png` and `after.png`. Both are raw display frames from working renderers. Identical images are a successful restoration. A warm restart and WebGL loss each have a separate same-backend comparison. The acceptance limits are mean absolute RGB error below one byte and fewer than 1% of pixels with any channel changing by more than 12 bytes. Empty frames and stale temporal handles fail separately.

`pressure.png` demonstrates the explicit pressure signal. `fallback.png` and `restored-gl.png` show WebGL 2 before and after context loss. `recovery.json` records the SDK and PNG hashes, adapter, per-generation events, request counts and measurements. Browser API absence and missing WebGL float and timing extensions are simulated in a final pass. This run does not exhaust physical memory, unplug a GPU or verify recovery for every driver and game.
