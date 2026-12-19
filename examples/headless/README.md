# Headless bowling

A 5 kg sphere rolls toward ten box pins on a flat floor. Each throw starts a new world and advances 270 ticks at 90 Hz. A pin counts as down if it tilts at least 60° by the final tick. The contact total includes resting floor contacts on every tick.

This standalone Cargo package takes one local dependency.

```toml
[dependencies]
schwartz = { path = "../..", default-features = false, features = ["physics"] }
```

Physics pulls in scene records. The flat floor uses the analytic `Ground` implementation. There is no terrain generation, renderer, audio, window, asset loading or external crate. If you copy this example, update the path to your Schwartz checkout.

## Play Night Lanes offline

This example also includes a small five-throw game. From this directory, build it with Rust and Node 20+.

```sh
rustup target add wasm32-unknown-unknown
node pack.mjs
```

Open `dist/Night Lanes.html` in a recent browser. This single file includes the Wasm simulation, graphics and controls. It works offline without a server or npm packages. To choose another destination, pass an HTML path to `node pack.mjs`.

Drag the ball sideways or use the slider. The arrow keys move 10 mm at a time, or 50 mm while holding Shift. Press Space to roll, pause or continue. Score one point per pin, with a fresh rack for every throw. Select any completed throw to replay it, or press R for the last one. Scrub the timeline to inspect impacts without changing the score.

[game.js](web/game.js) calls the same Rust `bowl` function as the CLI. It copies each three-second trace before the next throw and interpolates poses for display. [alley.js](web/alley.js) draws the scene with Canvas 2D. The graphics use shaped pins over box colliders. The lane markings and neighbouring lanes are decorative. The Rust simulation uses a flat plane.

## Run a throw

From this directory, pass a signed horizontal offset in millimetres. It defaults to zero and clamps to ±1,000.

```sh
cargo run --locked --release -- 50
cargo test --locked
cargo tree --locked -e features
```

```json
{"modules":"physics,scene","offset_mm":50,"ticks":270,"pins_down":10,"contacts":11486}
```

## Compare native and WebAssembly

After the native run above, build the same Rust library for the web. The checker uses only Node's standard library.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --lib --target wasm32-unknown-unknown
node verify.mjs --time
```

The checker compares seven throws byte for byte. It checks contacts and all eleven bodies' positions, rotations, linear and angular velocities, and sleep counters at each of 1,890 ticks. The native CLI emits the binary trace with `50 --trace`. The Wasm call `bowl(50, 1)` enables the same trace. Read `trace_words()` little-endian 32-bit words from `trace_ptr()` before the next throw.

To embed the raw library in your own browser project, serve the built `schwartz_bowling.wasm` beside your page with the `application/wasm` MIME type. The module has zero imports.

```js
const { instance } = await WebAssembly.instantiateStreaming(fetch("schwartz_bowling.wasm"));
const sim = instance.exports;
const pins = sim.bowl(50, 0); // trace off
console.log(pins, sim.contacts());
```

The trace holds 155 little-endian 32-bit words per tick. The first is a contact count. Each of the next eleven records holds XYZ position, XYZW orientation, XYZ linear velocity, XYZ angular velocity (all float32), then one unsigned sleep counter. The ball comes first. Pins follow in rack order from the front row to the back. A recording takes 167,400 bytes.

## Reference run

Rust 1.99.1 on x86-64 Linux produced a 362,416-byte executable and a 75,192-byte Wasm module (30,404 bytes with gzip level 9). The executable linked only libc, libgcc_s and the system loader. Native, Node 24.24 and Chromium 155 traces matched on these seven throws.

On a Ryzen 7 PRO 6850U, one Node run took 0.92 ms to instantiate from memory. The median of 31 warm 50 mm throws with tracing off was 9.19 ms per three simulated seconds. Timings exclude file I/O and network transfer. Toolchains and hardware can change these measurements.
