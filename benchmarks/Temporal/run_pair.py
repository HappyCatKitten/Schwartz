#!/usr/bin/env python3
"""Reproduce the two bundled temporal renderer revisions without editing Schwartz."""
import argparse
from datetime import datetime, timezone
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile

import summarize

ROOT = Path(__file__).resolve().parent
ENGINE = ROOT.parent.parent
# The two stored render.rs files use the frame layout from this study.
# Always pair them with that engine, even after its shader interfaces evolve.
REVISION = "1a77b38565fa204795a710ef43c829fd99f2728a"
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
    paths = ["assets", "examples", "native", "shaders", "src", "Cargo.toml", "Cargo.lock", "build.rs"]
    paths += [f"benchmarks/Temporal/{name}" for name in (*STUDY, "Sundial.scw")]
    paths += [f"benchmarks/Temporal/{label}/{name}" for label in RUNS for name in ("upscale.frag", "render.rs")]
    try:
        archived = subprocess.check_output(["git", "archive", "--format=zip", REVISION, "--", *paths], cwd=ENGINE)
    except subprocess.CalledProcessError as error:
        raise ValueError(f"Run the historical comparison in a Git clone containing {REVISION}.") from error
    with ZipFile(BytesIO(archived)) as snapshot:
        snapshot.extractall(engine)
    shutil.copyfile(study / "Sundial.scw", work / "Sundial.scw")
    shader = engine / "shaders" / "upscale.frag"
    renderer = engine / "src" / "render.rs"
    for label in RUNS:
        shutil.copyfile(study / label / "upscale.frag", shader)
        shutil.copyfile(study / label / "render.rs", renderer)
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
                metadata = [stamp, f"Engine revision {REVISION}", platform.platform(), cpu(), subprocess.check_output(["rustc", "--version"], text=True).strip(),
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
        "# Sundial rerun\n\n[Compare captures](compare.html) · [Study results](Results/summary.csv) · "
        "[Baseline summary](Baseline/summary.csv) · [Changes](Results/comparison.csv)\n\n"
        f"Both variants used the engine at `{REVISION}`. "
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
