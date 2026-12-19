# Spatial audio and music

The `audio` feature provides a Rust mixer with procedural instruments, spatial cues and a bounded stereo music stream. The showcase preset includes it. For a game that only needs the mixer, use this dependency and adjust the path to your checkout.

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

World sources use distance attenuation, equal-power stereo panning and a high-frequency roll-off behind the listener. Panning and filtering update smoothly during a camera turn. Four damped delay lines add short reflections, with a stronger return in the canyon. See [wall occlusion](#wall-occlusion) for transmission through solid objects.

The mixer shares 48 voices among the instruments, with several voices per layered cue. Under heavy load, louder voices can replace quieter tails. A stereo-linked limiter preserves the relative channel levels. Setting `muted` fades down over 15 ms and clears queued notes and reflections.

## Wall occlusion

Use oriented boxes to represent solid parts of the environment. A doorway can be two narrow walls and a lintel. Delete a door's box from the list when it opens. The next block updates cues that are already sounding. Changes to gain and filter follow a roughly 13 ms time constant.

```rust
use schwartz::{
    audio::{Cue, Mixer, SoundState, Wall},
    math::{v, Z},
};

let mut mixer = Mixer::new(48_000.);
let wall = Wall::new(v(0., 0., -3.), v(4., 3., 0.27), 1.);
mixer.set_walls(&[wall]).unwrap();
mixer.play_at(Cue::Splash, -Z * 6., 1.);
let mut stereo = [0.; 4096];
mixer.render(SoundState::default(), &mut stereo);
```

```js
mixer.setWalls([{center:[0,0,-3], size:[4,3,0.27], rotation:[0,0,0], absorption:1}]);
mixer.playAt("splash", [0,0,-6]);
```

Centres and full dimensions are in metres. Rotation uses the scene's Euler angles in **degrees**. Absorption ranges from 0 for transparent to 1 for dense. The JavaScript defaults are zero rotation and absorption 1. Up to 32 boxes fit in one snapshot. A rejected edit leaves the previous geometry active.

With scene integration the default snapshot contains the nearest 32 visible solid boxes, beams, crates and platforms within 153 m of the listener, ranked by distance to their oriented bounds. Moving and hidden actors follow gameplay transforms and visibility. Games can also build a snapshot explicitly with `Walls::new(&walls)` and pass it in `SoundState::walls`. Use `Walls::transmission(listener, source)` to inspect the direct amplitude multiplier. Custom meshes, streamed geometry and terrain need explicit proxies.

| Override | Rust | JavaScript |
| --- | --- | --- |
| Replace the snapshot | `mixer.set_walls(&walls)?` | `mixer.setWalls(walls)` |
| Disable occlusion | `mixer.set_walls(&[])?` | `mixer.setWalls([])` |
| Resume automatic snapshots | `mixer.use_scene_walls()` | `mixer.setWalls(null)` |

Each world source uses a central segment plus four surrounding segments to smooth partial coverage near edges. Each crossing adds a material loss and a thickness term. The mixer combines the path amplitudes and lowers a one-pole filter cutoff for blocked sources. Music, local cues, wind and water bypass this test. The model approximates transmission and partial coverage. It omits geometric diffraction, wave simulation and individualized ear responses.

## Streaming music

The host supplies decoded interleaved stereo PCM at the mixer's rate. Keep decoding, resampling, file reads and network access outside the mixer. One frame contains two float samples. Capacity ranges from 1 to 524,288 frames, with a maximum queue size of 4 MiB. A 24,000-frame queue holds half a second at 48 kHz. Allocate once during setup, then feed the mixer on its owning thread between render calls.

```rust
use schwartz::audio::{Mixer, SoundState};

let mut mixer = Mixer::new(48_000.);
mixer.configure_music(24_000, 0.5).unwrap();
let block = [0.1_f32; 4096]; // Replace with decoded PCM.
let accepted = mixer.push_music(&block);
let remaining = &block[2 * accepted..];
assert!(remaining.is_empty());
mixer.finish_music();
let mut stereo = [0.; 256];
while !mixer.music_stats().ended {
    mixer.render(SoundState::default(), &mut stereo);
    // Submit this 128-frame block to the audio device.
}
```

Both the standalone `Mixer` and the renderer's `Sound` expose the same wall, positional cue and music controls. For a renderer, create `new Sound(engine)`, activate it with `await sound.toggle()` from a user gesture and use `sound.sampleRate` for the decoder. Call `sound.pump()` after each draw. Pumping schedules Web Audio buffers ahead of playback, so the counters reflect frames mixed, including frames scheduled for the future. The stock Linux player follows scene sounds automatically. Applications supplying music use the Rust mixer directly.

```js
mixer.configureMusic(24000, 0.5);

// Keep the unaccepted suffix for the next update.
function feed(pcm) {
    const accepted = mixer.pushMusic(pcm);
    return pcm.subarray(2 * accepted);
}
```

| Rust | JavaScript | Behaviour |
| --- | --- | --- |
| `configure_music(frames, gain)` | `configureMusic(frames, gain)` | Allocate a fresh queue and reset counters. Invalid input preserves the old queue. |
| `push_music(&pcm)` | `pushMusic(pcm)` | Accept as many complete frames as fit without overwriting unread PCM. Returns frames accepted. Use a host-owned `Float32Array` in JavaScript. |
| `set_music_gain(gain)` | `setMusicGain(gain)` | Smoothly change music gain from 0 to 2. JavaScript defaults to 1 at setup. |
| `music_stats()` | `musicStats()` | Inspect `capacity`, `queued`, `played`, `underruns`, `missing`, `starved` and `ended`. |
| `finish_music()` | `finishMusic()` | Declare EOF once all frames have been accepted. Drain the queue and release the signal. Configure a new queue before starting another stream. |
| `stop_music()` | `stopMusic()` | Discard queued frames immediately, release storage and reset counters. |

Samples are clamped to ±1 and non-finite inputs become silence. Supply an even number of samples. Rust returns zero for odd-length writes and JavaScript rejects them. The master stereo limiter also covers music. A muted mixer stops consuming music once its master fade completes.

An empty queue waits for its first frame. After playback starts, running dry counts one underrun per gap and tracks the exact number of missing frames. A 3 ms ramp reaches silence and another short ramp blends the next PCM into the audible signal. A normal EOF triggers the release without adding underruns. No samples repeat or get overwritten to catch up.

## Verify the signal

```sh
cargo test --release --no-default-features --features audio --test audio_signal --test audio_alloc -- --nocapture
cargo test --no-default-features --features audio,scene --test audio_signal
cargo test --features showcase --lib audio::
cargo test --features showcase --release --lib audio::tests::timed_mix -- --nocapture
```

The timed test renders 10.24 seconds of wind, lake wash, footsteps, impacts, pickups and a finish cue in 240 blocks of 2,048 frames. It reports the median and 95th percentile of the mixer time per block, plus RMS and peak amplitude. Each block contains 42.67 ms of sound at 48 kHz. The measurement excludes simulation, device output and browser scheduling.

One Linux release run on a Ryzen 7 PRO 6850U with Rust 1.99.1 measured 0.172 ms median and 0.336 ms at the 95th percentile. The output measured 0.02207 RMS and 0.20316 peak on a full scale of 1.0. Timing varies by machine and load.

The [allocation test](../tests/audio_alloc.rs) counts allocator operations on the mixer thread after setup. Across 384 blocks of 128 frames with 32 wall proxies, a rotating panel, a moving listener, voice overload and streamed PCM, the same machine measured zero heap operations, 63.9 µs median and 114.6 µs at the 95th percentile. The 48 kHz block budget is 2.67 ms. The allocation guarantee covers Rust mixing and queue writes. The Web Audio host creates buffers and source nodes when scheduling playback.

The [signal test](../tests/audio_signal.rs) compares the same 0.5-second splash at 48 kHz, six metres in front of the listener. A 4 × 3 × 0.27 m wall midway along that path with absorption 1 produced the following results. Band powers use Hann-windowed left-channel samples at 20 Hz intervals.

| Metric | Measurement |
| --- | ---: |
| Clear stereo RMS | 0.0104483 |
| Blocked stereo RMS | 0.0010607 |
| Full-band level change | −19.87 dB |
| 100–480 Hz change | −17.95 dB |
| 3–6 kHz change | −32.22 dB |
| Full-band change beside the edge | −12.73 dB |

The test also compares 30,011 generated stereo frames across irregular reads and writes with a one-shot reference, including a one-frame queue. The resulting samples must match exactly. For a browser check, build a `renderer,audio` SDK and call `testAudioPlayer(sdk)` from [the Web Audio test](../tests/audio_web.mjs) in a gesture handler. It checks scheduling, queue occupancy and disposal with the output disconnected.
