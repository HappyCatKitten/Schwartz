"""Rebuild both hierarchies, verify each replacement and compare equal-budget cuts."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
SAND = "SM_sand_rocks_small_04"
SCANS = ("SM_coastal_cliff_05", "SM_coastal_cliff_02_d", "SM_coastal_cliff_04",
         "SM_coast_rocks_03", "SM_sand_rocks_small_01", SAND)


def cases(cove):
    yield "grid-256", None, None, 768, 60_000
    for name, budget in (("headland", 120_000), ("outcrop", 32_000)):
        yield name, ROOT / "games" / "windward" / (name + ".scmesh"), None, 768, budget
    if cove:
        scene = json.loads((cove / "lab/scene.json").read_text(encoding="utf-8"))
        meta = json.loads((cove / "cooked/meta.json").read_text(encoding="utf-8"))
        models = [k.split("/")[-1] for k in scene["meshes"] if k.startswith("/Game/")]
        near = {r["first"]: r["file"] for r in meta["detail"] if r["tier"] == 2}
        for name in SCANS:
            slot = models.index(name)
            first = max(i for i in near if i <= slot)
            yield name, cove / "cooked" / near[first], slot - first, 4096, 65_536 if name == SAND else 40_000


def metrics(report, motion):
    """Match the human-readable cluster_bench lines, fail closed on a format change."""
    def read(pattern):
        match = re.search("^" + pattern, report, re.MULTILINE)
        if not match:
            raise ValueError(f"Missing benchmark line {pattern!r} in\n{report}")
        return [float(s) if "." in s else int(s) for s in match.groups()]

    _, source = read(r"(\d+) vertices, (\d+) triangles,")
    pages, depth, archive = read(r"(\d+) pages in (\d+) levels, (\d+) stored bytes")
    build, startup, first = read(r"Build ([\d.]+) ms, parse .*first draw (\d+) bytes with (\d+) triangles")
    draws, tris, keep = read(r"Distance 2.00R, (\d+) draws, (\d+) triangles, (\d+) resident pages")
    checks, = read(r"Passed (\d+) complete")
    if checks != (pages - 1) // 2:
        raise ValueError("Missing replacement checks")
    row = dict(sourceTriangles=source, pages=pages, levels=depth, buildMs=build,
               archiveBytes=archive, startupBytes=startup, boundaries=checks)
    if "paired seam" in report:
        row["charts"], row["seams"], row["unmatched"] = read(
            r"Source (\d+) charts, (\d+) internal seams, (\d+) unmatched half edges")
        row["pairedEdges"], = read(r"Passed .* with (\d+) paired seam contractions")
    for label in ("root", "2R", "leaves"):
        count, samples, mean, p95, peak, angular = read(label + r"\s+(\d+)\s+(\d+)" + r"\s+([\d.]+)" * 4)
        if count != {"root": first, "2R": tris, "leaves": source}[label]:
            raise ValueError(f"Inconsistent audit for {label}")
        row[label] = dict(triangles=count, samples=samples, mean=mean, p95=p95, max=peak, maxPx=angular)
    row["2R"].update(draws=draws, resident=keep)
    if motion:
        row["motion"] = {}
        for angle in [5, 75]:
            views = {}
            for mode in ["fresh", "retained"]:
                values = read(rf"Motion {angle} deg {mode}, far (\d+), mean (\d+), peak (\d+), "
                              r"changes (\d+), entered (\d+), root flips (\d+)")
                keys = ["far", "mean", "peak", "changes", "entered", "rootFlips"]
                views[mode] = dict(zip(keys, values, strict=True))
            if views["fresh"]["rootFlips"] != 40 or views["retained"]["rootFlips"] != 0:
                raise ValueError(f"{angle}° root crossing did not exercise hysteresis")
            row["motion"][str(angle)] = views
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cove", type=Path, help="Local workspace containing cooked tier-two bundles")
    parser.add_argument("--out", type=Path, default=ROOT / "dist/hierarchy.json")
    parser.add_argument("--all-samples", action="store_true", help="Visit all corners and centroids")
    args = parser.parse_args()
    subprocess.run(["cargo", "build", "--release", "--locked", "--features", "clusters,levels",
                    "--example", "cluster_bench"], cwd=ROOT, check=True)
    name = "cluster_bench.exe" if sys.platform == "win32" else "cluster_bench"
    binary = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release/examples" / name
    report = dict(compiler=subprocess.check_output(["rustc", "-V"], text=True).strip(),
                  allSamples=args.all_samples, pages=512, errorPx=0, focalPx=720, cases={})
    for key, path, slot, leaf, triangles in cases(args.cove):
        row = dict(leaf=leaf, triangles=triangles, compact=slot is None)
        flags = ["--leaf", str(leaf), "--triangles", str(triangles), "--error-px", "0",
                 "--audit-all" if args.all_samples else "--audit"]
        if path:
            with path.open("rb") as f:
                row["sha256"] = hashlib.file_digest(f, "sha256").hexdigest()
            row["file"] = path.name
            flags += ["--model", path]
        else:
            flags += ["--grid", "256"]
        if slot is None:
            flags.append("--compact")
        else:
            row["mesh"] = slot
            flags += ["--mesh", str(slot)]
        motion = key in SCANS[:4]
        if motion:
            flags.append("--motion")
        for kind in ("spatial", "graph"):
            job = subprocess.run([binary, *flags, *(["--graph"] if kind == "graph" else [])],
                                 capture_output=True, text=True)
            if job.returncode:
                # The release cooker cannot encode this 12k-chart root in a 65,536-triangle page.
                if key == SAND and kind == "spatial" and "patch has too many fixed seams" in job.stderr:
                    row[kind] = dict(error="patch has too many fixed seams")
                    continue
                raise RuntimeError(f"{key} {kind}\n{job.stdout}\n{job.stderr}")
            m = row[kind] = metrics(job.stdout, motion)
            if m["2R"]["triangles"] > triangles or m["2R"]["resident"] > report["pages"]:
                raise ValueError(f"{key} exceeded budget")
            print(f"{key:24} {kind:8} {m['startupBytes']:9,} B root with directory, "
                  f"{m['2R']['triangles']:7,} triangles at 2R, mean {m['2R']['mean']:.7f}", flush=True)
        report["cases"][key] = row
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
