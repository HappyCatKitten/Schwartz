# Authoritative multiplayer

The optional `multiplayer` feature provides a 60 Hz simulation, a binary protocol and client prediction. Its Rust core uses the math module and standard library only. You choose the clock, transport, renderer and game rules. For JavaScript, see [Multiplayer in JavaScript and WebAssembly](multiplayer-web.md).

## Try two clients locally

From the repository root, run the [native example](../examples/multiplayer.rs) with simulated network faults and then with a clean connection.

```sh
cargo run --release --example multiplayer --features multiplayer
cargo run --release --example multiplayer --features multiplayer -- --clean
```

One headless process opens three UDP sockets on `127.0.0.1` using ephemeral ports. The authority and both clients exchange real binary datagrams. A deterministic scheduler delays each direction by 1–8 ticks, duplicates some messages, drops others and cuts one client's input stream for 14 ticks. The clean mode bypasses this scheduler. The clock advances faster than wall time, so this measures correctness under controlled conditions.

Both runs move two players and a platform, jump, change scores, inject a 0.5 m server correction at tick 90 and teleport one player at tick 270. Controls go neutral after tick 420. The last 12 of 540 ticks drain the delivery queues. The test checks that predicted bodies settle **before** the final reliable snapshot, then verifies complete state equality. One client leaves and the other expires.

| Observed in the included replay | Clean | Impaired |
| --- | ---: | ---: |
| UDP datagrams delivered | 1,416 | 1,307 |
| Dropped / duplicated | 0 / 0 | 141 / 32 |
| Stale snapshots ignored | 0 | 115 |
| Player ticks using fallback during active traffic | 0 | 17 |
| Commands replayed during reconciliation | 2,124 | 1,968 |
| Soft corrections / teleports | 1 / 1 | 4 / 1 |
| Largest soft correction | 0.5 m | 0.5 m |
| Fractional remote samples checked | 996 | 993 |

A clean connection still receives redundant copies of inputs already integrated by the server. They count as late copies. The fallback counter measures missing commands at their deadlines.

## Rust integration

Enable `multiplayer` on the `schwartz` crate. This minimal in-process example passes typed messages directly. For a network transport wrap each message in [`Packet`](../src/multiplayer/wire.rs) and use `encode_into` and `decode`.

```rust
use schwartz::multiplayer::{Body, Client, Input, Result, Server};

fn main() -> Result<()> {
    let mut server = Server::new();
    let welcome = server.join(Body::default())?;
    let owner = welcome.owner;
    let mut client = Client::from_welcome(welcome, 6)?;

    for tick in 1..=180 {
        let batch = client.predict(Input::axes(0., -1., tick == 30)?)?;
        server.receive(owner, &batch)?;
        let expired = server.step()?;
        assert!(expired.is_empty());
        if server.snapshot_due() {
            client.reconcile(server.snapshot())?;
        }
    }
    println!("{:?}", client.position());
    server.disconnect(owner)
}
```

### Host rules

1. Bind each accepted connection to the ID returned by `Server::join`. A retried hello can use `welcome(owner)` to resend current state. Pass the bound ID to `receive`. Verify the same association before accepting `Leave`. Only the server can set scores, move shared objects or override player positions.
2. Run one `step` per 1/60 s. Remove bindings for returned IDs. Send a full snapshot every third tick (20 Hz). `receive` accepts commands up to 32 ticks ahead and integrates at most one per owner per tick. Identical copies are harmless. Conflicting batches are rejected atomically.
3. If an input is missing, the server holds the previous axes for up to three ticks, suppresses jump and then uses neutral input. Only fresh accepted commands renew a player's 180-tick timeout. Continue sending neutral input while connected. Explicit disconnect discards queued commands and the server never reuses IDs within a session.
4. Use `correct_player` for small adjustments and `teleport` for a discontinuity. A teleport changes the entity's epoch. The shared object API includes `spawn_object`, `set_object`, `teleport_object` and `despawn_object`. The host updates object positions and values each tick as needed.

### Client rules

- Call `predict` once per tick. Send the resulting batch of up to eight consecutive commands. The six-tick lead in the example gives input 100 ms to arrive while local feedback remains immediate. Pick a lead from 0 to 31 ticks for your transport.
- Reconcile newer snapshots. Skip `Error::Stale`. The snapshot tick includes fallback simulation. `Player::acknowledged` identifies only the last real command consumed. The client discards inputs through the snapshot tick, restores authoritative state and replays all later inputs. If 128 commands accumulate, `Error::HistoryFull` pauses prediction until state arrives or the host reconnects.
- Read `predicted_body` for simulation and `position` for display. Each prediction tick removes 30% of residual visual error. Teleports, clock jumps and accumulated errors over 2 m reset smoothing.
- For remote entities, pass `render_tick(9, fraction)` to `sample_player` or `sample_object`. The 32-snapshot history interpolates between samples, holds across discontinuities and extrapolates velocity for at most three ticks. Missing entities return `None`. Use the fractional part of your simulation accumulator for `fraction`.

## Movement and wire limits

The default [`Ground` controller](../src/multiplayer/movement.rs) accelerates on a flat floor and supports jumping. Positions use integer millimetres within ±8 km on each axis. Velocities use millimetres per tick within ±2,000. Display conversions use metres and metres per second. Implement `Movement` and use `Server::with_movement` and `Client::with_movement` for custom rules. Replay requires the same deterministic function on both sides. Resolve non-predictable interactions on the authority.

Each message starts with `SCMP`, a version byte and a message kind. Version 1 uses little-endian integers and a 1,200-byte frame limit. A complete welcome with 12 players and 20 objects occupies 1,084 bytes. A batch of eight commands occupies 43 bytes. The decoder rejects unknown flags, bad IDs, out-of-range bodies, invalid counts, truncated frames and trailing bytes.

The demo assumes **trusted loopback**. The nonce correlates hello and welcome messages. The core leaves authentication, encryption, rate limits, handshake retries, reconnect policy and clock synchronization to your host. It includes no public relay, matchmaking service or general-purpose physics replication.

## Verification

```sh
cargo test --lib --features multiplayer
cargo test --example multiplayer --features multiplayer
cargo build --release --lib --target wasm32-unknown-unknown --features multiplayer
```

[Core tests](../src/multiplayer/tests.rs) include a repeated 900-tick replay under packet loss, delay and reordering, a custom movement controller, command ownership, timeout handling, malformed wire data and interpolation across entity lifetimes. The native example test repeats the impaired UDP run and compares both reports.
