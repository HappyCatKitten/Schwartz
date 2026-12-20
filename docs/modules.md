# Choose the engine your game needs

**Start with a game manifest.** A standalone player provides its host and renderer. Schwartz reads your level or model and adds only its required loader and geometry features. Everything else is your choice.

```toml
[game]
title = "Highline"
level = "mini.scw"
objective = "Collect all three cyan cells, then enter the orange gate."

[engine]
modules = ["gameplay"]
```

```sh
python3 build.py --game games/highline/game.toml --explain
python3 build.py --game games/highline/game.toml --compact \
  --out dist/highline.html --sdk dist/highline.mjs --native dist/highline \
  --report dist/highline.json
```

For larger models, the [offline cooker](cook.md) turns an existing level or static model into a base level, mesh pages, optional streamed cells and a manifest. The same manifest can target an embedded or streamed build.

The manifest paths are relative to the manifest. Command-line paths are relative to your working directory. Supply `model = "prop.glb"` in place of `level` to view a static model. `--model` or `--level` on the command line replaces the manifest's asset. `--title` and `--objective` override the text.

### What gets included

- `--explain` prints a short path to every module. `--plan` emits JSON. Both work without Rust, make no build and can save the plan with `--report`.
- `--materials file.json` or `materials = "file.json"` in `[game]` compiles an optional [material graph](materials.md) for custom mesh styles 16–31. It adds no runtime module.
- `--modules` **replaces** the selection. For example, `--modules gameplay,shadows` keeps the player and adds shadows. To request just the base viewer in a manifest, set `modules = []`. With no module field a level manifest defaults to gameplay and a model manifest defaults to viewing.
- To enforce a policy, put `exclude = ["textures", "worlds", "audio"]` under `[engine]`. If a level, a directly requested feature or a dependency would add one of these, the build fails and prints a dependency path. Command-line overrides still respect this list.
- A `.scw` file always needs `levels`. Terrain types with hills, the special mountain range and brush strokes require `terrain`. Authored rock and plant actors require `scans` and `flora` respectively. Custom meshes are already embedded in the level, so loading them needs no model parser. Gameplay, sound, water and visual effects remain opt-in. A graphical player built without `water` disables swimming and splash ambience along with the water surface.
- A direct `--level` or `--model` without a game file or module selection uses a richer preview preset. Running `build.py` without any selection packages the showcase. These defaults are for the standalone player. Cargo library defaults are empty.
- `--compact` embeds gzip-compressed Wasm and level data, decoded once by the platform. WebP layers stay in their original form. Omit the flag if the target has no `DecompressionStream`. `--small` changes the compiler optimization goal to size. `--scalar` disables explicit Wasm SIMD. Use `--skip-build` to iterate on the host with an existing matching Wasm binary. It checks the feature set, compiler flags, Rust source, shaders and packed rocks. Rebuild normally after changing the Rust toolchain.
- `--sdk-only --sdk file.mjs` omits the HTML shell. Specifying a level or model embeds it into the SDK, and `createEngine(canvas)` starts in that asset. Omit the asset for a reusable library. `--native-only --native path` skips Wasm and requires no Wasm target. Native adds `desktop`.
- `--sdk-only --modules physics --sdk simulation.mjs` uses a standalone, import-free Wasm module. Its `PhysicsWorld.create()` works in a worker or Node with no canvas. To run both a renderer and a separate simulation through the same instance, explicitly request `renderer,physics`, then use `new PhysicsWorld(engine.api)`. A headless SDK and graphical native host need separate build commands.
- Use `--sdk-only --modules jobs --sdk jobs.mjs` for standalone range reads in browser workers. Add `jobs` to a graphical game to put streamed geometry, regions and texture reads on a shared queue.
- Use `--sdk-only --modules audio --sdk audio.mjs` to get only the [standalone mixer](audio.md#standalone-webassembly-mixer). A selection of `audio,physics` provides both `Mixer` and `PhysicsWorld`. These SDKs need no canvas, device, world or audio context at import time. Use `renderer,audio` for the integrated Web Audio player.

### How it works

The [Cargo feature graph](../Cargo.toml) is the source of truth. The [crate root](../src/lib.rs) removes disabled subsystems at compile time. The [build script](../build.rs) specializes the shader sources. The [packager](../build.py) resolves the same graph for JavaScript, the controls and embedded assets. At launch the engine builds its selected programs and targets and uploads meshes referenced by the scene. The full showcase intentionally includes all four example worlds and their shared assets.

Highline resolves to seven web modules. With `gameplay` selected, its graph is

```text
gameplay ── physics ── scene
level file ── levels ── scene, geometry
player ── renderer ── scene, geometry, culling
```

Shared dependencies are compiled and initialized once per engine instance. Selecting a feature makes its API available in Rust. Link-time optimization may still remove unused code. `schwartz::MODULES`, the SDK's `modules` and native `--modules` show the resolved selection. `engine.resources()` reports actual GPU handles and the byte length of Wasm linear memory. That length includes stack, heap and unused capacity. It excludes JavaScript, browser, driver and GPU memory.

### Module reference

The core exports `math` and `noise`. No external Rust crates are needed.

| Cargo feature | Direct dependencies | Provides |
| --- | --- | --- |
| `lifecycle` | — | Rust module factories, ordered startup, update, reverse shutdown and rollback |
| `geometry` | — | Indexed meshes, primitives, vertex contract |
| `scene` | — | Camera, actors, materials, settings, flat floor or void |
| `culling` | — | Spatially sorted bounds, grouped rejection and SIMD paths |
| `partition` | scene | [World packs, cell streaming, sparse edits and distant proxies](partition.md) |
| `city_stream` | partition, instancing, surfaces | [City-scale mesh, placement and PBR texture streaming](city_stream.md) |
| `occlusion` | renderer | [Current-frame visibility behind opaque boxes](occlusion.md) |
| `clusters` | geometry, culling | [Build, decode and select mesh pages](clusters.md) |
| `virtual_geometry` | renderer, clusters | [Bounded GPU cache, network range reads and fallback meshes](virtual_geometry.md) |
| `geometry_views` | virtual_geometry | [Request detail for mirrors, shadows and probes](virtual_geometry.md#share-detail-across-views) |
| `gpu_geometry` | virtual_geometry, webgpu | [GPU visibility, detail selection and indexed indirect draws](gpu_geometry.md) |
| `geometry_residency` | gpu_geometry | [Keep page tables on the GPU and update changed placements](gpu_geometry.md#retained-page-tables) |
| `geometry_feedback` | gpu_geometry | [Use GPU visibility to prioritize missing pages](gpu_geometry.md) |
| `geometry_traversal` | geometry_feedback | [Search the full page hierarchy on the GPU](gpu_geometry.md#gpu-traversal-of-the-full-hierarchy) |
| `visibility_buffer` | gpu_geometry | [Resolve the material of the visible triangle](visibility_buffer.md) |
| `visibility_batching` | visibility_buffer | [Pack visible page ranges into one WebGPU hardware draw](visibility_buffer.md#optional-hardware-batching) |
| `microtriangles` | visibility_buffer | [Experimental compute rasterization for tiny triangles](microtriangles.md) |
| `radiance` | renderer | [Diffuse bounce and reflections from a nearby 3D grid](radiance.md) |
| `radiance_stream` | radiance | [Move near and far lighting regions with the camera](../benchmarks/Lighting/volume.md) |
| `ray_mesh` | — | [Build and query a triangle hierarchy in Rust](triangle_trace.md) |
| `triangle_trace` | webgpu, ray_mesh | [Trace secondary rays on WebGPU and support browser query batches](triangle_trace.md) |
| `surface_cache` | radiance, indirect | [GPU screen probes, relit surface cards and off-camera reflection rays](surface_cache.md) |
| `layered_cards` | surface_cache | [Keep a second surface at thin panels and corners](layered_cards.md) |
| `card_occluders` | surface_cache | [Trace moving opaque boxes against the captured world](card_occluders.md) |
| `card_guides` | surface_cache | [Importance sample compact emitters](card_guides.md) |
| `adaptive_probes` | surface_cache | [Add extra diffuse samples on thin surfaces missed by regular probes](adaptive_probes.md) |
| `radiosity` | surface_cache | [One to four extra diffuse transfers between captured surfaces](radiosity.md) |
| `transport_links` | radiosity, webgpu | [Reuse ray hits to update diffuse lighting as lamps move](transport_links.md) |
| `shadow_pages` | shadows | [Cached fine shadows in tiles](shadow_pages.md) |
| `stable_sun` | shadow_pages | [Two sun shadow levels and local caster edits](stable_sun.md) |
| `shadow_feedback` | webgpu, shadow_pages | [Use visible surfaces to choose shadow tiles](shadow_pages.md) |
| `upscale` | taa | [Display-resolution temporal history and reprojection](upscale.md) |
| `cinematic` | upscale, bloom | [Combined shutter, lens blur and glare](../examples/neon/README.md) |
| `physics` | scene | Fixed-step rigid bodies, collision tests, contacts and spatial queries |
| `constraints` | physics | [Joints, impact breakage, raycasts, suspension, cloth](constraints.md) and optional JavaScript bindings |
| `stream_budget` | renderer | [Shared memory, work and transfer limits for streaming caches](stream_budget.md) |
| `profiling` | renderer | [Bounded browser frame records and game-specific limits](budgets.md) for time and streaming residency |
| `jobs` | — | [Priority jobs and cancellation](jobs.md) for native threads, cooperative tasks and streamed data in web workers |
| `delivery` | jobs, renderer | [Prefetch, share, cancel, retry and decode streamed pages](delivery.md) |
| `checkpoint` | gameplay, partition | [Versioned game saves](checkpoint.md) with physics, user data and unloaded region edits |
| `multiplayer` | — | [Authoritative simulation and prediction](multiplayer.md) with a [Wasm client and server](multiplayer-web.md) |
| `navigation` | — | [A* routing, waypoint following and disc contact prediction](navigation.md) with a headless Wasm SDK |
| `chaos` | gameplay, constraints | [Unreal body and joint import](chaos.md), simulated by Schwartz in the game physics world |
| `chaos_capsules` | chaos | Capsule contacts and ray queries for rigid bodies and [ragdolls](chaos-ragdoll.md) |
| `chaos_limits` | chaos | Twist stops, swing cones, [velocity motors](chaos-motors.md) and joint-angle telemetry |
| `chaos_sliders` | chaos | [Single-axis slider joints](chaos-sliders.md) with finite or free travel |
| `chaos_character` | chaos | [Imported walking controller](chaos-character.md) with capsule dimensions, eye height, gravity, step and slope settings |
| `chaos_channels` | chaos | [Collision masks, pair exclusions, overlaps and traces](chaos-channels.md) |
| `chaos_heightfield` | chaos | Collision with an imported Landscape for suspension, rigid bodies, cloth and ray queries |
| `chaos_vehicles` | chaos | [Imported four-wheel vehicles](chaos-vehicles.md), driving, telemetry and follow camera |
| `chaos_fields` | chaos | [Radial forces and triggered impulses](chaos.md) |
| `chaos_cloth` | chaos, geometry | [Imported cloth](chaos.md), triangle constraints, pins and streamed render meshes |
| `physics_api` | physics | Raw simulation exports on Wasm, enabled by the physics SDK |
| `gameplay` | physics | Player movement, projectiles, simple actions, scoring, event flags and goals |
| `levels` | scene, geometry | SCWORLD v1 encoding, validation and loading |
| `models` | levels | [OBJ and binary glTF](models.md) import, including animated GLB when combined with `animation` |
| `animation` | geometry | [Skeletons, playback, blending, CPU skinning and IK](animation.md). Add `constraints` for foot planting and ragdolls |
| `audio` | — | [Stereo mixing, wall occlusion and a bounded PCM stream](audio.md). Runs independently or inside the player |
| `terrain` | scene, geometry | Height fields, brushes, adaptive landscape geometry |
| `flora` | terrain | Procedural plant geometry and deterministic scatter |
| `scans` | geometry | Three rock assets, three detail levels each |
| `worlds` | terrain, flora, scans | Sunken Relay, Red Canyon, Physics Range and Aurora Run |
| `wildlife` | animation, worlds | Skinned alpine flock |
| `webgpu` | renderer | [WebGPU and automatic WebGL 2 fallback](webgpu.md). Check `webgpu_unsupported` in the build plan |
| `render_graph` | webgpu | [Reuse compatible render targets across non-overlapping passes](render_graph.md) |
| `renderer` | scene, geometry, culling | Camera, instancing, deferred surfaces, lighting and tone mapping |
| `textures` | renderer | Seven photographic surface pairs |
| `surfaces` | renderer | [UV materials, filtered normals, decals and lightmaps](surfaces.md) |
| `instancing` | renderer, levels | Instance buffers for repeated models |
| `landscapes` | surfaces | Painted terrain layers, image-based lighting and sky |
| `canopy` | landscapes | [Leaf transmission, cutout coverage and wind](air_and_foliage.md#imported-plants) |
| `ocean` | water | Wave displacement, foam and shallow-water attenuation |
| `swell` | ocean | [Gerstner waves with matching CPU and shader sampling](swell.md) |
| `buoyancy` | swell | [Float a boat on the sampled surface and generate a wake](buoyancy.md) |
| `texture_stream` | none | [Tiled RGBA8 cooking and bounded residency](texture_stream.md). Add `renderer` for UV demand, GPU page tables and page uploads. |
| `material_tiles` | texture_stream | [Stream colour, normal, mask and emission together](texture_stream.md#synchronized-material-tiles) |
| `finishes` | renderer | Procedural plaster, limestone, patina and sandstone using [negative texture layers](actors.md) |
| `skies` | renderer | Two photographic skies |
| `water` | renderer | Lake, planar reflection and ripples |
| `weather` | water, particles | [Controllable rain, clouds, wind, wet pavement and mist](weather.md) |
| `storm_sky` | weather | [Volumetric cloud layer, shifting shadows and scripted forked lightning](storm_sky.md) |
| `probes` | renderer | [Cached local scene reflections](local_lighting.md) centred on a moving actor |
| `contact_shadows` | renderer | [Near-ground occlusion](local_lighting.md) for marked bodies and wheels |
| `tiled_lights` | webgpu, spotlights | [Per-tile direct lights, falloff and axial candela profiles](tiled_lights.md) |
| `spotlights` | renderer | [Soft cone lights](local_lighting.md) for surfaces, rain and mist |
| `rect_lights` | spotlights, shadows | [Rectangular emitters and soft local shadows](local_lighting.md#rectangular-emitters) |
| `local_shadows` | rect_lights | [Budget point and spot shadows and filter panel edges](../benchmarks/LocalShadows/README.md) |
| `coatings` | renderer | [Paint and tinted glazing](local_lighting.md) with object-space detail and optional rain beads |
| `material_layers` | renderer | [Clear coat, wet films, brushed highlights, masks and detail normals](material_layers.md) |
| `transmission` | renderer | [Refractive glass](transmission.md) with angular reflections, absorption and overlapping panes |
| `shadows` | renderer | Cached static cascades and moving shadow map |
| `receiver_plane` | shadows | Correct each sun shadow filter sample for the local receiver slope on WebGL 2 and WebGPU |
| `indirect` | renderer | Screen-space ambient occlusion and secondary light approximation |
| `horizon_ao` | indirect | [Near-field ambient occlusion and bent normals](horizon_ao.md) |
| `reflections` | renderer | Screen-space reflections on glossy surfaces |
| `hierarchical_reflections` | webgpu, reflections | [Trace thin reflective features in a depth pyramid](hierarchical_reflections.md) |
| `reflection_maps` | reflections | Up to eight box-projected HDR captures. Load SCRE bytes with `setReflectionMaps(bytes, gain = 1)` or `--reflection-maps file.scre`. Pass `null` to clear. |
| `volumetrics` | renderer | Light shafts and atmospheric scattering |
| `aerial` | volumetrics | [Height-dependent molecular and aerosol scattering](air_and_foliage.md#light-in-the-atmosphere) |
| `stellar` | renderer | [Finite stars, plasma, photovoltaic coatings and a deep-space sky](../examples/dyson/README.md#the-stellar-module) |
| `satellite` | stellar | [An ocean moon with clouds, night lights, atmospheric scattering and eclipse depth](../examples/dyson/README.md#an-eclipse-in-real-time) |
| `plumes` | stellar, spotlights | [Luminous exhaust volumes for narrow spotlights](../examples/dyson/README.md#engine-exhaust) |
| `particles` | renderer | GPU particle pass |
| `bloom` | renderer | Bright-pass bloom |
| `exposure` | renderer | [GPU metering, camera adaptation and three-band film colour](exposure.md) |
| `taa` | renderer | Temporal anti-aliasing and history buffers |
| `desktop` | renderer | Linux X11, GLX, EGL and [Windows Win32/WGL](windows.md) hosts |
| `mesh_replay` | desktop | Low-level indexed draw benchmark |
| `showcase` | See Cargo.toml | Full graphical games, including sample worlds, audio and effects |

`lifecycle` is a Rust API for a game's own systems. `desktop` and `mesh_replay` are native targets. These three flags are not web packager selections. The JavaScript adapter for named actors is a separate, optional source import. Its absence costs zero bytes.

### Build a library without a player

```toml
[dependencies]
schwartz = { path = "../Schwartz", default-features = false, features = ["physics"] }
```

Cargo combines features enabled for the same crate across a build. If the same workspace also builds the showcase, check your exact product with `cargo tree -e features -i schwartz` and invoke a separate build for the small executable.

Use [a self-contained Rust game](../examples/headless/README.md) to see this in practice. For startup of your own systems, follow the [lifecycle guide](lifecycle.md). Its registry starts only requested factories after verifying the graph. Use Cargo features as well to remove unused factories from the binary.

### Verify isolation

```sh
python3 tools/check_modules.py --plan-only
python3 tools/check_modules.py --extended --cargo --compact
python3 tools/check_modules.py --small --scalar
```

Only the latter two commands need Cargo, the Wasm target and Node.js 20+. They check binary exports, shader presence, asset inclusion, initialization, cancellation and cleanup in real Wasm with a recording graphics host. A browser or native host is needed to compile GLSL and check pixels. For a build-specific audit, generate `demo.html`, `demo.mjs` and `demo.json` with the same stem, then run `node tools/audit.mjs demo`. The audit expects a graphical SDK with its matching player or a headless SDK.

### Build products and shared targets

The crate builds as a normal Rust library, so separate games keep separate feature-specific library filenames even when they share a Cargo target directory. The packager requests a Wasm dynamic library explicitly and separates its build directories by target, module selection, flags and any native game that needs to be embedded. A browser game reuses the same engine binary across maps with matching features. Standalone HTML, SDK and Linux outputs belong at distinct paths.

For raw Wasm diagnostics outside the packager, run

```sh
cargo rustc --release --lib --crate-type cdylib --target wasm32-unknown-unknown --features showcase
node tools/profile.mjs target/wasm32-unknown-unknown/release/schwartz.wasm
```

The diagnostic host records CPU work and stubs the graphics imports. Use the actual browser or Linux player to measure rendering.
