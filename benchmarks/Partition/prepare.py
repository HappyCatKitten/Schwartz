#!/usr/bin/env python3
"""Build a self-contained Meridian browser benchmark from this checkout."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MODULES = "partition,levels,water,shadows,indirect,reflections,taa,bloom,volumetrics,skies,finishes"


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def prepare(dst):
    dst.mkdir(parents=True, exist_ok=True)
    level = dst / "game.scw"
    world = dst / "city.scpart"
    subprocess.run(
        ["cargo", "run", "--release", "--offline", "--locked", "--example", "meridian",
         "--features", "partition,levels", "--", level, world],
        cwd=ROOT, check=True,
    )
    args = [sys.executable, "build.py", "--compact", "--modules", MODULES, "--level",
            level, "--partition", world, "--sdk-only"]
    offline = dst / "offline.mjs"
    online = dst / "online.mjs"
    report = dst / "report.json"
    subprocess.run([*args, "--sdk", offline], cwd=ROOT, check=True)
    subprocess.run([*args, "--sdk", online, "--stream", "--report", report, "--skip-build"],
                   cwd=ROOT, check=True)
    build = json.loads(report.read_text())
    with world.open("rb") as file:
        prefix, size, cells, pitch, proxies, actors, slots = struct.unpack_from("<IIIfIII", file.read(64), 8)
    info = {
        "compiler": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "modules": build["modules"], "wasmBytes": build["wasm_bytes"],
        "levelBytes": level.stat().st_size, "packBytes": size, "directoryBytes": prefix,
        "offlineSdkBytes": offline.stat().st_size, "streamedSdkBytes": online.stat().st_size,
        "cells": cells, "pitchMetres": pitch, "proxies": proxies, "actors": actors,
        "customMeshes": slots,
        "sha256": {file.name: digest(file) for file in [level, world, offline, online]},
    }
    (dst / "build.json").write_text(json.dumps(info, indent=2) + "\n")
    for path in [HERE / "index.html", HERE / "measure.mjs", HERE / "Harbor.jpg",
                 ROOT / "tests" / "partition_web.mjs"]:
        shutil.copyfile(path, dst / path.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Output directory for the benchmark web site")
    prepare(parser.parse_args().directory.resolve())
