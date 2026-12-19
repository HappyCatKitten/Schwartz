# Save and resume a game

The optional `checkpoint` feature includes `gameplay` and `partition`. It can save a running game on native or WebAssembly and restore it into a fresh session with the same level. Add `constraints` for games using joints, suspension or cloth.

## Try it

Run the [headless example](../examples/checkpoint.rs) from the Schwartz directory.

```sh
cargo run --features checkpoint --example checkpoint
```

The example saves while a crate is falling. It discards the original game and region stream, rebuilds the level, and restores the player, crate and inventory. Only one of its two regions fits in memory. Loading the distant region at the end verifies that a hidden actor stays gone.

To enable saves in the Highline browser player, SDK and native player, include `checkpoint` in the module list.

```sh
python3 build.py --game games/highline/game.toml --modules checkpoint --compact \
  --out dist/highline.html --sdk dist/highline.mjs --native dist/highline
```

In the browser, start the game and press **Esc**. **Save game** downloads a `.scsave` file. Open the same level in another session, pause, then choose **Load save** to resume from that file.

The native player writes a new file on clean exit. Choose an unused destination for each save. Loading a checkpoint restores the previous flight mode and preserves any game-specific bytes for the next save.

```sh
./dist/highline --save-on-exit first.scsave
./dist/highline --load-save first.scsave --save-on-exit second.scsave
```

## Browser SDK

The [SDK](../web/engine.js) accepts a `Uint8Array` or `ArrayBuffer` and returns a fresh `Uint8Array`. The application chooses how to store the bytes. Save after starting play. Load after opening the matching level and mounting its region pack, if any.

```js
const inventory = new Uint8Array([2, 0, 5])
const bytes = engine.saveCheckpoint(inventory)
// Keep bytes in a file, IndexedDB or another application-owned store.
const restoredInventory = engine.loadCheckpoint(bytes)
```

`saveCheckpoint()` uses an empty payload by default. `loadCheckpoint` resumes immediately with the restored camera and neutral input and returns the saved user payload. Failed loads throw an error and leave the previous session intact.

## Rust API

With `renderer,checkpoint`, [`Engine::save_checkpoint(&[u8])`](../src/engine/checkpoint.rs) and `Engine::load_checkpoint(&[u8])` both return `Result<Vec<u8>, String>`. Save returns the complete packet. Load returns just its user data, resets input and render history, and resumes the restored game.

For a headless server or custom loop, call [`checkpoint::save` and `checkpoint::restore`](../src/checkpoint.rs) between frames. Restore returns a newly constructed `Game`, so the caller can keep using the current one until validation succeeds.

```rust
use schwartz::{
    checkpoint, partition::Stream, runtime::Game, scene::{Scene, Scatter},
};

fn round_trip(
    scene: &Scene,
    cover: &[Scatter],
    game: &mut Game,
    stream: Option<&mut Stream>,
) -> Result<Vec<u8>, String> {
    let save = checkpoint::save(scene, game, stream.as_deref(), b"quest-v1")?;
    let restored = checkpoint::restore(scene, cover, stream, &save)?;
    *game = restored.game;
    Ok(restored.user)
}
```

Pass the same landscape collision cover supplied to `Game::new`. For an unpartitioned game pass `None` on both calls. For a partitioned game pass the mounted stream even if every detail cell is unloaded.

## What survives

| State | Restored data |
| --- | --- |
| Player | Camera and respawn point, feet, velocity, flight, swimming, grounding, platform support, jump buffer and view smoothing |
| Runtime | Fixed-step remainder, interpolated and previous poses, visibility, actor appearance, switches, collectible and target progress, gate animation, course timer, projectile pool, water entries and impacts |
| Rigid bodies | Position, orientation, linear and angular velocity, sleep, enabled flag, friction, restitution and collision traversal order |
| Region edits | Every sparse visibility and material override, including changes to unloaded cells |
| Optional constraints | Stable handles and allocation counters, joint rest frames, break thresholds and events, driver inputs, suspension and wheel poses, cloth grid recipe, wind, anchors, particle positions and velocities |
| Application | Up to 1 MiB of opaque bytes, for example an inventory or quest record |

The level provides actor topology, collision shapes, mass, terrain, meshes and other assets. A checkpoint needs the same simulation recipe, including ordered actor records, spawn points, terrain seed and edits, water and movement settings and collision cover. The free camera, exposure and other presentation settings can change independently. Keep custom application schemas versioned and validate the returned payload before interpreting it.

[Region state](partition.md) is bound to the mounted pack. Restore applies the validated override map, advances the stream once at the restored camera and synchronizes its collision view. Residency, pending requests and GPU pages are transient. External range reads can still be outstanding, so a custom loop should wait for nearby support geometry before advancing physics over an unloaded floor. Refresh custom renderer views after a successful load. If collision surfaces change, affected references are resolved by surface identity and enabled movers wake so they can settle again.

Build gameplay bodies from the level and the runtime projectile pool. Extra persistent bodies added directly to `Physics` require a matching creation recipe and are outside this format. Solver contact caches rebuild on the next step. Independent simulations such as a separate ragdoll world, networking state, audio playback and renderer caches stay with the host. A checkpoint with a constraint section needs a reader built with `constraints`.

## Format and limits

Version 1 uses a 48-byte little-endian header with a versioned magic value, total size, CRC-32C, scene identifier, three section lengths, feature flags and a collision-view identifier. The sections contain runtime state, optional partition state and user data in that order. The CRC covers the entire packet except its own field. Identifiers and checksums detect accidental mismatches and corruption. A valid checksum provides no proof of origin.

The reader checks all section sizes and record counts, finite values, quaternion lengths, indices, pool ordering, shapes and scene identity before committing the partition state. It constructs a fresh game with the level’s own shape and inertia data. Unknown versions, invalid flags, trailing bytes, incompatible packs and incompatible collider layouts are rejected.

| Limit | Maximum |
| --- | ---: |
| Entire save | 32 MiB |
| Application data | 1 MiB |
| Authored actors | 4,096 |
| Persistent bodies including landscape | 262,144 |
| Actor collision bodies | 131,072 |
| Joints | 4,096 |
| Vehicles | 512 |
| Cloth grids | 64 |
| Cloth particles | 16,384 per grid and 32,768 total |
| Sum of particles × substeps × solver iterations | 524,288 |

## Verification

```sh
cargo test --lib --features checkpoint
cargo test --lib --features checkpoint,constraints
cargo test --lib --all-features checkpoint::
python3 tests/checkpoint_portable/run.py
```

The [native tests](../src/checkpoint/tests.rs) compare fresh-session replay, pooled projectiles, gallery resets, streamed support, range completion and unloaded edits. They also exercise truncated and corrupt packets, including malformed records whose checksums have been recomputed. The [constraint tests](../src/checkpoint/tests/systems.rs) compare bodies, wheel state, cloth and fracture events over 180 further ticks.

The [portability check](../tests/checkpoint_portable/run.py) needs Python 3, Cargo, the `wasm32-unknown-unknown` target and Node.js. It runs both native-to-Wasm and Wasm-to-native transfers and compares the re-saved bytes. The [Highline browser check](../tests/checkpoint_web.mjs) exports `testCheckpoint(sdk)`. It opens two fresh engines and compares saved state every ten frames during an 80-frame replay.
