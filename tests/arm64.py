"""Verify Linux AArch64 executables locally or under qemu-aarch64. See docs/arm64.md."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TARGET = "aarch64-unknown-linux-gnu"
CPU = ("gameplay,physics,levels,audio,animation,jobs,culling,models,navigation,"
       "partition,checkpoint,constraints,multiplayer,lifecycle,terrain,clusters,texture_stream")
PLAYER = "desktop,levels,gameplay"
SIZE = "480x270"


def run(cmd, env, *, capture_errors=False):
    result = subprocess.run(cmd, cwd=ROOT, env=env, text=True, timeout=600, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT if capture_errors else None)
    if result.returncode:
        if result.stdout:
            print(result.stdout, file=sys.stderr)
        raise RuntimeError(f"{cmd[0]} exited with status {result.returncode}")
    return result.stdout


def compile_targets(env, features, *targets, tests=False, release=False, target=TARGET):
    cmd = ["cargo", "test" if tests else "build", "--no-default-features", "--locked", "--offline",
           "--message-format=json-render-diagnostics", "--target", target, *targets]
    if target == TARGET and env.get("ARM64_CHECK_SYSROOT"):
        flags = json.dumps(["--sysroot=" + env["ARM64_CHECK_SYSROOT"]], ensure_ascii=False)
        cmd[1:1] = ["--config", f"target.{TARGET}.rustflags={flags}"]
    if tests:
        cmd.append("--no-run")
    if release:
        cmd.append("--release")
    if features == "all":
        cmd.append("--all-features")
    elif features:
        cmd.extend(["--features", features])
    programs = {}
    for line in run(cmd, env).splitlines():
        obj = json.loads(line)
        if not obj.get("executable") or obj["profile"]["test"] != tests:
            continue
        path = Path(obj["executable"])
        if target == TARGET:
            # Little endian ELF64, e_machine = EM_AARCH64. Check every
            # executable before passing it to the native or emulated runner.
            with path.open("rb") as f:
                hdr = f.read(20)
            if hdr[:6] != b"\x7fELF\x02\x01" or hdr[18:20] != b"\xb7\x00":
                raise RuntimeError(f"{path.name} is not AArch64 ELF64")
        programs[obj["target"]["name"]] = path
    return programs


def suite(env, prefix, program, name, required=()):
    output = run([*prefix, program, "--test-threads=1", "--color", "never"], env, capture_errors=True)
    total = re.search(r"test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;", output)
    if not total or not int(total[1]):
        raise RuntimeError(f"{name} produced no passing test summary\n{output}")
    names = re.findall(r"^test (\S+) \.\.\. ok$", output, re.M)
    for check in required:
        if not any(n.startswith(check) for n in names):
            raise RuntimeError(f"{name} did not run {check}")
    skipped = re.findall(r"^test (\S+) \.\.\. ignored", output, re.M)
    print(f"{name}: {total[1]} passed, {total[2]} ignored", flush=True)
    return dict(passed=int(total[1]), ignored=int(total[2]), skipped=skipped)


def capture(env, prefix, player, path, *options, frames=2):
    # Limit software rasterization to two workers, including the host reference.
    software = dict(env, LIBGL_ALWAYS_SOFTWARE="1", GALLIUM_DRIVER="llvmpipe", LP_NUM_THREADS="2")
    version = run([*prefix, player, "--version"], env).strip()
    modules = run([*prefix, player, "--modules"], env).strip().split(",")
    output = run([*prefix, player, "--headless", "--quality", "0", "--size", SIZE,
                  "--frames", str(frames), "--capture", path, *options], software, capture_errors=True)
    gpu = re.search(r"^Renderer\s+([^\n]+)", output, re.M)
    draw = re.search(r"(\d+) draws \| (\d+) visible triangles", output)
    frame = path.read_bytes()
    header = f"P6\n{SIZE.replace('x', ' ')}\n255\n".encode()
    pixels = frame[len(header):]
    if (not gpu or not draw or not int(draw[2]) or not frame.startswith(header)
            or len(pixels) != 480 * 270 * 3 or len(set(pixels)) < 32):
        raise RuntimeError(f"Missing, blank or malformed capture at {path}\n{output}")
    info = dict(version=version, modules=modules, executable_bytes=player.stat().st_size,
                renderer=gpu[1].strip(), size=SIZE, frames=frames, draws=int(draw[1]),
                triangles=int(draw[2]), ppm_sha256=hashlib.sha256(frame).hexdigest())
    print(f"{path.name}: {info['renderer']}, {info['triangles']} visible triangles", flush=True)
    return info, pixels


def arguments():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, required=True, help="New directory for the report and captures")
    p.add_argument("--linker", help="Cross linker, usually aarch64-linux-gnu-gcc")
    p.add_argument("--rust-sysroot", type=Path, help="Optional isolated target Rust sysroot")
    p.add_argument("--guest-root", type=Path, help="AArch64 guest filesystem passed to QEMU -L")
    p.add_argument("--qemu", help="Path to qemu-aarch64. Automatic on non-ARM hosts")
    p.add_argument("--cpu", default="cortex-a72", help="QEMU CPU model")
    p.add_argument("--render", action="store_true", help="Run the minimal player on ARM64 Mesa EGL")
    p.add_argument("--compare-host", action="store_true",
                   help="Also render Highline on the host. Require an exact RGB match")
    p.add_argument("--full", action="store_true",
                   help="Also test the all-features player and capture Sunken Relay")
    args = p.parse_args()
    args.render = args.render or args.compare_host or args.full
    native = platform.machine().lower() in {"aarch64", "arm64"}
    if sys.platform != "linux":
        p.error("This test needs Linux")
    if not native or args.guest_root or args.qemu:
        args.qemu = (shutil.which(args.qemu) if args.qemu else
                     shutil.which("qemu-aarch64") or shutil.which("qemu-aarch64-static"))
        if not args.qemu:
            p.error("Specify a working --qemu executable")
        args.guest_root = (args.guest_root or Path("/usr/aarch64-linux-gnu")).resolve()
        if not (args.guest_root / "lib/ld-linux-aarch64.so.1").is_file():
            p.error("Expected --guest-root with lib/ld-linux-aarch64.so.1")
        if not native and not args.linker:
            args.linker = os.getenv("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER", "aarch64-linux-gnu-gcc")
    if args.linker:
        args.linker = shutil.which(args.linker)
        if not args.linker:
            p.error("Specify a working --linker executable")
        args.linker = os.path.abspath(args.linker)
    if native and args.compare_host:
        p.error("Use --render for native ARM64 checks")
    return args


def verify(args):
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    clean = {k: v for k, v in os.environ.items()
             if not k.startswith("SCHWARTZ_") and k != "ARM64_CHECK_SYSROOT"}
    env = dict(clean, TMPDIR=str(out), XDG_CACHE_HOME=str(out / "cache"),
               MESA_SHADER_CACHE_DIR=str(out / "cache/mesa"), CARGO_INCREMENTAL="0",
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_DEV_DEBUG="0")
    env.setdefault("CARGO_TARGET_DIR", str(out / "target"))
    # Keep compiler overrides scoped to the guest. Host build scripts and
    # the optional reference player use the ordinary host toolchain.
    if args.linker:
        env["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER"] = args.linker
    if args.rust_sysroot:
        root = args.rust_sysroot.resolve()
        if not (root / "lib/rustlib" / TARGET / "lib").is_dir():
            raise ValueError(f"No {TARGET} standard library under {root}")
        for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS"):
            env.pop(key, None)
        env["ARM64_CHECK_SYSROOT"] = str(root)
    prefix = []
    tests = {}
    report = dict(target=TARGET, rustc=run(["rustc", "--version"], env).strip(),
                  cpu_features=CPU.split(","), suites=tests)
    if args.qemu:
        report["emulation"] = dict(cpu=args.cpu, qemu=run([args.qemu, "--version"], env).splitlines()[0])
        prefix = [args.qemu, "-L", str(args.guest_root), "-cpu", args.cpu]
    core = compile_targets(env, "", "--lib", tests=True)
    tests["core"] = suite(env, prefix, core["schwartz"], "core", ["math::"])
    programs = compile_targets(env, CPU, "--lib", "--example", "mini", "--test", "audio_alloc",
                               "--test", "audio_signal", "--test", "cook", tests=True)
    tests["library"] = suite(env, prefix, programs["schwartz"], "library",
                             ["physics::", "runtime::", "animation::", "audio::", "jobs::tests::threaded::"])
    for name in ("audio_alloc", "audio_signal", "cook", "mini"):
        tests[name] = suite(env, prefix, programs[name], name)

    generator = compile_targets(env, CPU, "--example", "mini")["mini"]
    level = out / "highline.scw"
    run([*prefix, generator, level], env)
    data = level.read_bytes()
    if data != (ROOT / "games/highline/mini.scw").read_bytes():
        raise RuntimeError("The AArch64 level differs from the checked-in Highline asset")
    report["highline"] = dict(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
    print(f"Highline: {len(data)} identical bytes", flush=True)

    def player(features, target=TARGET):
        path = compile_targets(env, features, "--bin", "schwartz-player",
                               release=True, target=target)["schwartz-player"]
        if target == TARGET:
            # The next feature selection replaces Cargo's top-level binary.
            name = "relay-player-aarch64" if features == "all" else "highline-player-aarch64"
            return shutil.copy2(path, out / name)
        return path

    if args.render:
        report["arm"], pixels = capture(env, prefix, player(PLAYER), out / "arm.ppm", "--level", level)
    if args.compare_host:
        host = re.search(r"^host: (\S+)", run(["rustc", "-vV"], env), re.M)[1]
        report["host"], other = capture(env, [], player(PLAYER, host), out / "host.ppm", "--level", level)
        errors = [abs(a - b) for a, b in zip(pixels, other)]
        report["comparison"] = dict(bytes=len(errors), changed=sum(d != 0 for d in errors),
                                    mean_absolute_error=sum(errors) / len(errors), maximum=max(errors))
    if args.full:
        full = compile_targets(env, "all", "--bin", "schwartz-player", tests=True)
        tests["player"] = suite(env, prefix, full["schwartz-player"], "player")
        report["relay"], _ = capture(env, prefix, player("all"), out / "relay.ppm",
                                     "--scene", "relay", "--mute", frames=1)
    report["passed"] = sum(s["passed"] for s in tests.values())
    report["ignored"] = sum(s["ignored"] for s in tests.values())
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Total: {report['passed']} passed, {report['ignored']} ignored")
    print(f"Report: {out / 'report.json'}")
    if args.compare_host and report["comparison"]["changed"]:
        raise RuntimeError("Highline RGB mismatch. See comparison in report.json")


if __name__ == "__main__":
    try:
        verify(arguments())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as err:
        sys.exit(f"ARM64 verification failed: {err}")
