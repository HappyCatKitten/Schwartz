# Afterimage

[Open the station](https://happycatkitten.github.io/Schwartz/#demo/afterimage/1) · [Compare the clock in motion](https://happycatkitten.github.io/Schwartz/#upgrades/14)

In Concourse, look below the platform at the reflection of the illuminated station clock. Press **A** to use a conventional screen trace or **B** for the [hierarchical trace](../../docs/hierarchical_reflections.md). Each switch freezes the camera and restarts the same sampling sequence. WebGL 2 offers the standard trace. The recorded comparison plays on either renderer.

**Space** starts or pauses a 32-second camera tour. Use the arrow keys to visit Concourse, Arrival, Meridian and Terminal. **F** toggles fullscreen.

## Build and capture

Run these commands at the repository root with the usual Rust and Wasm build tools. The tests use Node, Playwright and Chromium with WebGPU. The video recorder also requires FFmpeg with libx264. To select a Chromium binary, set `CHROME_BIN`. Use an empty path for the video output.

```sh
python3 examples/afterimage/pack.py dist/Afterimage.html
node tests/afterimage_web.mjs dist/Afterimage.html --hardware --save=dist/station
node examples/showcase/record.mjs dist/Afterimage.html dist/14-station.mp4 1280 60 \
  'view=1&backend=webgpu&trace=standard' 'view=1&backend=webgpu&trace=hierarchical'
```

The [scene generator](generate.rs) builds 17 meshes and 96 actors in Rust. It writes the train, station, passengers and tracks together into a level. The player runs offline with all assets included. One build produced a 236,252-byte Wasm module and a 1,795,054-byte HTML file.

The stills use 24 samples per method at 1920 × 1080. On AMD RDNA 2 both Concourse captures used 189,532 triangles and identical camera, clock and lighting settings. The mean absolute red-channel difference near the reflected dial was 10.76 levels out of 255. In the corresponding crop of the directly visible clock it was 0.20. These measure how much the images changed. The [thin-bar test](../../tests/hierarchical_reflections.mjs) provides known hit locations for measuring tracing accuracy.

For the eight-second clip, two instances advance by the same fixed step. The recorder checks both cameras and clocks at every frame. It places each pair of 1280 × 720 images in a single 1280 × 1440 frame. The gallery splits that frame at the slider, so a dropped video frame can never put the two views out of sync. Offline capture at 60 fps does not measure live rendering speed.
