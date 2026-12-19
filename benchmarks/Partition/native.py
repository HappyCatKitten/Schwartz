#!/usr/bin/env python3
"""Compare Meridian's native file-backed and embedded delivery paths."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import re
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ENGINE = HERE.parents[1]
MODULES = "skies,water,bloom,taa,shadows,indirect,reflections"
CARGO = ["--offline", "--release", "--locked", "--features", "partition,levels"]


def run(*args):
    return subprocess.run(args, cwd=ENGINE, check=True, text=True, stdout=subprocess.PIPE).stdout


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def times(rows):
    ns = sorted(int(r["update_ns"]) for r in rows)
    return dict(updates=len(ns), median_us=statistics.median(ns)/1000,
                p95_us=ns[math.ceil(0.95 * len(ns))-1]/1000, max_us=ns[-1]/1000)


def route(out, pack):
    # Reuse the exact Cargo artifact for this feature set. Rustc only builds the probe.
    messages = run("cargo", "build", *CARGO, "--lib", "--message-format=json-render-diagnostics")
    library, = [name for msg in map(json.loads, messages.splitlines())
                if msg["reason"] == "compiler-artifact" and msg["target"]["name"] == "schwartz"
                for name in msg["filenames"] if name.endswith(".rlib")]
    probe = out / "probe"
    run("rustc", "--edition=2021", "-Copt-level=3", "-Cpanic=abort",
        "--extern", f"schwartz={library}", HERE / "native.rs", "-o", probe)
    log = run(probe, pack)
    (out / "updates.csv").write_text(log)
    rows = list(csv.DictReader(log.splitlines()))
    settled = [{k: int(v) for k, v in r.items() if k not in ("profile", "changed", "update_ns")}
               for r in rows if r["profile"] == "tour" and r["resident"] == r["wanted"]]
    check(len(settled) == 4, "Missing a settled tour stop")
    profiles = {p: [r for r in rows if r["profile"] == p] for p in ("file", "memory")}
    baseline = profiles["file"][:513]
    def signature(r):
        return {k: v for k, v in r.items() if k not in ("profile", "round", "update_ns")}
    results = {}
    for p, samples in profiles.items():
        check(len(samples) == 4 * 513, f"Incomplete {p} measurements")
        check(all(signature(r) == signature(baseline[i % 513]) for i, r in enumerate(samples)),
              f"Non-deterministic selection or I/O in {p}")
        results[p] = dict(all=times(samples), with_reads=times([r for r in samples if int(r["loaded"])]),
                          rounds=[times(samples[i:i+513]) for i in range(0, len(samples), 513)])
    last = baseline[-1]
    counters = {k: int(last[k]) for k in ("total_read", "total_evictions", "total_requests")}
    peaks = {k: max(int(r[k]) for r in baseline)
             for k in ("resident", "actors", "proxies", "bytes", "bytes_read", "loaded", "fallbacks")}
    return dict(tour=settled, traverse=dict(per_pass=counters, peaks=peaks, timings=results))


def match(log, pattern):
    m = re.search(pattern, log, re.MULTILINE)
    check(m, f"Missing counters for {pattern}")
    return m.groups()


def captures(out, scene, pack):
    players, binaries, renderer = {}, {}, None
    for name in ["file", "embedded"]:
        folder = out / name
        players[name] = folder / "city"
        log = run(sys.executable, ENGINE / "build.py", "--level", scene, "--partition", pack,
                  "--modules", MODULES, "--native-only", "--native", players[name],
                  "--report", folder / "plan.json", *(["--stream"] if name == "file" else []))
        (folder / "build.log").write_text(log)
        plan = json.loads((folder / "plan.json").read_text())
        check(plan["partition"]["sha256"] == digest(pack), "Partition digest mismatch")
        if name == "file":
            staged = folder / plan["partition"]["filename"]
            check(digest(staged) == digest(pack), "Staging changed the archive")
        binaries[name] = dict(executable=players[name].stat().st_size,
                              external_archive=pack.stat().st_size if name == "file" else 0)
    shots = {}
    for label, name, extra in [
        ("file", "file", []), ("embedded", "embedded", []),
        ("override", "embedded", ["--level", scene, "--partition", pack]),
        ("base", "file", ["--level", scene]),
        ("limited", "file", ["--cell-limit", "2", "--cell-requests", "1",
                             "--cell-near", "160", "--cell-far", "320"]),
    ]:
        path = out / f"{label}.ppm"
        log = run(players[name], "--headless", "--quality", "2", "--size", "960x540",
                  "--frames", "12", "--capture", path, *extra)
        (out / f"{label}.log").write_text(log)
        gpu, = match(log, r"^Renderer +(.+)$")
        check(renderer in (None, gpu), "Renderer changed")
        renderer = gpu
        magic, size, maximum, rgb = path.read_bytes().split(b"\n", 3)
        check((magic, size, maximum, len(rgb)) == (b"P6", b"960 540", b"255", 960 * 540 * 3),
              "Invalid capture")
        draws, triangles = match(log, r"(\d+) draws \| (\d+) visible triangles")
        result = dict(rgb_sha256=hashlib.sha256(rgb).hexdigest(),
                      draws=int(draws), visible_triangles=int(triangles))
        if label == "base":
            check("\nPartition " not in log, "Replacement scene kept its bundled partition")
        else:
            values = match(log, r"^Partition (\d+)/(\d+) cells, (\d+)/(\d+) actors, (\d+) proxies, "
                                r"(\d+) fallbacks, (\d+) limited\nWorld (\d+) detail bytes, (\d+) bytes read, "
                                r"(\d+) evictions, (\d+) faults, (\d+) requests")
            fields = ("resident", "cells", "actors", "source_actors", "proxies", "fallbacks", "limited",
                      "bytes", "total_read", "evictions", "faults", "requests")
            result.update(zip(fields, map(int, values), strict=True))
            check(not result["faults"] and result["total_read"] < pack.stat().st_size,
                  "Expected fault-free partial reads")
        shots[label] = result
    check(shots["file"] == shots["embedded"] == shots["override"], "Capture or counter mismatch")
    check(shots["limited"]["resident"] == 2 and shots["limited"]["fallbacks"], "Budget was ignored")
    check(len({shot["rgb_sha256"] for shot in shots.values()}) == 3, "Missing visual response")
    return dict(renderer=renderer, modules=plan["native_modules"], binary_bytes=binaries,
                size=[960, 540], quality=2, frames=12, images=shots)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="New directory for outputs")
    parser.add_argument("--cpu-only", action="store_true", help="Run the residency checks without EGL")
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True)
    scene, pack = out / "meridian.scw", out / "meridian.scpart"
    print(run("cargo", "run", *CARGO, "--example", "meridian", "--", scene, pack))
    inputs = {path.name: dict(bytes=path.stat().st_size, sha256=digest(path)) for path in [scene, pack]}
    cpu = next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                if line.startswith("model name")), "unknown") if Path("/proc/cpuinfo").exists() else "unknown"
    result = dict(cpu=cpu, rustc=run("rustc", "--version").strip(), inputs=inputs, **route(out, pack))
    if not args.cpu_only:
        result["captures"] = captures(out, scene, pack)
    (out / "native.json").write_text(json.dumps(result, indent=2) + "\n")
    print(out / "native.json")


if __name__ == "__main__":
    main()
