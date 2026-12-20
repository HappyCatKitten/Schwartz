# Exchange

[Fly in Exchange](https://happycatkitten.github.io/Schwartz/exchange/) · [Open the comparison gallery](https://happycatkitten.github.io/Schwartz/exchange/compare/) · [Published player and gallery code](https://github.com/HappyCatKitten/Schwartz/tree/gh-pages/exchange) · [Runtime data](https://github.com/HappyCatKitten/Schwartz/tree/exchange-data)

The GitHub Pages version downloads a pinned city archive, report and compressed reflection data from this repository. It validates their checksums and streams city cells locally from the downloaded archive. The development server below supports HTTP range reads directly.

Exchange is an original financial district rendered by Schwartz. The central avenue has moving cars, a pair of commuter lines, storefronts, street signs, a clock tower and a curved arts hall. An optional 52-second camera path travels above the traffic and climbs past the clock. Each frame carries the **Schwartz** label. It stays visible with the controls hidden.

The default 2.4 km square has 20 blocks per side. The current build contains 4,092 static placements, 401 streaming cells, 59 shared mesh resources and 12 texture layers. The scene uses the [city streamer](../../../docs/city_stream.md). Geometry is shared heavily, so the opening view reads nearly all the compressed mesh and texture data. Exchange is a visual example. [Crosswind](../../../benchmarks/Partition/Crosswind.md) exercises resource turnover on a much larger grid.

## Fly

| Input | Effect |
| --- | --- |
| Mouse or finger drag | Look around |
| W A S D or arrow keys | Fly |
| Q / E | Descend / ascend |
| Shift | Boost |
| Wheel | Change the field of view |
| 1 through 6 | King Avenue, Crossing, Clocktower, Skyline, Arts plaza and Uptown |
| C | Play or pause the guided camera |
| P | Freeze or resume traffic |
| L | Cycle golden hour, daylight and low sun |
| R | Return to King Avenue |
| H or the Schwartz label | Hide or restore controls |
| I, F, ? | Live statistics, fullscreen and help |

Touch screens also have a movement pad and altitude buttons. For repeatable captures, open `?view=1&time=0&pause&clean&backend=webgpu` or switch to `backend=webgl2`. Time is measured in seconds. The lighting options are `light=golden`, `light=day` and `light=low`. Add `flight` to start the camera path immediately.

## Rebuild

Use a fresh destination and run the commands below from the repository root. You need the Rust WebAssembly target, Python with NumPy, SciPy and Pillow, the DejaVu Sans and Serif bold fonts, Node.js, Playwright and a Chromium-compatible browser. The browser bake needs a desktop display. Use `xvfb-run -a` on a Linux build host without a desktop session. Set `CHROME_BIN` to your browser executable or use Playwright's installed Chromium. Set `SCHWARTZ_PLAYWRIGHT` to the Playwright module entry point when it is outside the module search path.

```sh
rustup target add wasm32-unknown-unknown
scene=examples/city-stream/exchange
target=dist/exchange
mkdir -p "$target"
python3 "$scene/materials_source.py" dist/exchange-scans
python3 "$scene/district.py" "$target" --scan dist/exchange-scans --size 512 --extent 10
python3 build.py --compact --sdk-only \
  --modules city_stream,webgpu,skies,receiver_plane,horizon_ao,reflections,taa,volumetrics,bloom,reflection_maps \
  --sdk "$target/engine.mjs"
python3 tools/serve.py "$target" --port 18476
```

With the local server running, use another terminal from the same directory.

```sh
scene=examples/city-stream/exchange
target=dist/exchange
node "$scene/reflections.mjs" http://127.0.0.1:18476/ "$target/ref.scre"
python3 "$scene/package.py" "$target" dist/Exchange.html
node --test tests/exchange_fleet.mjs
node tests/exchange_player.mjs --file dist/Exchange.html --backend webgpu --out dist/exchange-captures
```

The player test takes a fresh output directory and captures the entire viewport. The engine name stays in each screenshot even in clean mode. Replace `webgpu` with `webgl2` to check the fallback renderer.

Visit [the HTTP player](http://127.0.0.1:18476/) while the server is running, or open `dist/Exchange.html` directly. The HTTP player uses byte-range requests. The single HTML file embeds the SDK, reflection volume and archive. It needs no network access at runtime. The package script only accepts a fresh output filename. For the software renderer, append `'{}' cpu` to the reflection bake command.

## What the scene models

- The camera is free flying and can cross walls. Only the main avenue and railway have animated traffic. Cars follow fixed lanes with repeatable headways. Trains run along fixed tracks. Pedestrians are static.
- `fleet.mjs` submits transforms through `engine.setCityInstances()`. Static parked cars and carriages at the platforms keep the same meshes available nearby. Moving objects whose resources are unavailable are skipped until those pages return.
- The eight reflection probes are captured in Schwartz from the static district at golden hour. Direct light and shadows respond to lighting changes. The probes keep their baked lighting. The two browser renderers use the same scene data and different shader implementations.
- `receiver_plane` corrects the depth reference at each tap of the sun shadow filter. It is an optional dependency of this demo. Other projects can leave it out.
- The scenes use original geometry, lettering and signage. They contain no Epic City Sample packages or game logic. Differences between a capture from Exchange and an Unreal Engine reference include the scene, camera, materials, lighting and renderer. These captures cannot establish engine parity.

## Material credits

The build downloads the 1K JPG diffuse, normal and packed surface maps for Poly Haven’s [Worn Asphalt](https://polyhaven.com/a/worn_asphalt) and [Concrete Wall 009](https://polyhaven.com/a/concrete_wall_009). Both are available under [CC0](https://polyhaven.com/license). The cooker combines those sources with generated wear, window bays, brickwork and original signage.
