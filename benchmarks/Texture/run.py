#!/usr/bin/env python3
"""Build a self-contained texture test site and compare native delivery modes."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE).stdout


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def library():
    log = run("cargo", "build", "--release", "--lib", "--offline", "--locked",
              "--features", "levels,texture_stream", "--message-format=json-render-diagnostics")
    path, = [name for msg in map(json.loads, log.splitlines())
             if msg["reason"] == "compiler-artifact" and msg["target"]["name"] == "schwartz"
             for name in msg["filenames"] if name.endswith(".rlib")]
    return path


def compile_tool(out, lib, src):
    program = out / src.stem
    run("rustc", "--edition=2021", "-Copt-level=3", "-Cpanic=abort",
        "--extern", f"schwartz={lib}", src, "-o", program)
    return program


def timings(rows):
    ns = sorted(int(r["ns"]) for r in rows)
    return dict(count=len(ns), median_us=statistics.median(ns)/1000,
                p95_us=ns[math.ceil(0.95*len(ns))-1]/1000)


def sweep(out, lib, pack):
    log = run(compile_tool(out, lib, HERE / "probe.rs"), pack)
    (out / "updates.csv").write_text(log)
    rows = list(csv.DictReader(log.splitlines()))
    first = rows[:129]

    def counters(r):
        return {k: int(v) for k, v in r.items() if k not in ("source", "round", "ns")}

    results = {}
    for key in ["file", "memory"]:
        samples = [r for r in rows if r["source"] == key]
        require(len(samples) == 4*129, f"Incomplete {key} probe")
        require(all(counters(r) == counters(first[i % 129]) for i, r in enumerate(samples)),
                f"Different cache decisions in {key} round")
        hits = [r for r in samples if not int(r["requested"])]
        reads = [r for r in samples if int(r["requested"])]
        results[key] = dict(all=timings(samples), without_reads=timings(hits), with_reads=timings(reads),
                            rounds=[timings(samples[i:i+129]) for i in range(0, len(samples), 129)])
    peak = {k: max(int(r[k]) for r in first) for k in ("resident", "bytes", "uploads", "fallbacks")}
    return dict(peak=peak, last=counters(first[-1]), timings=results)


def package(out, web, native, external):
    label = "streamed" if external else "embedded"
    plan = out / (label + ".json")
    args = [sys.executable, "build.py", "--game", out / "panel.toml", "--report", plan]
    if web:
        args += ["--compact", "--sdk-only", "--sdk", out/"web"/(label+".mjs")]
    if native:
        args += ["--native", out/"native"/label]
    if not web:
        args.append("--native-only")
    if external:
        args.append("--stream")
    print(run(*args))
    report = json.loads(plan.read_text())
    require(report["texture"]["sha256"] == digest(out/"panel.sctex"), "Texture digest changed")
    if external:
        for directory in (["web"] if web else []) + (["native"] if native else []):
            path = out / directory / report["texture"]["filename"]
            require(digest(path) == report["texture"]["sha256"], "Staged archive differs")
    return report


def match(log, pattern):
    m = re.search(pattern, log, re.MULTILINE)
    require(m, "Missing renderer counters for " + pattern)
    return m.groups()


def captures(out, scene, pack):
    results, images, gpu = {}, {}, None
    for name, player, extra in [
        ("embedded", "embedded", []), ("streamed", "streamed", []),
        ("explicit", "embedded", ["--level", scene, "--texture", pack]),
        ("root", "streamed", ["--texture-pages", "1"]),
        ("plain", "embedded", ["--level", scene]),
    ]:
        path = out / (name + ".ppm")
        log = run(out / player, "--headless", "--frames", "24", "--quality", "2",
                  "--size", "640x360", "--capture", path, *extra)
        (out / (name+".log")).write_text(log)
        renderer, = match(log, r"^Renderer +(.+)$")
        require(gpu is None or renderer == gpu, "Graphics driver changed")
        gpu = renderer
        magic, size, maximum, rgb = path.read_bytes().split(b"\n", 3)
        require((magic, size, maximum, len(rgb)) == (b"P6", b"640 360", b"255", 640*360*3), "Bad capture")
        images[name] = rgb
        result = dict(rgb_sha256=hashlib.sha256(rgb).hexdigest())
        if name == "plain":
            require("\nTexture " not in log, "Replacement scene kept its bundled texture")
        else:
            fields = ("resident", "tiles", "bytes", "fallbacks", "limited", "total_read",
                      "total_uploads", "total_evictions", "total_faults", "total_requests")
            counters = match(log, r"^Texture (\d+)/(\d+) tiles, (\d+) bytes resident, (\d+) fallbacks, "
                                  r"(\d+) limited\nTexture (\d+) bytes read, (\d+) uploads, (\d+) evictions, "
                                  r"(\d+) faults, (\d+) requests")
            result.update(zip(fields, map(int, counters), strict=True))
            require(not result["total_faults"] and result["total_read"] < pack.stat().st_size,
                    "Expected partial reads without faults")
        results[name] = result
    require(results["embedded"] == results["streamed"] == results["explicit"], "Delivery paths disagree")
    require(results["root"]["resident"] == 1 and results["root"]["fallbacks"], "Missing mip fallback")
    require(len(set(images.values())) == 3, "Missing visual response")
    changed = sum(a != b for a, b in zip(images["root"], images["embedded"], strict=True))
    return dict(renderer=gpu, size=[640, 360], quality=2, frames=24,
                changed_channels_from_root=changed, images=results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="New directory for all generated files")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--web-only", action="store_true", help="Skip the Linux EGL player and native timings")
    mode.add_argument("--native-only", action="store_true", help="Skip Wasm and the test site")
    args = parser.parse_args()
    out = args.directory.resolve()
    out.mkdir(parents=True)
    lib = library()
    scene, pack = out/"panel.scw", out/"panel.sctex"
    run(compile_tool(out, lib, ROOT/"tools"/"texture_fixture.rs"), scene, pack)
    (out/"panel.toml").write_text('[game]\ntitle="UV panel"\nlevel="panel.scw"\n'
                                  'texture="panel.sctex"\n[engine]\nmodules=[]\n')
    web, native = not args.native_only, not args.web_only
    plans = {label: package(out, web, native, label == "streamed") for label in ["embedded", "streamed"]}
    report = plans["streamed"]
    info = dict(compiler=run("rustc", "--version").strip(), texture=report["texture"],
                level_bytes=scene.stat().st_size, level_sha256=digest(scene))
    if web:
        folder = out/"web"
        files = [HERE/"index.html", HERE/"measure.mjs", ROOT/"tests"/"texture_web.mjs"]
        for file in files:
            shutil.copyfile(file, folder/file.name)
        build = dict(**info, modules=report["modules"], wasm_bytes=report["wasm_bytes"],
                     sdk_bytes={k: p["sdk_bytes"] for k, p in plans.items()},
                     sdk_sha256={k: digest(folder/(k+".mjs")) for k in plans})
        (folder/"build.json").write_text(json.dumps(build, indent=2)+"\n")
        print("Browser benchmark", folder)
    if native:
        folder = out/"native"
        cpu = next((s.split(":", 1)[1].strip() for s in Path("/proc/cpuinfo").read_text().splitlines()
                    if s.startswith("model name")), "unknown")
        report = dict(**info, cpu=cpu, modules=report["native_modules"],
                      executable_bytes={k: p["native_bytes"] for k, p in plans.items()},
                      **captures(folder, scene, pack), sweep=sweep(folder, lib, pack))
        (folder/"native.json").write_text(json.dumps(report, indent=2)+"\n")
        print("Native report", folder/"native.json")


if __name__ == "__main__":
    main()
