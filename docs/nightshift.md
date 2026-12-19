# Nightshift

[Download the original v0.1.0 game](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Nightshift.html) · [Gameplay](../examples/lab/night.js) · [Moving parts](../examples/lab/drive.js) · [Circuit generator](../examples/slipstream.rs)

![Nightshift running in WebGL 2](media/nightshift.png)

These captures show the current source, with revised car paint, street furniture, moving reflections and weather transitions. The rebuild below produces this version.

Select **Drive** for a continuous lap with six cameras, or **Gate run** for a one-lap trial. There are twelve checkpoints on a 408.4 m circuit. Each missed checkpoint adds two seconds. A perfect run at 144 km/h takes 10.21 s. Steering moves between three lanes, with a limited lateral speed. This game uses an arcade motion model. It has no tyre-force or crash simulation.

| Action | Control |
| --- | --- |
| Change lanes | A and D, or left and right arrows during a trial |
| Speed up or slow down | W and S, or use the inspector slider |
| Enter or leave the trial | G |
| Restart the trial | R |
| Pause or resume | Space or the on-screen button |
| Change cameras outside a trial | Left and right arrows |
| Compare rain, wet pavement and dry pavement | 1, 2, 3 |
| Toggle inspector or hide the interface | I or H |
| Inspect the car | Drag to orbit and scroll or pinch to zoom |

## Gameplay and engine

JavaScript controls the car, wheels, spill lights, monorail, gates, timing and interface. The renderer consumes the same scene records as the Linux player. The game loop sends new transforms only for the moving parts. Gate scoring interpolates the car's lateral position at the moment it crosses a checkpoint, even if a single frame steps past the line.

Roughness, metal and emissive materials share a deferred lighting pass. [Weather](weather.md) blends rain, drifting cloud, local mist and pavement wetness. A reflected camera shows the underside of the car on the road. The current source adds a [local capture](local_lighting.md) to pick up signs behind the viewer on glossy paint and glass. Screen-space tracing refines the visible detail, while contact shadows follow the body and tyres. Use **Rain**, **Wet** and **Dry** to compare the droplets and puddles.

## Rebuild

From the repository root, run

```sh
mkdir -p dist
cargo run --release --example slipstream --features levels -- dist/night.scw --night
python3 build.py --compact --modules finishes,weather,indirect,upscale,bloom,reflections,contact_shadows,probes,coatings,spotlights \
    --level dist/night.scw --sdk-only --sdk dist/night.mjs
python3 examples/lab/pack.py night dist/night.mjs dist/Nightshift.html
```

Open `dist/Nightshift.html` directly. After editing JavaScript, only the last line is needed. The first command generates the meshes, lamps and camera in a level file. The second packages the renderer and level. The last joins them to the shared [host](../examples/lab/host.js) and game code. The resulting page works offline.

For an interactive **Linux scene viewer**, use the same command with `--native-only --native dist/night` instead of `--sdk-only --sdk dist/night.mjs`, then run `dist/night`. The racing game and its HUD run in the browser.

[![The trial with the chase camera](media/gates.png)](media/gates.png)
