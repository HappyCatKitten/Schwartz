# Linux ARM64 verification

Schwartz builds for `aarch64-unknown-linux-gnu`. The [verification runner](../tests/arm64.py) executes Rust tests, drives a game and can render through OpenGL on an ARM64 Linux system or under QEMU user-mode emulation. It checks each target executable's ELF header for 64-bit little-endian AArch64 before running it.

## What ran

The recorded run used an x86-64 Linux host, Rust 1.99.1, QEMU 10.2.1 with the Cortex-A72 CPU model and an Ubuntu 26.04 ARM64 userspace. ARM64 Mesa 26.0.3 used surfaceless EGL and llvmpipe with LLVM 21.1.8. The engine's native graphics API was OpenGL.

| AArch64 suite | Passed | Coverage |
| --- | ---: | --- |
| No default features | 2 | Projection and rotation |
| CPU library | 177 | Physics, constraints, gameplay, animation, audio, culling, threaded jobs, networking, checkpoints, navigation and asset formats |
| Mixer integration | 8 | Allocation counter, occlusion, irregular playback and underruns |
| Offline cooker | 10 | Levels, static models, independent file ranges, rollback and cold starts |
| Highline | 2 | Four jumps, three pickups and a win at 24, 60 and 144 Hz, plus missed-jump recovery |
| All-features desktop player | 7 | Command-line options, feature gating, asset limits and audio state |
| **Total** | **206** | **Zero failures. One additional constraint timing probe was ignored.** |

The target-built [Highline generator](../examples/mini.rs) produced all 169,316 bytes of the [checked-in level](../games/highline/mini.scw) exactly. The runner uses that generated level for both Highline captures.

| Capture | Internal resolution | Output | Draws | Visible triangles |
| --- | ---: | ---: | ---: | ---: |
| Highline, ARM64 | 480 × 270 | 480 × 270 | 15 | 59,448 |
| Highline, x86-64 | 480 × 270 | 480 × 270 | 15 | 59,448 |
| Sunken Relay, ARM64 | 360 × 202 | 480 × 270 | 134 | 243,734 |

All 388,800 RGB bytes of the settled second Highline frame matched the x86-64 software-rendered control. The all-features player also produced a separate first-frame capture of Sunken Relay. That capture exercises the renderer with the larger feature set, including shadows and indirect light.

**Scope.** These are functional checks under emulation. They do not measure performance on physical ARM hardware. The test uses a software rasterizer and headless playback. Physical GPU drivers, interactive X11 input and audio device output still need device tests. Other targets such as Android, Apple Silicon and 32-bit ARM require separate validation.

## Run it

Start in the Schwartz directory with Python 3, Cargo and Rust's ARM64 Linux standard library available. The runner uses `cargo --locked --offline`. It never downloads packages. Choose a new directory for each run. Cargo artifacts go there unless you set `CARGO_TARGET_DIR`.

On a Linux AArch64 machine, run the CPU check directly.

```sh
python3 tests/arm64.py --out dist/arm-cpu
```

On an x86-64 Linux host, use an AArch64 cross linker, `qemu-aarch64` and an ARM64 glibc tree containing `lib/ld-linux-aarch64.so.1`. Typical Ubuntu cross-toolchain packages are `gcc-aarch64-linux-gnu`, `libc6-dev-arm64-cross` and `qemu-user`. A Rust toolchain managed by rustup can provide the standard library with `rustup target add aarch64-unknown-linux-gnu`. An isolated alternative is below.

```sh
python3 tests/arm64.py --out dist/arm-emulated \
    --linker aarch64-linux-gnu-gcc --guest-root /usr/aarch64-linux-gnu
```

Use `--qemu /path/to/qemu-aarch64` to select a particular emulator. `--cpu cortex-a72` is the default. QEMU user mode translates guest instructions and uses the host kernel. Use a matching Linux userspace for its loader and libraries.

## Render and compare

`--render` builds the minimal `desktop,levels,gameplay` player. The guest needs ARM64 GL and X11 development libraries, `libEGL.so.1`, the Mesa EGL vendor files and the software DRI driver with its dependencies. In Ubuntu terms these include `libgl-dev`, `libx11-dev`, `libegl1`, `libegl-mesa0` and `libgl1-mesa-dri`. The linker must use that ARM64 library tree too.

`--compare-host` adds an exact RGB check against a second player built for the host. This requires the corresponding host libraries. Different Mesa or LLVM versions can change individual pixels. Review `comparison` in `report.json` on a mismatch. `--full` adds the desktop tests and a muted Sunken Relay render. It needs guest `libwebp.so.7` and `libpulse-simple.so.0`. Both options imply `--render`.

With an ARM64 development filesystem and matching cross linker, run the complete emulated check.

```sh
python3 tests/arm64.py --out dist/arm-graphics \
    --guest-root "$ARM_ROOT" --linker "$ARM_CC" --compare-host --full
```

The result directory contains `report.json` with test counts, skipped tests, hashes, executable sizes, module lists and draw counters. The graphics run also saves `arm.ppm`, the optional `host.ppm` and `relay.ppm`, and separate ARM64 player binaries. Re-run the minimal player on a compatible ARM64 Linux system with

```sh
cd dist/arm-graphics
./highline-player-aarch64 --level highline.scw
```

## Reproduce an isolated toolchain

The recorded run extracted packages into a private work directory. No guest package scripts, system installation or binary format registration were required. The ARM64 packages came from Ubuntu Ports' `resolute/main` index. The index checksum came from the signed `InRelease` file, checked with `gpgv` and Ubuntu's archive keyring. Each `.deb` was checked against its index SHA-256 before extraction with `dpkg-deb -x`. The host QEMU executable came from the host `qemu-user` package. Only the executable was needed.

For a matching guest tree, include `libc6`, `libc6-dev`, `libgcc-s1`, `libgcc-15-dev` and the graphics packages above with their runtime dependencies. Preserve the ARM64 dynamic loader path and the distribution's `/lib` to `/usr/lib` layout. Our linker wrapper used Clang and LLD 21 with the guest startup objects and libraries.

```sh
#!/bin/sh
set -eu
exec clang --target=aarch64-linux-gnu --sysroot="$ARM_ROOT" \
    --gcc-toolchain="$ARM_ROOT/usr" -fuse-ld=lld "$@"
```

Save the wrapper as an executable, set `ARM_CC` to its path and export `ARM_ROOT` before running the check. For a toolchain with Rust's installed channel manifest, the following optional Python 3.11+ step downloads just the matching standard library into a new local directory. It verifies the archive against the installed manifest and extracts the target library tree. Pass `--rust-sysroot dist/arm-rust` to the runner.

```sh
python3 - <<'PY'
from pathlib import Path
import hashlib, subprocess, tomllib

target = "aarch64-unknown-linux-gnu"
root = Path("dist/arm-rust")
root.mkdir(parents=True, exist_ok=False)
host = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
manifest = host / "lib/rustlib/multirust-channel-manifest.toml"
pkg = tomllib.loads(manifest.read_text())["pkg"]["rust-std"]["target"][target]
url = pkg["xz_url"]
archive = root / url.rsplit("/", 1)[1]
subprocess.run(["curl", "-fsSL", "--output", archive, "--", url], check=True)
if hashlib.sha256(archive.read_bytes()).hexdigest() != pkg["xz_hash"]:
    raise SystemExit("Rust standard library checksum mismatch")
component = archive.name.removesuffix(".tar.xz")
subprocess.run(["tar", "-xJf", archive, "-C", root, "--strip-components=2",
                "--", f"{component}/rust-std-{target}/lib/"], check=True)
PY
```
