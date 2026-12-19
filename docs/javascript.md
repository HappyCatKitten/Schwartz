# Your first Schwartz game in JavaScript

[Download Relay with source and a prebuilt renderer](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/JavaScript-Starter.zip) · [Read the game loop](../examples/first-game/game.js)

Unzip the starter into an empty folder. Serve the folder with any static web server. For example, from that folder run

```sh
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [Relay](http://127.0.0.1:8000/). Select **Play** to start the ball. Press the space bar or tap as it crosses the green pad. A hit moves the target and increases the speed. A miss clears your streak.

Edit `game.js` and refresh the browser. Try changing the speed, target colour or scoring window. The folder contains four files.

| File | Purpose |
| --- | --- |
| [index.html](../examples/first-game/index.html) | Canvas, score, accessible button and styling |
| [game.js](../examples/first-game/game.js) | Game rules, input, camera and the frame loop |
| [actors.mjs](../web/actors.mjs) | Read and change 3D objects using names and JavaScript properties |
| [renderer.mjs](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/renderer.mjs) | Compiled Rust engine, shaders and WebGL 2 host |

Only the renderer module contains compiled WebAssembly. The starter needs no package manager, Rust installation or compilation. The static server allows the browser to import modules. The self-contained HTML demos combine all their scripts and can be opened directly from disk.

## How a frame works

From a module script on a page with a canvas, a small scene looks like this.

```js
import {createEngine} from "./renderer.mjs";
import {actors} from "./actors.mjs";

const engine = await createEngine(document.querySelector("canvas"));
const world = actors(engine);
world.camera({position: [0, 3, 7], target: [0, 1, 0], fov: 40});
const cube = world.add("box", {
    position: [0, 1, 0],
    material: {color: [0.12, 0.6, 1], metal: 0.25}
});

let last = performance.now();
function frame(now) {
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    world.set(cube, {rotation: [10, (now * 0.06) % 360, 0]});
    engine.resize();
    engine.draw(dt);
    requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
```

For more detail see the [actor API](actors.md), [JavaScript SDK](web.md), [headless physics](physics-js.md) and [Nightshift](nightshift.md).

## Choosing a language

JavaScript is the browser interface. A language that compiles to JavaScript, such as TypeScript, can import the same modules. The engine includes no TypeScript compiler and the game examples are plain JavaScript. For native game code, use the Rust library. The Linux player runs authored levels and engine gameplay. It does not evaluate arbitrary browser scripts. C#, C++, Lua and Python have no bundled game bindings in this release.

To recreate the starter from a source checkout, use the following commands at the repository root.

```sh
mkdir -p dist/relay
cp examples/first-game/index.html examples/first-game/game.js web/actors.mjs dist/relay/
python3 build.py --compact --modules renderer --sdk-only --sdk dist/relay/renderer.mjs
python3 -m http.server 8000 --bind 127.0.0.1 --directory dist/relay
```
