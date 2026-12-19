"""Build matched offline Linux drivers for both local engine trees."""
import csv
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
CURRENT = HERE.parents[1]
COMMON = "desktop,levels,weather,finishes,indirect,upscale,bloom,reflections"
EXTRA = "probes,contact_shadows,coatings,spotlights"


def run(*args, cwd=None, env=None):
    return subprocess.check_output(args, cwd=cwd, env=env, text=True)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sources(root):
    """Fingerprint relevant source, not local build products or absolute paths."""
    paths = [root / p for p in (
        "Cargo.lock", "Cargo.toml", "build.rs", "examples/slipstream.rs",
        "examples/lab/drive.js", "examples/lab/night.js",
    )]
    for folder in ("src", "native", "shaders", "examples/slipstream"):
        paths += [p for p in (root / folder).rglob("*")
                  if p.suffix in {".rs", ".glsl", ".vert", ".frag"}]
    h = hashlib.sha256()
    for path in sorted(paths):
        h.update(path.relative_to(root).as_posix().encode() + b"\0")
        h.update(bytes.fromhex(digest(path)))
    return h.hexdigest()


def artifact(messages, name, key):
    for line in messages.splitlines():
        obj = json.loads(line)
        if obj["reason"] == "compiler-artifact" and obj["target"]["name"] == name:
            if key == "lib" and "lib" in obj["target"]["kind"]:
                return next(Path(p) for p in obj["filenames"] if p.endswith(".rlib"))
            if key == "example" and "example" in obj["target"]["kind"]:
                return Path(obj["executable"])
    raise RuntimeError(f"Cargo did not produce {name}")


def build(root, dest, current):
    dest.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("SCHWARTZ_")}
    env["CARGO_TARGET_DIR"] = str(dest / "target")
    features = COMMON + ("," + EXTRA if current else "")

    def cargo(*args):
        return run("cargo", "build", "--locked", "--offline", "--release",
                   "--no-default-features", "--message-format=json-render-diagnostics",
                   *args, cwd=root, env=env)

    print("Preparing", dest.name, features, flush=True)
    sha = sources(root)
    level = dest / "night.scw"
    cooker = artifact(cargo("--example", "slipstream", "--features", "levels"),
                      "slipstream", "example")
    run(cooker, level, "--night", cwd=root, env=env)
    lib = artifact(cargo("--lib", "--features", features), "schwartz", "lib")

    # Use this checkout's own EGL host and its exact Cargo artifact. The
    # tested source trees remain untouched, including the old release.
    for source in (root / "native/window.rs", HERE / "drive.rs", HERE.parent / "Temporal/png.rs"):
        shutil.copyfile(source, dest / source.name)
    executable = dest / "drive"
    flags = ["--cfg", "current"] if current else []
    run("rustc", "--edition=2021", "-Dwarnings", "-Copt-level=3", "-Clto=thin",
        "-Cpanic=abort", "-Cstrip=symbols", "--extern", f"schwartz={lib}",
        "-L", f"dependency={lib.parent}", *flags, "drive.rs", "-o", executable,
        cwd=dest, env=env)
    trace = run(executable, level, dest / "path.csv", "trace", "100")
    values = dict(line.split(" ", 1) for line in trace.splitlines())
    if not set(features.split(",")) <= set(values["Modules"].split(",")):
        raise RuntimeError("Unexpected module selection")
    if sha != sources(root):
        raise RuntimeError(f"{dest.name} sources changed while compiling. Retry the build.")
    return {
        "modules": values["Modules"].split(","),
        "railcars": int(values["Railcars"]),
        "levelBytes": level.stat().st_size,
        "levelSHA256": digest(level),
        "sourceSHA256": sha,
        "trajectorySHA256": digest(dest / "path.csv"),
    }


def prepare(baseline, work):
    if baseline == CURRENT:
        raise ValueError("Provide the separate local v0.1.0 release as --baseline")
    engines = {}
    for name, root in (("baseline", baseline), ("current", CURRENT)):
        engines[name] = build(root, work / name, name == "current")
    if engines["baseline"]["railcars"] != engines["current"]["railcars"]:
        raise RuntimeError("Railcar count mismatch")
    with (work / "baseline/path.csv").open() as a, (work / "current/path.csv").open() as b:
        for i, (row_a, row_b) in enumerate(zip(csv.reader(a), csv.reader(b), strict=True)):
            # Compare distance, camera, car, and wheel rotations. Both
            # releases may author different headlight positions.
            if row_a[:15] != row_b[:15]:
                raise RuntimeError(f"Unmatched car or camera trajectory at row {i}")
    return {
        "rustc": run("rustc", "--version").strip(),
        "driverSHA256": digest(HERE / "drive.rs"),
        "engines": engines,
    }
