# Named actors in the web SDK

[actors.mjs](../web/actors.mjs) adds names to the renderer's actor and camera records. Import it only in applications that want the convenience API. The generated SDK works independently. Rust supplies the defaults, validates scene updates and runs the renderer.

## Run Wave Machine

From the Schwartz directory, build the SDK and serve the project root. The example uses WebGL 2 and native browser decompression. It needs no package manager, asset files or gameplay module.

```sh
rustup target add wasm32-unknown-unknown
python3 build.py --compact --modules renderer,shadows,taa,bloom \
  --sdk-only --sdk examples/web/game.mjs
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [Wave Machine](http://127.0.0.1:8000/examples/web/) and drag to orbit. Focus the canvas to use the arrow keys and **Space**. The **Waves** control changes how many cycles fit along the axle. The machine starts paused if the browser requests reduced motion.

The [model](../examples/web/wave.mjs) builds nineteen pivoting rods in one batch. Each frame, it sends new transforms for the rods and their end weights. The [page](../examples/web/index.html) handles input, camera placement, resize and teardown. To deploy it, keep `index.html`, `wave.mjs`, the generated `game.mjs` and `web/actors.mjs` at the relative paths used by the imports, or update those paths.

## Create and edit

This example assumes the same imports as the demo and a page with a `<canvas>` element. Call it from a module script.

```js
import {createEngine} from "./game.mjs";
import {actors} from "../../web/actors.mjs";

const engine = await createEngine(document.querySelector("canvas"));
const scene = actors(engine);
const id = scene.batch(draft => {
    draft.camera({position:[3,2,6], target:[0,1,0], fov:40});
    return draft.add("box", {
        position:[0,1,0], size:[2,2,2],
        material:{color:[0.11,0.64,0.74], metal:0.35}
    });
});

scene.set(id, {rotation:[0,30,0], material:{roughness:0.3}});
engine.draw(0);
window.addEventListener("pagehide", event => {
    if (!event.persisted) engine.dispose();
});
```

| Call | Effect |
| --- | --- |
| `add(kind, props = {})` | Returns a positive numeric ID. Omitted fields use the Rust defaults for the kind. |
| `ids()` | Lists current IDs in scene order. Deleting a row leaves the other IDs unchanged. |
| `get(id)` | Returns a detached copy, including the read-only identity fields `id` and `kind`. |
| `set(id, patch)` | Changes only the supplied fields, including individual material properties. |
| `remove(id)` | Deletes the actor. Clear any incoming links in the same batch. |
| `camera(options)` | Updates the scene camera for the next draw. Call `camera()` to read a copy. |
| `batch(draft => result)` | Stages any number of these operations and returns the callback result after one successful commit. |

Use the supplied draft inside a batch. Keep the callback synchronous and finish it before calling the engine directly. Its edits are discarded if the callback throws, a link points to a missing actor or Wasm rejects the submission. A single actor edit uses the one-row setter. Bulk changes use one scene submission. Use `engine.play(0)` to stop gameplay before editing. Refresh IDs after loading another level or preset.

## Fields and units

- **Transform** — `position`, `rotation` and `size` each take three finite numbers in XYZ order. The world uses metres with +Y up. Actor rotations use degrees. A unit sphere has diameter one.
- **Appearance** — `visible` and `castShadow` are booleans. The `material` object accepts `color` as RGB, `roughness` from 0.025 to 1, `metal` from 0 to 1, `glow` from 0 to 250 and `texture` from −5 to 6. Use RGB values from 0 to 1 for normal colours. The engine allows tints up to 2. Layer −1 gives a plain material. The optional `finishes` module uses −2 for plaster, −3 for limestone, −4 for patina and −5 for sandstone. These finishes are procedural, with no external image assets.
- **Camera** — Use `position` with `target`, or specify `yaw` and `pitch` in radians. A target computes the two angles once. Zero angles look down −Z. Vertical `fov` uses degrees from 15 to 110.
- **Body** — `body` accepts `ghost`, `fixed` or `dynamic`. Set `shape` to `auto`, `box` or `sphere`. The remaining fields are `mass`, `bounce` and `friction`.
- **Behaviour** — Set `action` to `still`, `spin`, `hover`, `patrol`, `pickup`, `pulse`, `lift`, `switch`, `goal` or `target`. Parameters include `speed`, `amplitude`, `phase`, `range`, `axis` (`x`, `y`, `z`) and `group`. Set `link` to an actor ID, or zero to unlink. For example, a switch can use the ID returned by `draft.add("box")` as its link.

The renderer includes `box`, `sphere`, `cylinder`, `cone`, `ring`, `gate`, `pylon`, `crate`, `platform`, `charge`, `lamp`, `point`, `wind`, `beam`, `stair` and `barrel`. Add `scans` for `boulder`, `slab` or `cliff`, and `flora` for `fir`, `grass` or `flowers`. To place imported geometry, pass the numeric kind returned by `engine.importModel()` with the `models` module enabled.

Enable `rect_lights` to add a one-sided rectangular light. The panel emits along its local −Z axis. `size` takes the full width and height in metres followed by 1. This example points a ceiling panel down at the floor.

```js
const panel = scene.add("rectLight", {
    position:[0,3,0], rotation:[-90,0,0], size:[1.2,0.3,1],
    material:{color:[1,0.82,0.62], glow:24}, range:6, castShadow:true
});
scene.set(panel, {size:[1.2,0.1,1]});
```

Changing the dimensions spreads the light over a different area. The on-axis intensity per channel is `glow * color²`. Use the square root of each channel when starting from a linear RGB tint. Set `castShadow:false` to disable shadows from this panel.

Enable `transmission` to add glass. The named helper creates a thin box with a default size of 1 m × 1 m × 6 mm. Set its full dimensions in metres. The shortest dimension supplies the initial optical thickness, clamped to 0.05–500 mm.

```js
const pane = scene.add("glass", {
    position:[0,1.2,0], size:[1.6,2.4,.008],
    material:{color:[.35,.56,.60], roughness:.22, opacity:.6, ior:1.52}
});
scene.set(pane, {material:{thicknessMm:10}});
```

Glass uses sRGB `color` in the range 0–1. Its `opacity` from 0 to 1 controls the strength of the tint through 5 mm of glass. Increasing `thicknessMm` or viewing the pane at an angle deepens that tint. `ior` is the index of refraction from 1 to 2.5. `roughness` controls blur. Glass lets shadow rays through. Its material omits `metal`, `glow` and `texture`, and the actor's `range` field holds the optical thickness. After creation, size and optical thickness can be edited independently.

An imported `.scw` mesh marked with the `GLASS` flag keeps its numeric mesh kind. Use the same glass material fields with `scene.get(id)` and `scene.set(id, patch)` to inspect and edit it.

Enable `textures` to assign a texture layer. Enable `gameplay` for `spawn`, dynamic bodies and actor actions during play. Lights and geometry can appear in the renderer alone. The smoke test targets the exact renderer-only build above. Run it with Node 20 or newer after generating `game.mjs`.

```sh
node examples/web/actors.test.mjs
```
## Send the example as a single file

After generating `examples/web/game.mjs`, run `python3 examples/web/package.py`. Open `dist/Wave Machine.html` directly. This small example-specific packer embeds the SDK, adapter and poses without a JavaScript build tool or running server.
