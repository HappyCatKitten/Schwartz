# Native Windows x64 player

The [Windows host](../native/windows) runs the same Rust engine, levels and shaders as the Linux player. It uses Win32 for the window and input, WGL for OpenGL 3.3 core and optional WinMM for stereo audio. The player runs directly from an executable. Packaging a game needs no editor.

**Test status.** The x64 GNU build ran under Wine on Linux, including offscreen GPU rendering, interactive windows, audio and streamed geometry. Physical Windows hardware, Windows display drivers and the MSVC build remain unverified.

## Build a playable game on Windows

Use x64 Rust, Cargo, a matching linker and Python 3.11 or newer for the packager. Run these PowerShell commands in the repository root.

```powershell
python build.py --game games/highline/game.toml --native-only --native dist/Highline.exe
.\dist\Highline.exe --version
.\dist\Highline.exe --modules
.\dist\Highline.exe
```

Highline embeds its level and selects gameplay, physics and the renderer. It needs no WebP library. Click the window to look around. Move with WASD, jump with Space and use P to pause. F11 toggles borderless fullscreen on the current monitor. Escape releases the pointer and pauses. A second Escape closes the game. Use `--help` for controls and flags included in the build.

To load arbitrary levels or models instead of bundling one game, build just the modules you need. This example includes OBJ and GLB loading, virtual geometry and occlusion.

```powershell
cargo build --locked --release --no-default-features --features desktop,levels,models,virtual_geometry,occlusion --bin schwartz-player
$player = ".\target\release\schwartz-player.exe"
& $player --level games/highline/mini.scw --headless --size 640x360 --frames 12 --capture highline.ppm
& $player --level games/windward/windward.scw --virtual 0=games/windward/headland.scmesh --virtual 1=games/windward/outcrop.scmesh
```

`--headless` creates a hidden Win32 window and renders the final image into an RGBA8 framebuffer. It still requires a desktop session with a driver exposing `WGL_ARB_create_context` and OpenGL 3.3 core. A basic display driver or service session may fail this check. `--capture` writes a binary PPM. Headless frames use a fixed simulation step and omit the HUD. The separate `mesh_replay` benchmark also needs OpenGL 4.5 or `ARB_clip_control`. Normal play does not load its entry points.

## Optional photographic materials and skies

Only `textures` or `skies` bring in the static WebP decoder. The `showcase` feature enables both. The test build used the unmodified [libwebp 1.5.0 source archive](https://archive.ubuntu.com/ubuntu/pool/main/libw/libwebp/libwebp_1.5.0.orig.tar.gz), SHA-256 `7d6fab70cf844bf6769077bd5d7a74893f8ffd4dfb42861745750c63c2a5c92c`. Extract it outside the repository. No third-party Rust crates are needed.

With a Visual Studio x64 C++ toolchain, CMake and the Rust MSVC target, use the matching Release archive `libwebpdecoder.lib`. Adjust the source path for the extracted directory.

```powershell
cmake -S ..\libwebp-1.5.0 -B target\webp-msvc -A x64 -DBUILD_SHARED_LIBS=OFF -DWEBP_USE_THREAD=OFF
cmake --build target\webp-msvc --config Release --target webpdecoder
$env:CARGO_ENCODED_RUSTFLAGS = "-Lnative=$((Resolve-Path .\target\webp-msvc\Release).Path)"
cargo build --locked --release --features desktop,showcase --bin schwartz-player
.\target\release\schwartz-player.exe --scene relay
.\target\release\schwartz-player.exe --licenses | Set-Content -Encoding utf8 .\target\release\THIRD-PARTY-NOTICES.txt
```

The flag supplies a library search path for the current PowerShell session. Clear it with `Remove-Item Env:CARGO_ENCODED_RUSTFLAGS` when done.

**Redistribution.** Ship the decoder copyright, conditions and disclaimer with binaries containing the decoder. `--licenses` prints the [embedded notices](../native/windows/webp_notice.rs), including the patent grant from the tested source package. Include that output in the package or copy upstream `COPYING` and `PATENTS` into the accompanying materials. If changing the linked source, check its notices too. The [game assets](assets.md) have separate credits.

## Cross-build from Linux

Use the Rust standard library matching your compiler for `x86_64-pc-windows-gnu`, MinGW-w64 GCC and binutils. The following commands use the POSIX-threaded GCC driver. On systems with a different MinGW driver name, change the linker variable accordingly.

```sh
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
python3 build.py --game games/highline/game.toml --native-only \
  --native-target x86_64-pc-windows-gnu --native dist/Highline.exe

cargo build --locked --release --no-default-features --target x86_64-pc-windows-gnu \
  --features desktop,levels,models,virtual_geometry,occlusion --bin schwartz-player
win=target/x86_64-pc-windows-gnu/release/schwartz-player.exe
x86_64-w64-mingw32-objdump -p "$win" | grep 'DLL Name'
```

Setting `CARGO_BUILD_TARGET=x86_64-pc-windows-gnu` for the invocation is another way to select the target with `--native-only`. For a textured game, build the static decoder archive `libwebpdecoder.a` with the same cross toolchain before running Cargo.

```sh
cmake -S ../libwebp-1.5.0 -B target/webp-gnu -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
  -DCMAKE_C_COMPILER="$CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER" \
  -DCMAKE_AR="$(command -v x86_64-w64-mingw32-ar)" \
  -DCMAKE_RANLIB="$(command -v x86_64-w64-mingw32-ranlib)" \
  -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres \
  -DWEBP_USE_THREAD=OFF -DBUILD_SHARED_LIBS=OFF \
  -DWEBP_BUILD_CWEBP=OFF -DWEBP_BUILD_DWEBP=OFF -DWEBP_BUILD_ANIM_UTILS=OFF \
  -DWEBP_BUILD_EXTRAS=OFF -DWEBP_BUILD_GIF2WEBP=OFF -DWEBP_BUILD_IMG2WEBP=OFF \
  -DWEBP_BUILD_VWEBP=OFF -DWEBP_BUILD_WEBPMUX=OFF -DWEBP_BUILD_WEBPINFO=OFF
cmake --build target/webp-gnu --target webpdecoder --parallel 3
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-Lnative=$PWD/target/webp-gnu"
cargo build --locked --release --target x86_64-pc-windows-gnu --all-features --bin schwartz-player
wine "$win" --licenses > target/x86_64-pc-windows-gnu/release/THIRD-PARTY-NOTICES.txt

python3 build.py --game games/windward/game.toml --native-only --stream \
  --native-target x86_64-pc-windows-gnu --native dist/Windward.exe
```

Use a path without spaces for the shell `RUSTFLAGS` example. With `--stream`, keep the generated `mesh-*.scmesh` files beside `Windward.exe`. The player resolves them relative to its own location. Omitting `--stream` embeds the packs. Include the WebP notices in either case.

## Verify the build

On Windows run the standard tests, then the driver test. The second command creates, reads and destroys two different WGL outputs on the same thread. Adjust the features to match your game.

```powershell
cargo test --locked --features desktop,levels,gameplay --bin schwartz-player
cargo test --locked --features desktop,levels,gameplay --bin schwartz-player -- --ignored --test-threads=1
python tests/windows_player.py .\dist\Highline.exe --out target\windows-check --interactive
```

The [smoke test](../tests/windows_player.py) checks the PE architecture, module list, invalid-size diagnostic, decoder notices when present, frame dimensions, draw and triangle counts and pixel variation. Each run needs a fresh output directory for its captures and `report.json`. `--interactive` also renders six muted windowed frames. `--scene windward` checks both streamed models and rejects geometry faults.

For a Linux comparison build with the same features on both targets. Use the same graphics driver on both sides when setting a strict pixel tolerance. This example uses Mesa software rendering in an isolated virtual display. It assumes the minimal player from the first Linux commands. The textured build replaces the same Cargo output path.

```sh
features=desktop,levels,models,virtual_geometry,occlusion
cargo build --locked --release --features "$features" --bin schwartz-player
cargo build --locked --release --features "$features" --bin schwartz-player --target x86_64-pc-windows-gnu
LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe xvfb-run -a \
  python3 tests/windows_player.py "$win" --runner wine --scene windward \
    --reference target/release/schwartz-player --max-error 1 --out target/windows-windward
```

Use `--scene highline` for the smaller level, or `--scene relay` with matching `--all-features` players. The comparison always checks draw and visible triangle counts. Omit `--max-error` to record differences without enforcing a channel threshold on different drivers.

## Local verification results

The GNU x64 release builds used Rust 1.99.1 and MinGW-w64 GCC 13. The small player above was 743,424 bytes. A packaged, playable Highline was 793,600 bytes including its level. The all-feature player was 6,275,584 bytes with static WebP and imported only Windows system DLLs. A streamed Windward package loaded both adjacent geometry files from a different working directory.

The Windows executable ran under Wine 10. The Linux reference used EGL. Both rendered 12 frames at 640 × 360, quality 2 and 100% scale. Differences below are absolute RGB channel values on a 0–255 scale across 691,200 channels per scene.

| Scene | Matched graphics driver | Draws | Visible triangles | Mean difference | Maximum |
| --- | --- | ---: | ---: | ---: | ---: |
| Highline | Mesa llvmpipe | 14 | 60,904 | 0.10112 | 1 |
| Windward | Mesa llvmpipe | 127 | 200,422 | 0.06487 | 1 |
| Sunken Relay | Mesa Zink on AMD Radeon / RADV | 104 | 469,430 | 0.04898 | 1 |
| Sunken Relay | Mesa llvmpipe | 104 | 469,430 | 0.07372 | 4 |

In the software Relay run just six of 691,200 channels differed by more than one step. Use `--max-error 4` to repeat that check with this stack. Windward reached 158 resident pages after reading 1,629,460 bytes with zero faults. The separate GPU test verified all 921,600 pixels. An indexed triangle replay counted 115,200 passing samples. These measurements check rendering correctness. They do not predict frame rates on Windows.

The interactive Wine run used llvmpipe under Xvfb. It exercised the HUD, pause and resume, a quality change, fullscreen and restoration, pointer capture, free flight and clean exit. A separate WinMM run produced nonzero stereo PCM at 48 kHz through a private virtual audio output. Physical display presentation and speaker quality still need an on-device test.
