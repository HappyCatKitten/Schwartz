#!/usr/bin/env python3
"""Measure the bundled and current temporal renderer without editing Schwartz."""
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

import summarize

ROOT = Path(__file__).resolve().parent
ENGINE = ROOT.parent.parent
RUNS = ("Baseline", "Results")
STUDY = ("bench.rs", "quality.rs", "png.rs", "Cargo.toml", "Cargo.lock")


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def cpu():
    info = Path("/proc/cpuinfo")
    if info.exists():
        for line in info.read_text().splitlines():
            if line.startswith("model name"):
                return line.partition(":")[2].strip()
    return platform.processor()


def prepare(work):
    """Snapshot the dependency once. Vary the resolve shader and sample pattern."""
    work.mkdir(parents=True, exist_ok=False)
    engine = work / "Schwartz"
    study = engine / "benchmarks" / "Temporal"
    study.mkdir(parents=True)
    for folder in ("assets", "examples", "native", "shaders", "src"):
        shutil.copytree(ENGINE / folder, engine / folder, ignore=shutil.ignore_patterns("target", "__pycache__"))
    for name in ("Cargo.toml", "Cargo.lock", "build.rs"):
        shutil.copyfile(ENGINE / name, engine / name)
    for name in STUDY:
        shutil.copyfile(ROOT / name, study / name)
    shutil.copyfile(ROOT / "Sundial.scw", work / "Sundial.scw")
    shader = engine / "shaders" / "upscale.frag"
    renderer = engine / "src" / "render.rs"
    previous = ROOT / "Baseline"
    version = {"Results": (shader.read_bytes(), renderer.read_bytes()),
               "Baseline": ((previous / "upscale.frag").read_bytes(), (previous / "render.rs").read_bytes())}
    for label in RUNS:
        shader.write_bytes(version[label][0])
        renderer.write_bytes(version[label][1])
        target = work / ("build-" + label)
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        subprocess.run(["cargo", "build", "--release", "--offline", "--locked"], cwd=study, env=env, check=True)
        bundle = work / label
        bundle.mkdir()
        shutil.copyfile(shader, bundle / "upscale.frag")
        shutil.copyfile(renderer, bundle / "render.rs")
        shutil.copy2(target / "release" / "temporal-study", bundle / "temporal-study")
        hashes = []
        for directory, names in [
            (work, ["Sundial.scw"]), (bundle, ["temporal-study"]), (study, STUDY),
            (engine, ["examples/sundial.rs", "src/render.rs", "src/motion.rs", "shaders/upscale.frag",
                      "shaders/geometry.frag", "shaders/mesh.vert", "shaders/frame.glsl"]),
        ]:
            for name in names:
                prefix = "Schwartz/" if directory == engine else ""
                hashes.append(f"{digest(directory / name)}  {prefix}{name}")
        (bundle / "hashes").write_text("\n".join(hashes) + "\n")


def measure(work, out):
    out.mkdir(exist_ok=False)
    # Do both timing passes before any readbacks or image analysis.
    for phase in ("timing", "quality"):
        for label in RUNS:
            destination = out / label
            directory = destination if phase == "timing" else work / ("quality-" + label)
            exe = work / label / "temporal-study"
            print(f"{label} {phase}", flush=True)
            stamp = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
            command = [exe, work / "Sundial.scw", directory, phase]
            log = subprocess.check_output(command, cwd=work, text=True)
            if phase == "timing":
                header = "\n".join(line for line in log.splitlines() if line.startswith(("Renderer", "Modules", "Output")))
                metadata = [stamp, platform.platform(), cpu(), subprocess.check_output(["rustc", "--version"], text=True).strip(),
                            "Release profile, optimization level 3, thin LTO, one codegen unit",
                            header, "", "SHA-256", (work / label / "hashes").read_text()]
                (destination / "environment.txt").write_text("\n".join(metadata))
                for name in ("upscale.frag", "render.rs"):
                    shutil.copyfile(work / label / name, destination / name)
            else:
                if (directory / "poses.csv").read_bytes() != (destination / "poses.csv").read_bytes():
                    raise ValueError(f"{label} timing and image poses differ")
                shutil.copytree(directory / "Images", destination / "Images")
                for name in ("pixels.csv", "references.csv"):
                    shutil.copyfile(directory / name, destination / name)
            with (destination / "run.log").open("a", encoding="utf-8") as handle:
                handle.write(f"{phase} {stamp}\n{log}")
    summarize.summarize(out / "Baseline")
    current = summarize.summarize(out / "Results")
    summarize.compare(out / "Results", out / "Baseline", current)
    shutil.copyfile(ROOT / "compare.html", out / "compare.html")
    (out / "README.md").write_text(
        "# Sundial rerun\n\n[Compare captures](compare.html) · [Current summary](Results/summary.csv) · "
        "[Baseline summary](Baseline/summary.csv) · [Changes](Results/comparison.csv)\n\n"
        "The baseline ran first. All poses and reference frame checksums matched. "
        "See the Temporal study README in the source checkout for the measurement method.\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="new directory for both trials")
    out = parser.parse_args().directory.resolve()
    if out.exists():
        parser.error("Choose a new results directory")
    with tempfile.TemporaryDirectory(prefix="schwartz-temporal-") as directory:
        work = Path(directory).resolve() / "pair"
        prepare(work)
        measure(work, out)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
