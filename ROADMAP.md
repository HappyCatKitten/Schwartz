# Schwartz engine checklist

The runtime is written in Rust and targets the browser and Linux. Every system should be optional, explain its dependencies and have a working example or test. The scope is a game runtime and the command-line tools needed to build games. An editor is outside this project.

**Working** means the named capability has run in a game or test. **Partial** means some pieces work. **In progress** means integration or validation is underway. **Planned** means the scope is defined and still needs an implementation. The descriptions spell out the limits of each claim.

## Graphics and large worlds

| # | System | Current evidence | Next acceptance check |
| --- | --- | --- | --- |
| 1 | Virtual geometry | Working for static and rigid meshes. [Windward](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Windward.html) rendered the same 1,296,000 pixels offline and over HTTP. [Measurements](benchmarks/Geometry/README.md) include frame times and silhouette errors. | Move selection and draw generation onto the GPU. Improve shadow and reflection detail. |
| 2 | Global illumination and reflections | Working over a local volume. [Afterglow](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Afterglow.html) passed hidden-source tests in a dark room on Linux and WebGL 2. [Scope and tests](docs/radiance.md). | Extend beyond the 24 m field and improve thin surfaces, specular resolution and moving-camera cost. |
| 3 | Virtual shadow maps | Working for one directional sun. [Sundial](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Sundial.html) kept 44 warm tiles while a moving shadow crossed the floor. [Analytic coverage error](benchmarks/Rendering/README.md) fell from 45.5 to 17.9 percentage points in the starting view. [Scope](docs/shadow_pages.md). | Expand resolution levels and support local lights. |
| 4 | Temporal super resolution | Working for camera and rigid motion. [Slipstream](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Slipstream.html) runs at 50–100% with display-resolution history and reprojection for seven vehicle parts. Passed [browser checks](benchmarks/Temporal/upscale-web.json) and a 75% [supersampling comparison](docs/upscale.md). | Improve animated deformation, transparency and specular stability at lower scales. |
| 5 | World partition and distant proxies | Working for static scenery. [Meridian](https://github.com/HappyCatKitten/Schwartz/releases/download/v0.1.0/Meridian.html) streams a 575-cell city, supports persistent edits and switches nearby collision geometry with the visible cells. [Browser and Linux results](benchmarks/Partition/README.md) include a 1.28 km browser flight with ten resident detail cells at peak. | Add moving-actor handoff between cells and camera-relative precision for very large coordinates. |
| 6 | Occlusion culling | Working for rigid geometry hidden by solid box actors. [Browser](benchmarks/Occlusion/browser.json) and [Linux](docs/occlusion.md) image checks match the unculled views through a narrow slit and across camera and object motion. | Extend occluders to suitable opaque custom geometry and measure scene-level GPU savings. |
| 7 | Texture streaming | Working for one streamed RGBA8 material. [Texture paging](docs/texture_stream.md) pins a fallback and requests detail in bounded HTTP ranges. The [129-view pan](benchmarks/Texture/README.md) held ten tiles. In the first 640 × 360 view, 17 of 85 tiles reproduced the embedded image on WebGL 2. | Support simultaneous materials and compressed GPU formats. Improve UV estimates for complex meshes. |
| 8 | Weather, clouds, water and particles | Working. [Weather](docs/weather.md) drives wind, cloud cover, light falloff, road film, rain and locally lit mist. [Nightshift](docs/nightshift.md) blends between three conditions, with [browser tests](tests/nightshift_web.mjs) for interrupted changes and moving reflections. | Add shelter, runoff and particle collisions with moving objects. Test browser power use across more devices. |

## Building games

| # | System | Current evidence | Next acceptance check |
| --- | --- | --- | --- |
| 9 | Physics and destruction | Working for [breakable joints, raycast suspension and cloth](docs/constraints.md). Tested on Rust and [WebAssembly](tests/constraints.mjs) with a 1,200 kg vehicle, a cable snapping under load and a 1,230-point sheet. | Add fracture of solid meshes, swept tyre volumes and two-way cloth contacts. |
| 10 | Character animation | Working for [animated GLB skeletons](docs/models.md#animated-glb), independent clip channels, [two-bone IK, planted feet and ragdolls](docs/animation.md). Rust tests cover pose blending, moving supports and recovery from physics. | Move skinning to the GPU, support facial morphs and add animation retargeting between rigs. |
| 11 | Navigation and AI | Working for [directed waypoint graphs](docs/navigation.md). Rust and [Wasm tests](tests/navigation.mjs) route around a closure, wait when cut off and resume after reopening. Includes moving disc contact prediction. | Build a navigation mesh from level geometry and add local steering for dense groups. |
| 12 | Multiplayer | Working for a local [authoritative server and two clients](docs/multiplayer.md). [UDP](examples/multiplayer.rs) and [browser workers](tests/multiplayer_web.mjs) reached matching positions with dropped inputs. Includes command replay, interpolation and corrections. | Add application authentication, a production transport and relevancy filtering for large worlds. |
| 13 | Spatial audio and music | Working for [wall occlusion and streamed stereo audio](docs/audio.md) through Web Audio and the native mixer. [Tests](tests/audio_signal.rs) measure attenuation and playback continuity. The [allocation check](tests/audio_alloc.rs) covers 384 callbacks. | Support diffraction, sample-rate conversion, mixing from compressed sources and per-room propagation. |
| 14 | Saving and world state | Working for [portable checkpoints](docs/checkpoint.md) with player state, projectiles, rigid bodies, joints, cloth and edits in unloaded regions. A [cross-target fixture](tests/checkpoint_portable/run.py) runs in both directions. | Add migrations for older game schemas, save-slot management and selective object restoration. |
| 15 | Input and accessible UI | Working for the [browser player](docs/controls.md). Keyboard remapping, focus handling and preferences pass reload tests. Reduced motion removes up to 19 mm of cosmetic bob without changing simulation checkpoints. | Add gamepad remapping, configurable touch layout and native keyboard remapping. |

## Performance and platforms

| # | System | Current evidence | Next acceptance check |
| --- | --- | --- | --- |
| 16 | Background jobs | Working for [priority queues](docs/jobs.md), native threads and browser workers. [Browser tests](tests/jobs_web.mjs) verify drawing while a range request is held, cancellation and offline reads. | Move mesh and texture decoding to workers. Measure time on the rendering thread under heavy streaming. |
| 17 | Asset preparation | Working for [SCWORLD, OBJ and GLB](docs/cook.md). [Range tests](tests/cook.rs) read individual mesh pages, scenery cells and texture tiles. Embedded and streamed builds matched on each tested renderer. | Add incremental builds, texture conversion and parallel cooking for collections of models. |
| 18 | Profiling and budgets | Working for [manifest budgets and recorded browser frames](docs/budgets.md). [Hardware tests](tests/profile_web.mjs) checked 90 Highline frames, delayed GPU timings and residency for geometry, regions and textures. The CLI rejects over-budget builds and recordings. | Add native GPU timelines, cross-thread markers, capture export in the player and fleet performance checks. |
| 19 | WebGPU | Planned. WebGL 2 is the current browser backend. | Render a scene through WebGPU and verify fallback when unavailable. |
| 20 | Native platforms | Partial. Linux x86-64 uses X11, OpenGL and EGL. | Build and test additional native targets on supported hardware. |

## Reference points

Epic's [Nanite](https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-virtualized-geometry-in-unreal-engine), [Lumen](https://dev.epicgames.com/documentation/en-us/unreal-engine/lumen-global-illumination-and-reflections-in-unreal-engine), [virtual shadow maps](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine), [temporal super resolution](https://dev.epicgames.com/documentation/en-us/unreal-engine/temporal-super-resolution-in-unreal-engine) and [world partition](https://dev.epicgames.com/documentation/en-us/unreal-engine/world-partition-in-unreal-engine) describe the goals that inspired the first five entries. Schwartz uses independent code. A feature name alone does not establish comparable scope, speed or visual quality.

[Engine source guide](README.md) · [Choosing modules](docs/modules.md) · [Game manifest](games/highline/game.toml)
