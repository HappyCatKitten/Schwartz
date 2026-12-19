# Multiplayer in JavaScript and WebAssembly

The [native multiplayer module](multiplayer.md) and the Wasm SDK share a 60 Hz simulation and binary packet format. A `MatchServer` owns the next simulation step. A `MatchClient` predicts local movement and interpolates remote positions. Your game chooses the transport, binds each connection to an owner and decides what actions the server accepts.

## Try it locally

```sh
python3 build.py --sdk-only --modules multiplayer --compact --sdk dist/match.mjs
node tests/multiplayer.mjs dist/match.mjs
```

This example passes packets directly between three independent Wasm instances. One step represents 1/60 s.

```js
import {MatchClient, MatchServer} from "./dist/match.mjs"
const host = await MatchServer.create()
const a = host.join([0, 0, 0])
const b = host.join([3, 0, 0])
const first = await MatchClient.connect(a.packet)
const second = await MatchClient.connect(b.packet)
for (let tick = 0; tick < 180; tick++) {
    host.receive(a.owner, first.predict(0, -1, tick === 20))
    host.receive(b.owner, second.predict(0, 1))
    host.step()
    if (host.snapshotDue) {
        const bytes = host.snapshot()
        first.reconcile(bytes)
        second.reconcile(bytes)
    }
}
console.log(first.local().position, first.samplePlayer(b.owner))
first.dispose()
second.dispose()
host.dispose()
```

In a graphical SDK built with `renderer,multiplayer`, construct `new MatchClient(engine.api, welcomePacket)`. A headless server can run in a separate worker. The [browser test](../tests/multiplayer_web.mjs) uses two dedicated workers and one host with deliberately missing and delayed packets. To run it over HTTP, import `testMultiplayer` in a page on the same origin and pass the URL of the headless SDK. It returns the final positions and measured packet sizes. Workers and loopback are local tests. Internet matchmaking, authentication and relay hosting belong to the application.

## Host contract

- Bind the `owner` from `join(position, nonce)` to the connection. Send only `packet` to that client. For retries, `welcome(owner, nonce)` returns a current welcome without adding another player. The optional nonce is a positive 64-bit BigInt for matching messages.
- Use the **bound** owner for `receive(owner, packet)`. It returns the accepted, duplicate and late counts or `null` on rejection. Validate the transport frame size before sending it to the SDK. Messages are owned byte arrays of up to 1,200 bytes. A malformed length raises a range error.
- Call `step()` once per tick and remove the expired IDs it returns. Send `snapshot()` when `snapshotDue` is true, every third tick. Use `disconnect(owner)` on clean exit. `state()` returns the current tick, players and game objects. A match permits 12 players and 20 replicated objects.
- Server controls include `setScore`, `correctPlayer` for small corrections, `teleport` for discontinuities, `spawnObject(position,value)`, `setObject(id,position,value)`, `teleportObject` and `despawnObject`. Positions are in metres. The sample movement controller runs on a flat floor. Rust users can implement their own `Movement`.

## Client contract

Send the bytes from `predict(x,z,jump)` once per tick. The two axes range from −1 to 1. The default prediction lead is six ticks. `reconcile(packet)` returns an error vector, replay count and snap flag. Old snapshots return `null`. A malformed snapshot or one missing this player raises an error. If prediction fills the input history, stop advancing until an authoritative snapshot arrives or reconnect.

Use `local().position` for drawing, `local().predicted` for the corrected simulation and `state()` to inspect the most recent authoritative snapshot. Sample remote entities with `samplePlayer(id, tick)` or `sampleObject(id, tick)`. Both default to a nine-tick display delay and return `null` when the entity is absent. For smooth display between ticks, supply `renderTick(delay, fraction)` with the current fractional simulation time. Call `dispose()` on teardown. An instance holds up to 128 live endpoints.
