#!/usr/bin/env python3
"""Verify the workload and reduce raw, unmodified frame observations to summary.json."""
from collections import defaultdict
from pathlib import Path
from statistics import median, mean
from math import ceil
import argparse
import csv
import hashlib
import json

cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument("folder", type=Path, help="Directory created by geometry-study")
folder = cli.parse_args().folder
profiles = ["original", "smooth", "cache384", "cache96", "leaves"]
paths = ["fixed", "orbit"]
raw = ["inputs.txt"]
result = {}

def rows(name):
    raw.append(name)
    with (folder / name).open(newline="", encoding="utf-8") as source:
        for record in csv.DictReader(source):
            yield {k : (v if k in {"profile", "path", "pose"} else float(v) if "." in v else int(v))
                   for k,v in record.items()}

def reduce_frames(records):
    def series(key):
        return [r[key] for r in records]
    wall = sorted(series("wall_ns"))
    def ms(ns):
        return round(ns / 1e6, 6)
    return {
        "frames": len(records),
        "median_ms": ms(median(wall)),
        "p95_ms": ms(wall[ceil(0.95 * len(wall)) - 1]),
        "mean_ms": ms(mean(wall)),
        "median_submit_ms": ms(median(series("submit_ns"))),
        "median_triangles": median(series("triangles")),
        "median_geometry_draws": median(series("geometry_draws")),
        "peak_mesh_bytes": max(series("mesh_bytes")),
        "peak_resident_pages": max(series("resident_pages")),
        "uploads": sum(series("uploads")),
        "bytes_read": sum(series("bytes_read")),
        "evictions": sum(series("evictions")),
        "frames_using_fallback": sum(n>0 for n in series("fallbacks")),
    }

if (folder/"frames.csv").is_file():
    groups = defaultdict(list)
    for r in rows("frames.csv"):
        sequence = profiles if r["round"] % 2 else profiles[::-1]
        assert 1 <= r["order"] <= 5 and 1 <= r["round"] <= 3
        assert sequence[r["order"] - 1] == r["profile"]
        assert r["wall_ns"] >= r["submit_ns"] > 0
        assert r["triangles"] > 0 and r["geometry_draws"] > 0
        groups[r["path"],r["profile"],r["round"]].append(r)
    assert len(groups) == len(paths) * len(profiles) * 3
    result["timing"] = {}
    for path in paths:
        result["timing"][path]={}
        for profile in profiles:
            batches = [groups[path,profile,i] for i in [1,2,3]]
            for batch in batches:
                assert [r["frame"] for r in batch] == list(range(180))
                if path == "fixed":
                    assert all(r["uploads"] == r["fallbacks"] == 0 for r in batch)
            values = reduce_frames(sum(batches, []))
            values["rounds"] = [reduce_frames(batch) for batch in batches]
            result["timing"][path][profile] = values
            print(f"{path:6} {profile:10}  p50 {values['median_ms']:.4f} ms  p95 {values['p95_ms']:.4f} ms  "
                  f"submit {values['median_submit_ms']:.4f} ms  {values['median_triangles']:,.0f} triangles")
if (folder/"pixels.csv").is_file():
    poses = list(rows("pixels.csv"))
    assert len(poses)==77
    result["quality"]={}
    for pose in poses:
        assert pose["intersection"] + pose["miss"] + pose["extra"] == pose["union"]
        assert abs(pose["iou"] - pose["intersection"] / pose["union"]) <= 0.000001
        if pose["profile"] in ("original","smooth"):
            assert pose["iou"] == 1
        if pose["profile"] in ("cache384","cache96") and pose["frame"] < 48:
            continue
        result["quality"].setdefault(pose["pose"],{})[pose["profile"]] = {
            k:v for k,v in pose.items() if k not in {"pose","profile"}}
    assert len(result["quality"]) == 7
    assert all(len(q)==5 for q in result["quality"].values())
    for name in profiles:
        r=result["quality"]["default"][name]
        print(f"camera {name:10}  IoU {r['iou']:.6f}  RGB MAE {r['mae']:.4f}  "
              f"{r['triangles']:,} triangles  {r['mesh_bytes']:,} bytes")
assert result, "No observations found"
result["sha256"] = {name:hashlib.sha256((folder/name).read_bytes()).hexdigest() for name in raw}
(folder/"summary.json").write_text(json.dumps(result,indent=2)+"\n", encoding="utf-8")
