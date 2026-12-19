# Highline

Collect three cyan power cells on a rooftop station, then walk through the orange gate. Two lifts move in opposite directions over the tram lines. Each cell lights another third of the gate. When the inner lights start turning, the gate is ready.

## Build and play

Run these commands from the Schwartz directory. The [level builder](../examples/mini.rs) writes a self-contained `mini.scw` to the path you supply. It works without a window or graphics context.

```sh
cargo run --no-default-features --features levels,gameplay --example mini -- mini.scw
```

On Linux, add `desktop` to run the level in the native player.

```sh
cargo run --release --no-default-features --features desktop,levels,gameplay \
  --bin schwartz-player -- --level mini.scw
```

1. Face the gate and hold **W**. Walk through the first cell and stop on the paired arrows before the stairs.
2. Hold **A** or **D** to move toward either lift. Tap **Space** as you cross the arrow on that side. Keep moving until you land near the cell. Walking speed is enough to clear the 2.25 m gap.
3. Jump back to the middle. Repeat on the other side, then climb the stairs and enter the gate.

**R** returns you to the start with your collected cells. Use it if you fall. Once you win, **R** or **Enter** starts a fresh round.

## Change the level

The example uses `Level::new(STAGE, 0)` for a flat support plane 30 m below the walkway. Five meshes supply the towers, trams, deck tiles and round pads. The remaining shapes come from engine primitives and prefabs. The build needs no terrain generator, showcase worlds, image assets, model importer or audio.

- Change the lift travel and speed in `motion`. Each moving deck, its pad, number bars and pickup share a phase. The pickup keeps its `PICKUP` action so the game still scores it.
- Edit `WALK`, `JUMP` and `GRAVITY` together if you change the gaps. A level jump at full walking speed covers about `2 × WALK × JUMP / GRAVITY` metres before it lands. Allow room to accelerate and account for the moving endpoint.
- Edit `scene.camera` for the preview and the `SPAWN` actor for the first-person start. The headless player uses the preview camera for a still capture.

## Verify the route

```sh
cargo test --no-default-features --features levels,gameplay --example mini
```

The tests encode and reload the level, then drive the player with movement and jump inputs at 24, 60 and 144 Hz. They cover both lift orders, four landings, early arrival at the gate and recovery after a missed jump.

To capture the preview without opening a window, run the Linux player with EGL.

```sh
cargo run --release --no-default-features --features desktop,levels,gameplay \
  --bin schwartz-player -- --headless --level mini.scw --size 1280x720 \
  --frames 1 --capture highline.ppm
```
