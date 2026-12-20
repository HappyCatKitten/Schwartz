#!/usr/bin/env python3
"""Verify complete browser runs and derive a compact, reproducible plot."""
import argparse
import hashlib
import json
import math
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
PROFILES = ("constrained", "balanced", "quality")
SERIES = ("district", "repeated")
RUNS = [(profile, series) for profile in PROFILES for series in SERIES]
FIXED = ("count", "visible", "uniqueMeshes", "uniqueTriangles", "sourceTriangles",
         "drawn", "primary", "pages", "meshGPU", "cells", "detailActors", "proxies",
         "admissionLimited")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def stats(samples):
    require(samples and all(math.isfinite(x) and x >= 0 for x in samples), "Invalid timing")
    ordered = sorted(samples)
    return {
        "median": ordered[math.ceil(len(samples) * 0.5) - 1],
        "p95": ordered[math.ceil(len(samples) * 0.95) - 1],
        "max": ordered[-1],
        "worstFrame": samples.index(ordered[-1]),
    }


def verify_images(root, images):
    for image in images.values():
        path = (root / image["path"]).resolve()
        require(path.parent == root.resolve() and path.suffix == ".png", "Unexpected image path")
        require(hashlib.sha256(path.read_bytes()).hexdigest() == image["sha256"],
                "Image changed since capture")


def gallery_matches(data, first):
    image = data["result"]
    require(data["inputs"] == first["inputs"] and data["browser"] == first["browser"],
            "Gallery and measurements use different inputs")
    require(image["adapter"] == first["runs"][0]["adapter"] and
            image["pose"] == first["runs"][0]["pose"], "Gallery device or pose mismatch")
    require((image["width"], image["height"], image["frames"]) == (1920, 1080, 24),
            "Unexpected gallery sampling")
    a, b = image["proof"]["roots"], image["proof"]["streamed"]
    require(a["visible"] == b["visible"] == image["count"] == 24 and
            0 < a["triangles"] < b["triangles"] and image["readerBytes"] == image["rangeBytes"],
            "Invalid gallery proof")


def pack(directory):
    report = json.loads((directory / "scale.json").read_bytes())
    require(report["hardware"] and not report["quick"], "Expected a full hardware run")
    for run in report["runs"]:
        verify_images(directory, run["images"])
        for row in run["rows"]:
            t = row.pop("timings")
            for key, name in (("warm", "serial"), ("submit", "cpuSubmit"), ("loading", "loading")):
                require(row.pop(name) == stats(t[key]), "Incorrect timing summary")
            require(row.pop("rounds") == [stats(t["warm"][i:i + 32]) for i in range(0, 96, 32)],
                    "Incorrect warm-round summary")
            # Chromium records these spans to 0.1 ms. Integer microseconds
            # preserve the reported precision without floating point tails.
            row["us"] = {key: [round(ms * 1000) for ms in samples] for key, samples in t.items()}
            for key in ("setupMs", "settleMs"):
                row[key] = round(row[key], 3)
    return report


def checked(run):
    rows = run["rows"]
    district = run["seriesName"] == "district"
    refusal = run.get("refused")
    require(run["hardware"] and "swiftshader" not in run["adapter"].lower(), "Unexpected adapter")
    require(run["city"]["cells"] == 575 and run["city"]["actors"] == 57629, "District changed")
    expected = [1, 8, 24, 48, 80, 112, 128, 160, 200] if district else [
        1, 16, 64, 256, 512, 1024, 2048, 4096]
    if refusal:
        n = refusal["at"] - 1
        require(district and rows[-1]["count"] == n, "Unverified refusal")
        require(refusal["pinned"] == rows[-1]["rootGPU"] and
                refusal["limit"] == run["budget"]["gpuBytes"] and
                refusal["pinned"] <= refusal["limit"] < refusal["pinned"] + refusal["addition"],
                "Refused root did not exceed the pinned budget")
        expected = [count for count in expected if count < n] + [n]
    require([row["count"] for row in rows] == expected, "Missing steps")
    previous = run["city"]["initialBytes"]
    for row in rows:
        n = row["count"]
        require(row["visible"] == row["selectedInstances"] == n, "Missing visible instances")
        require(row["pixels"] >= n and row["detailPixels"] and row["proxyPixels"], "Missing coverage")
        require(row["uniqueMeshes"] == (n if district else 1), "Unique model count changed")
        require(row["sourceTriangles"] == row["uniqueTriangles"] * (1 if district else n),
                "Incorrect source triangle total")
        require(0 < row["drawn"] <= row["submittedLimit"] and row["primary"] >= row["drawn"],
                "Invalid triangle selection")
        t = row["traversal"]
        require(t["active"] and t["grouped"] and not t["fallback"] and t["bytes"] > 0,
                "No grouped GPU traversal on the measured frame")
        require(row["rootGPU"] <= row["meshGPU"] <= row["gpu"] and
                row["pages"] >= row["uniqueMeshes"], "Root residency mismatch")
        for key, value in row["peak"].items():
            limit = "networkBytes" if key in ("pendingBytes", "transferBytes") else key
            require(value <= run["budget"][limit], "Exceeded " + key)
        detail = row["cellBytes"] + row["meshBytes"] - row["meshInitial"]
        require(detail - previous == row["detailGrowth"] >= 0, "Inconsistent detail growth")
        previous = detail
        u = row["us"]
        require(len(u["warm"]) == len(u["submit"]) == 96 and
                len(u["loading"]) == row["settleFrames"] > 0, "Incomplete measurements")
        require(all(0 <= cpu <= wall for cpu, wall in zip(u["submit"], u["warm"])),
                "Submission exceeds serial interval")
        if district and n == 24:
            a, b = row["proof"]["roots"], row["proof"]["streamed"]
            require(a["visible"] == b["visible"] == n and b["triangles"] > a["triangles"],
                    "Unmatched proof frames")
    size = rows[-1]["meshBytes"] + rows[-1]["cellBytes"] + (refusal or {}).get("initialBytes", 0)
    require(size == run["readerBytes"] == run["rangeBytes"], "HTTP volume disagreement")
    return rows


def summary(reports):
    require(len(reports) == 3, "Use three independent launches")
    for report in reports:
        require(report["hardware"] and not report["quick"] and report["version"] == 1, "Invalid run")
        require(report["browser"] == reports[0]["browser"] and report["inputs"] == reports[0]["inputs"],
                "Mixed browsers or assets")
        require([(r["profile"], r["seriesName"]) for r in report["runs"]] == RUNS, "Missing series")
    web = {"width": 960, "height": 540, "launches": len(reports), "series": []}
    first = reports[0]["runs"][0]
    for runs in zip(*(report["runs"] for report in reports)):
        base = runs[0]
        for run in runs:
            require((run["width"], run["height"]) == (960, 540) and
                    run["adapter"] == first["adapter"] and run["pose"] == first["pose"],
                    "Changed view or adapter")
            require(run["images"] == base["images"] and run.get("refused") == base.get("refused"),
                    "Captures or refusal boundary changed")
        lines = [checked(r) for r in runs]
        points = []
        for rows in zip(*lines, strict=True):
            point = {k: rows[0][k] for k in FIXED}
            for row in rows:
                require(all(row[k] == point[k] for k in FIXED), "Unstable settled result")
            def time(field, quantile):
                values = [stats(row["us"][field])[quantile] for row in rows]
                return (max(values) if quantile == "max" else median(values)) / 1000
            point.update(
                rangeBytes=median(row["cellBytes"] + row["meshBytes"] for row in rows),
                medianMs=time("warm", "median"), p95Ms=time("warm", "p95"),
                worstMs=time("warm", "max"), loadWorstMs=time("loading", "max"),
                submitMs=time("submit", "median"), setupMs=median(row["setupMs"] for row in rows),
                settleMs=median(row["settleMs"] for row in rows),
                traversalBytes=median(row["traversal"]["bytes"] for row in rows))
            points.append(point)
        if base.get("refused"):
            points[-1]["rangeBytes"] += base["refused"]["initialBytes"]
        web["series"].append({"profile": base["profile"], "seriesName": base["seriesName"],
                              "refused": base.get("refused"), "points": points})
    return web


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launches", type=Path, nargs="*")
    parser.add_argument("--out", type=Path, help="Directory for regenerated reports")
    parser.add_argument("--gallery", type=Path, help="Separate full-resolution capture directory")
    args = parser.parse_args()
    if args.launches:
        if not args.out or not args.gallery:
            parser.error("Supply --gallery and choose --out to retain the new reports")
        reports = [pack(directory) for directory in args.launches]
        web = summary(reports)
        args.out.mkdir(exist_ok=True, parents=True)
        gallery = json.loads((args.gallery / "gallery.json").read_bytes())
        verify_images(args.gallery, gallery["result"]["images"])
        gallery_matches(gallery, reports[0])
        for name, value in (("scale-web", web), ("scale-results", reports), ("scale-gallery", gallery)):
            # One record per line keeps the samples intact and the payload small.
            raw = json.dumps(value, separators=(",", ":"), allow_nan=False)
            raw = raw.replace('},{"count":', '},\n{"count":')
            (args.out / (name + ".json")).write_text(raw + "\n")
    else:
        reports = json.loads((HERE / "scale-results.json").read_bytes())
        gallery_matches(json.loads((HERE / "scale-gallery.json").read_bytes()), reports[0])
        web = summary(reports)
        require(web == json.loads((HERE / "scale-web.json").read_bytes()), "Stale plot")
    for series in web["series"]:
        point = series["points"][-1]
        print(series["profile"], series["seriesName"], *(point[k] for k in (
            "count", "sourceTriangles", "drawn", "rangeBytes", "pages",
            "submitMs", "medianMs", "p95Ms", "worstMs", "loadWorstMs")))


if __name__ == "__main__":
    main()
