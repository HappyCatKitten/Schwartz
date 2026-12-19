#!/usr/bin/env python3
"""Build and run the native rendering workloads in a fresh directory."""
import argparse
from datetime import datetime, timezone
from hashlib import sha256
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile

from captures import encode

HERE = Path(__file__).resolve().parent
ENGINE = HERE.parent.parent
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", HERE / "target")).resolve()


def command(argv, capture=False):
    result = subprocess.run(argv, cwd=HERE, check=True, text=True,
                            stdout=subprocess.PIPE if capture else None,
                            env=dict(os.environ, CARGO_TARGET_DIR=str(TARGET)))
    return result.stdout.strip() if capture else None


def sources(scenes):
    """Track engine and benchmark inputs, including embedded shaders and maps."""
    roots = [ENGINE / name for name in ("src", "native", "shaders", "assets")]
    files = [path for folder in roots for path in folder.rglob("*") if path.is_file()]
    files.extend(ENGINE / name for name in ("Cargo.toml", "build.rs"))
    if "gallery" in scenes:
        files.append(ENGINE / "examples" / "radiance_gallery.rs")
    if "court" in scenes:
        files.append(ENGINE / "examples" / "sundial.rs")
    files.extend(path for path in HERE.iterdir() if path.suffix in (".rs", ".toml", ".py", ".lock"))
    return "\n".join(f"{sha256(path.read_bytes()).hexdigest()}  {path.relative_to(ENGINE)}"
                     for path in sorted(files)) + "\n"


def build(stage, scenes):
    for scene, example, modules in [
        ("gallery", "radiance_gallery", "levels,radiance"),
        ("court", "sundial", "levels"),
    ]:
        if scene not in scenes:
            continue
        command(["cargo", "run", "--release", "--offline", "--locked", "--manifest-path",
                 ENGINE / "Cargo.toml", "--no-default-features", "--features",
                 modules, "--example", example, "--", stage / f"{scene}.scw"])
    for scene in scenes:
        args = ["cargo", "build", "--release", "--locked", "--offline"]
        if scene == "relay":
            args.extend(["--features", "relay"])
        if scene == "court":
            args.extend(["--no-default-features", "--features", "court"])
        command(args)
        shutil.copy2(TARGET / "release" / "rendering-study", stage / f"study-{scene}")


def measure(output, stage, scenes, flags):
    cpu = next((line.split(":", 1)[-1].strip()
                for line in Path("/proc/cpuinfo").read_text().splitlines()
                if line.startswith("model name")), platform.processor())
    info = [
        datetime.now(timezone.utc).isoformat(),
        f"{platform.system()} {platform.release()} {platform.machine()}",
        cpu, command(["rustc", "-V"], True), f"Python {platform.python_version()}",
    ]
    info.extend(f"{sha256(path.read_bytes()).hexdigest()}  {path.name}"
                for path in sorted(stage.iterdir()))
    for sensor in sorted(Path("/sys/class/drm").glob("card*/device/gpu_busy_percent")):
        try:
            info.append(f"Pre-run GPU busy  {sensor.read_text().strip()}%")
        except OSError:
            pass
    for scene in scenes:
        args = [stage / f"study-{scene}", output / scene]
        if scene in ("gallery", "court"):
            args.extend([f"--{scene}", stage / f"{scene}.scw"])
        print(f"Running {scene}", flush=True)
        log = command([*args, *flags], True)
        print(log, flush=True)
        info.extend(line for line in log.splitlines() if line.startswith("Renderer"))
    info.append(datetime.now(timezone.utc).isoformat())
    (output / "environment.txt").write_text("\n".join(info) + "\n")
    if "--captures" in flags:
        for path in output.glob("*/*.ppm"):
            encode(path)
            path.unlink()  # temporary P6 file from this run only


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="New results directory")
    parser.add_argument("--scene", choices=["gallery", "relay", "court", "lighting", "all"], default="all")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--quality-only", action="store_true")
    group.add_argument("--timing-only", action="store_true")
    parser.add_argument("--captures", action="store_true", help="Save lossless PNG readbacks")
    args = parser.parse_args()
    output = args.folder.resolve()
    if args.captures and args.timing_only:
        parser.error("--captures requires image measurements")
    if output.exists():
        parser.error(f"{output} already exists. Choose a new directory.")
    flags = []
    if args.quality_only:
        flags.append("--quality-only")
    if args.timing_only:
        flags.append("--timing-only")
    if args.captures:
        flags.append("--captures")
    scenes = {"all": ["gallery", "relay", "court"],
              "lighting": ["gallery", "relay"]}.get(args.scene, [args.scene])
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        stage = Path(tmp)
        manifest = sources(scenes)
        build(stage, scenes)
        output.mkdir(parents=True)
        (output / "source.sha256").write_text(manifest)
        after = sources(scenes)
        if manifest != after:
            print("Inputs changed during compilation. Retaining both manifests.", file=sys.stderr)
            (output / "source-after.sha256").write_text(after)
        measure(output, stage, scenes, flags)
    command([sys.executable, HERE / "summarize.py", output])


if __name__ == "__main__":
    main()
