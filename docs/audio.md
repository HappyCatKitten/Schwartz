# Procedural audio

The `audio` feature provides a Rust mixer. The showcase preset includes it. For a game that only needs the mixer, use this dependency and adjust the path to your checkout.

```toml
[dependencies]
schwartz = { path = "../Schwartz", default-features = false, features = ["audio"] }
```

The mixer writes to a caller-supplied buffer. It opens no device. You can build and test it independently.

```sh
cargo test --no-default-features --features audio --lib audio::
cargo test --no-default-features --features audio --doc
```

## Standalone WebAssembly mixer

For a game with its own presentation or a server, build a headless SDK. It has no WebAssembly imports. Importing the ES module alone does not compile Wasm, create a mixer, request audio access or open a device.

```sh
python3 build.py --sdk-only --compact --modules audio --sdk dist/audio.mjs
python3 build.py --sdk-only --compact --modules audio,physics --sdk dist/simulation.mjs
node tools/mixer.test.mjs dist/audio.mjs dist/simulation.mjs
```

Save the following as `dist/cue.mjs` and run `node dist/cue.mjs` with Node 20 or later. It produces samples in memory. An application can write them to a file, an audio queue or a Web Audio buffer.

```js
import {Mixer} from "./audio.mjs";
const mixer = await Mixer.create(48000);
mixer.playAt("beacon", [4, 0, -1]);
const stereo = mixer.render(2048);
console.log(stereo.length, Math.max(...stereo)); // 4096 samples and the peak
mixer.dispose();
```

For the combined build, create both systems in a single Wasm instance with `new PhysicsWorld(mixer.api)`. The following code works inside a JavaScript module worker. Serve the worker with its SDK over HTTP. Transferring a block never detaches the simulation's own memory.

```js
import {Mixer, PhysicsWorld} from "./simulation.mjs";
const mixer = await Mixer.create(48000);
const world = new PhysicsWorld(mixer.api);
const ball = world.addSphere({position: [2, 1.1, 0]});
world.step(18);
mixer.playAt("impact", world.body(ball).position);
const block = mixer.render(4096);
postMessage(block, [block.buffer]);
world.dispose();
mixer.dispose();
```

| Operation | Meaning |
| --- | --- |
| `await Mixer.create(rate)` | One independent stream at 8,000 to 192,000 Hz, default 48,000. Read `mixer.sampleRate`. |
| `mixer.setListener([x,y,z], yaw)` | Metres and radians. Y is up. At zero yaw the listener faces −Z. Positive yaw turns towards +X. |
| `mixer.playAt(cue, [x,y,z], gain)` | Trigger `"impact"`, `"splash"`, `"switch"` or `"beacon"`. Gain defaults to 1 and ranges from 0 to 2. |
| `mixer.setAmbience(wind, water, waterPan)` | Wind from 0 to 2, water from 0 to 1 and pan from −1 to 1. All default to zero. |
| `mixer.render(frames, events)` | Copy 1 to 4,096 stereo frames to a fresh interleaved Float32Array. Keep the stream alive across blocks. |
| `mixer.renderInto(out, events)` | Reuse a caller-owned Float32Array of twice the frame count. A 128-frame stereo block needs 256 floats. |
| `mixer.dispose()` | Release the mixer and delay lines. Other physics worlds in the same instance keep working. Dispose of each world separately. |

The optional `events` argument is a one-block bit mask, such as `Mixer.events.pickup | Mixer.events.win`. Available flags are `pickup`, `win`, `throw`, `switch`, `jump`, `splash` and `impact`. Use `playAt` for spatial cues. With `renderer,audio`, the engine uses the integrated `Sound` class instead of this offline API.

## Player controls

Press **M** to toggle sound in the showcase. Web Audio starts after a user gesture. The Linux player sends 48 kHz stereo blocks to PulseAudio on a worker thread. Use `--mute` to defer opening the device. Headless captures and benchmarks skip the audio worker.

`desktop` alone omits the PulseAudio dependency, the **M** binding and the `--mute` flag. Add `audio` for wind, water and nearby scene sounds in free flight. Add `gameplay` for movement and event cues. To hear the showcase worlds with a free camera, run this command from the engine directory.

```sh
cargo run --release --no-default-features --features desktop,worlds,audio \
  --bin schwartz-player -- --scene relay
```

In the full showcase, try walking from the shore onto the relay bridge. Earth gives way to a metal heel strike and the lake grows louder on the exposed side of the bank. Throw a ball to one side and turn as it bounces. The sound stays at the contact point. In the flight course, the wind follows airspeed and a quiet beacon marks the next active ring.

## Drive a mixer

Create one `Mixer` per stream at the device rate. Keep it alive between buffers so the oscillator phases, footsteps and reflections remain continuous. This example renders a beacon four metres to the right of a stationary listener.

```rust
use schwartz::{
    audio::{Cue, Mixer, SoundState},
    math::X,
};

fn main() {
    let mut mixer = Mixer::new(48_000.);
    mixer.play_at(Cue::Beacon, X * 4., 1.);
    let mut stereo = [0.; 2048];
    mixer.render(SoundState::default(), &mut stereo);
    assert!(stereo.iter().any(|x| x.abs() > 0.001));
}
```

The buffer holds interleaved left and right `f32` samples. A 2,048-float slice contains 1,024 stereo frames. The mixer supports 8–192 kHz and allocates its delay lines during construction. Rendering requires no heap allocations or device access.

## Connect a game

The default listener sits at the origin looking along negative Z, with positive X on the right. Set the position and axes in `SoundState::listener` yourself or choose the adapter for your game.

| Enabled features | How to build a snapshot |
| --- | --- |
| `audio` | Start with `SoundState::default()`. Set the listener, emitters and event bits from `schwartz::events`. |
| `audio,scene` | Call `SoundState::ambient(&scene, camera, paused)` for static sources and weather. |
| `audio,gameplay` | Call `SoundState::from_scene(&scene, camera, Some(&game), paused)` after each simulation tick. |
| `audio,renderer` | Call `SoundState::from_engine(&engine)`. The adapter uses the active camera and includes the game when one is running. |

Keep the latest controls and combine pending event bits with `|` until the next audio block. Clear `events` after that block to avoid playing a cue twice. Repeated occurrences of the same event coalesce into one bit. Use `play_at` on the mixer thread for individually placed impact, splash, switch or beacon sounds.

The gameplay adapter reads the player’s support body, speed and swimming state. It follows visible pickups, wind flags and the arch, the latest splash and the strongest qualifying impact. The browser and native players both use this Rust adapter.

World sources use distance attenuation, equal-power stereo panning and a high-frequency roll-off behind the listener. Panning and filtering update smoothly during a camera turn. Four damped delay lines add short reflections, with a stronger return in the canyon. This is a stereo approximation. It does not model walls, diffraction or individualized ear responses.

The mixer shares 48 voices among the instruments, with several voices per layered cue. Under heavy load, louder voices can replace quieter tails. A stereo-linked limiter preserves the relative channel levels. Setting `muted` fades down over 15 ms and clears queued notes and reflections.

## Verify the signal

```sh
cargo test --features showcase --lib audio::
cargo test --features showcase --release --lib audio::tests::timed_mix -- --nocapture
```

The timed test renders 10.24 seconds of wind, lake wash, footsteps, impacts, pickups and a finish cue in 240 blocks of 2,048 frames. It reports the median and 95th percentile of the mixer time per block, plus RMS and peak amplitude. Each block contains 42.67 ms of sound at 48 kHz. The measurement excludes simulation, device output and browser scheduling.

One Linux release run on a Ryzen 7 PRO 6850U with Rust 1.99.1 measured 0.182 ms median and 0.368 ms at the 95th percentile. The output measured 0.02207 RMS and 0.20316 peak on a full scale of 1.0. Timing varies by machine and load.
