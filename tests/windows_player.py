"""Exercise an x64 Windows player on Windows or through Wine. See docs/windows.md."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def verify_executable(player):
    with player.open("rb") as stream:
        dos = stream.read(64)
        if len(dos) != 64 or dos[:2] != b"MZ":
            raise ValueError(f"{player.name} lacks an MZ header")
        stream.seek(struct.unpack_from("<I", dos, 60)[0])
        header = stream.read(26)
    # PE signature, IMAGE_FILE_MACHINE_AMD64 and PE32+ optional header.
    if header[:6] != b"PE\0\0\x64\x86" or header[24:] != b"\x0b\x02":
        raise ValueError(f"{player.name} is not a Windows x64 executable")


def run(program, directory, *arguments, reject=False):
    result = subprocess.run([*program, *arguments], cwd=directory, capture_output=True,
                            timeout=180, encoding="utf-8", errors="replace")
    if result.returncode != (1 if reject else 0):
        raise RuntimeError(f"{arguments} exited with {result.returncode}\n"
                           f"{result.stdout}\n{result.stderr}")
    return result.stderr if reject else result.stdout


def inspect(program, directory, windows):
    version = run(program, directory, "--version").strip()
    modules = sorted(run(program, directory, "--modules").strip().split(","))
    if not version.startswith("Schwartz Engine ") or "desktop" not in modules:
        raise RuntimeError(f"Unexpected player metadata: {version} {modules}")
    if windows:
        usage = run(program, directory, "--help")
        if "Windows x86_64" not in version or "WGL" not in usage:
            raise RuntimeError("Missing Windows WGL support")
        webp = bool({"textures", "skies"}.intersection(modules))
        if ("--licenses" in usage) != webp:
            raise RuntimeError("The decoder notice disagrees with compiled features")
        if webp:
            notice = run(program, directory, "--licenses")
            if "Google Inc." not in notice or "Additional IP Rights Grant" not in notice:
                raise RuntimeError("Missing WebP attribution or patent grant")
        if "Size outside" not in run(program, directory, "--size", "1x1", reject=True):
            raise RuntimeError("Invalid size failed without a diagnostic")
    return dict(version=version, modules=modules, executable_bytes=program[-1].stat().st_size)


def scene_arguments(scene, directory):
    # Relative paths work in a mounted Wine directory without requiring a
    # specific drive mapping. Native Windows can also address a different drive.
    def asset(game, name):
        path = ROOT / "games" / game / name
        return str(path) if os.name == "nt" else os.path.relpath(path, directory)

    if scene == "relay":
        return ["--scene", "relay"]
    if scene == "windward":
        return ["--level", asset("windward", "windward.scw"),
                "--virtual", "0=" + asset("windward", "headland.scmesh"),
                "--virtual", "1=" + asset("windward", "outcrop.scmesh")]
    return ["--level", asset("highline", "mini.scw")]


def capture(program, directory, name, scene, modules, interactive=False):
    width, height, frames, quality = (480, 270, 6, 0) if interactive else (640, 360, 12, 2)
    filename = name + ".ppm"
    args = scene_arguments(scene, directory)
    if not interactive:
        args.append("--headless")
    if "audio" in modules:
        args.append("--mute")
    if "upscale" in modules:
        args += ["--scale", "100"]
    log = run(program, directory, *args, "--size", f"{width}x{height}", "--frames",
              str(frames), "--quality", str(quality), "--capture", filename)
    renderer = re.search(r"^Renderer\s+([^\n]+)", log, re.M)
    stats = re.search(r"\| (\d+) frames in .* \| (\d+) draws \| (\d+) visible triangles", log)
    data = (directory / filename).read_bytes()
    header = f"P6\n{width} {height}\n255\n".encode()
    pixels = data[len(header):]
    if (not renderer or not stats or int(stats[1]) != frames or min(map(int, stats.groups())) < 1
            or not data.startswith(header) or len(pixels) != width * height * 3 or len(set(pixels)) < 32):
        raise RuntimeError(f"Missing, blank or malformed frame {filename}\n{log}")
    info = dict(renderer=renderer[1].strip(), size=[width, height], frames=frames,
                draws=int(stats[2]), triangles=int(stats[3]),
                ppm_sha256=hashlib.sha256(data).hexdigest())
    if scene == "windward":
        cache = re.search(r"^Cache (\d+) pages, .*? (\d+) bytes read, .*? (\d+) faults,", log, re.M)
        if (not cache or "Virtual models 2," not in log or int(cache[1]) <= 2
                or not int(cache[2]) or int(cache[3])):
            raise RuntimeError(f"Windward geometry was not streamed cleanly\n{log}")
        info.update(resident_pages=int(cache[1]), bytes_read=int(cache[2]), faults=int(cache[3]))
    print(f"{filename}  {info['renderer']}  {info['draws']} draws  {info['triangles']} triangles")
    return info, pixels


def verify(args):
    verify_executable(args.player)
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    player = [args.player.resolve()]
    if args.runner:
        runner = shutil.which(args.runner)
        if not runner:
            raise ValueError(f"Runner unavailable: {args.runner}")
        player.insert(0, Path(runner).resolve())
    windows = inspect(player, out, True)
    modules = windows["modules"]
    scene = args.scene or ("relay" if "worlds" in modules else "highline")
    required = {"relay": {"worlds"}, "windward": {"virtual_geometry", "levels"},
                "highline": {"levels"}}[scene]
    if not required.issubset(modules):
        raise ValueError(f"Missing modules for {scene}: {sorted(required.difference(modules))}")
    report = dict(scene=scene, windows=windows,
                  runner=Path(args.runner).name if args.runner else "native")
    windows["frame"], image = capture(player, out, "windows", scene, modules)
    if args.interactive:
        windows["window"], _ = capture(player, out, "window", scene, modules, interactive=True)
    if args.reference:
        host = [args.reference.resolve()]
        reference = report["reference"] = inspect(host, out, False)
        if reference["modules"] != modules:
            raise RuntimeError("Use the same Cargo features for both players")
        reference["frame"], other = capture(host, out, "reference", scene, modules)
        errors = bytes(abs(x - y) for x, y in zip(image, other))
        changed = len(errors) - errors.count(0)
        report["comparison"] = dict(channels=len(errors), changed=changed,
                                    over_one=changed - errors.count(1),
                                    maximum=max(errors), mean=sum(errors) / len(errors))
        print("RGB absolute error", report["comparison"])
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if args.reference:
        for key in ("draws", "triangles"):
            if windows["frame"][key] != reference["frame"][key]:
                raise RuntimeError(f"Different {key} in the two headless frames")
        if args.max_error is not None and max(errors) > args.max_error:
            raise RuntimeError(f"RGB delta exceeds {args.max_error} (see report.json)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path, help="Path to schwartz-player.exe")
    parser.add_argument("--out", type=Path, required=True, help="New directory for captured frames and JSON")
    parser.add_argument("--runner", help="Wine executable on a non-Windows host")
    parser.add_argument("--scene", choices=("highline", "windward", "relay"))
    parser.add_argument("--interactive", action="store_true", help="Also draw a muted visible window")
    parser.add_argument("--reference", type=Path, help="Matching host player for a fixed-frame comparison")
    parser.add_argument("--max-error", type=int, help="Fail above this absolute channel difference (0-255)")
    options = parser.parse_args()
    if options.max_error is not None and (not options.reference or not 0 <= options.max_error <= 255):
        parser.error("--max-error needs a reference and an integer from 0 to 255")
    try:
        verify(options)
    except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as exc:
        sys.exit(str(exc))
