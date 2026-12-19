# Reflections

The [material example](../examples/reflections.rs) places gold, silver and copper spheres on a polished deck above the lake. Generate the level and open it in the Linux player from the engine directory.

```sh
cargo run --release --features levels,terrain --example reflections -- reflections.scw
cargo build --release --features desktop,showcase --bin schwartz-player
./target/release/schwartz-player --level reflections.scw --quality 3
```

The camera starts in free flight. Move sideways with **A** and **D** to see a neighbouring sphere slide across the silver one. Press **G** to cycle quality. At Medium the deck reflects the sky. At High and Ultra the stands and their illuminated rings appear in the deck too.

To package the same level for the browser, install the `wasm32-unknown-unknown` Rust target and run the following command.

```sh
python3 build.py --level reflections.scw --title "Reflections" --out dist/reflections.html
```

## Adjust a material

The spheres use a metalness of 0.94. From left to right, their roughness values are 0.10, 0.18 and 0.45. Try changing the deck's roughness from 0.19 to 0.35, then regenerate the level. Reflections soften and the sky contributes more. For wet stone, keep metalness at zero and lower roughness. The reflection is strongest at a grazing angle.

## What the renderer can see

The [composite shader](../shaders/composite.frag) traces one reflected ray for nearby glossy pixels. It samples the existing depth and HDR lighting buffers before fog, bloom and temporal accumulation. A valid hit replaces the corresponding share of sky lighting. The lake keeps its separate planar reflection.

| Quality | Screen-space depth samples per ray | Maximum ray length |
|---|---|---|
| Low and Medium | Disabled | — |
| High | Up to 11 steps and 4 refinements | 33 m |
| Ultra | Up to 18 steps and 5 refinements | 54 m |

Only the frontmost visible surfaces are available. Thin geometry can be missed, and hidden or off-screen objects can disappear from a reflection. Hits fade toward the screen edge and at long distances. The shader uses the sky when it cannot find a reliable hit. Reflections are single bounce, so a mirror inside another mirror cannot show a second reflected scene.
