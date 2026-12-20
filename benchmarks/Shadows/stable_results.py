"""Verify every South Arcade frame and paired capture, then summarise the run."""

import argparse
from hashlib import sha256
import json
from math import atan, degrees, isclose
from pathlib import Path
from statistics import mean
from struct import unpack_from


VIEWS = ("near", "far", "return", "low", "edit")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify_photos(root, trial, mode, size):
    expected = {mode + "-" + view + suffix + ".png"
                for view in VIEWS for suffix in ("", "-visibility")}
    require(expected == set(trial["photos"]), f"{mode} capture set")
    for name in sorted(expected):
        data = (root / name).read_bytes()
        require(data.startswith(b"\x89PNG\r\n\x1a\n") and unpack_from(">II", data, 16) == size,
                f"{name} dimensions")
        require(sha256(data).hexdigest() == trial["photos"][name], f"{name} digest")


def recovered(frames, field):
    """First 1-based frame after which the selected count stays at zero."""
    last_miss = max((i for i, f in enumerate(frames, 1) if f[field]), default=0)
    return last_miss + 1 if last_miss < len(frames) else None


def inspect(r, mode, gpu):
    trial = r[mode]
    def check(ok, name):
        require(ok, f"{mode} {name}")

    records = trial["records"]
    check(len(records) == (191 if gpu else 150), "frame count")
    result = {"device": trial["device"], "frames": len(records)}
    for f in records:
        check(f["enabled"] == (mode == "after"), "feature selection")
        check(0 <= f["drawn"] <= 3 and f["requested"] <= 44 and f["resident"] <= 64,
              "budget")
        check(f["near"] + f["far"] == f["requested"], "level split")
        check(0 <= f["missing"] == f["requested"] - f["hits"] - f["drawn"] + f["refreshed"],
              "cache misses")
        check(0 <= f["misses"] <= f["samples"] == f["inner"] + f["outer"], "receivers")
    for label in VIEWS:
        shot = trial["shots"][label]
        frames = [f for f in records if f["label"] == label]
        check([f["debug"] for f in frames] == [6] * 28 + ([8] if gpu else []) + [0, 6],
              f"{label} passes")
        frames = frames[:28]
        first, last = frames[0], frames[-1]
        z, span = (60, 16) if label == "far" else (8, 7)
        expected = [0, 3.35, z, 0, 0, degrees(2 * atan(span / (2 * z)))]
        for f in frames:
            check(len(f["camera"]) == 6 and all(isclose(p, q, abs_tol=0.0001)
                  for p, q in zip(f["camera"], expected)), f"{label} camera")
            check(f["sun"] == [118, 7 if label in ("low", "edit") else 17], f"{label} sun")
        draws = sum(f["drawn"] for f in frames)
        ready = recovered(frames, "missing")
        check(shot["first"] == first and shot["last"] == last, f"{label} markers")
        check(ready and ready == shot["recovery"] and draws == shot["draws"], f"{label} recovery")
        info = result[label] = {
            "ready": ready, "draws": draws, "initialMissing": first["missing"],
            "initialInvalidated": first["invalidated"], "near": last["near"],
            "far": last["far"], "retained": last["retained"],
        }
        if gpu:
            check(last["samples"] > 0 and not last["misses"], f"{label} receiver holes")
            info.update(receiverReady=recovered(frames, "misses"), initialMisses=first["misses"],
                        samples=last["samples"], misses=last["misses"], outer=last["outer"],
                        blend=last["weight"], uncovered=shot["unmapped"],
                        contrast=shot["rail"]["contrast"], branchEdges=shot["branches"])
    if gpu:
        jitter, drift = trial["jitter"], trial["drift"]
        travel = [f for f in records if f["label"] == "travel"]
        steps = [f for f in records if f["label"] == "sun"]
        check(len(drift) == len(steps) == 20 and len(jitter) == len(travel) == 16, "motion length")
        for i, f in enumerate(travel, 1):
            check(isclose(f["camera"][0], 7 * i / r["height"], abs_tol=1e-5), "wall displacement")
        for i, f in enumerate(steps, 1):
            check(isclose(f["sun"][0], 118 + 0.00005 * i, abs_tol=1e-5), "solar displacement")
        result["hubs"] = trial["shots"]["edit"]["hubs"]
        result["motion"] = {
            "travelMAE": mean(jitter), "sunMAE": mean(f["shimmer"] for f in drift),
            "sunLoss": mean(f["loss"] for f in drift), "held": sum(f["held"] for f in drift),
            "draws": sum(f["drawn"] for f in drift),
            "maxSunErrorRad": max(f["sunErrorRadians"] for f in steps),
        }
    return result


def compare(before, after, gpu):
    # Both APIs must handle an edit locally. WebGL has no receiver packets.
    edit = after["edit"]
    require(0 < edit["initialInvalidated"] < 8 and edit["draws"] < before["edit"]["draws"]
            and edit["ready"] == 1, "local edit")
    require(after["far"]["far"] > 0 and after["return"]["retained"] > 0, "levels and retention")
    if not gpu:
        return
    for name in ("near", "far", "return", "low"):
        b, a = before[name], after[name]
        require(a["contrast"] > 0.20 and a["contrast"] > b["contrast"] + 0.15, f"{name} rails")
        require(a["uncovered"] < 0.01 and a["ready"] <= b["ready"], f"{name} coverage")
    far = after["far"]
    require(far["outer"] > far["samples"] * 0.80 and far["blend"] > 0.9, "far receivers")
    require(far["branchEdges"] > before["far"]["branchEdges"] * 1.5, "far foliage")
    require(after["return"]["ready"] < before["return"]["ready"], "return cut")
    a, b = after["motion"], before["motion"]
    require(a["travelMAE"] < 1 / 255 and a["travelMAE"] < b["travelMAE"], "travel shimmer")
    require(a["sunMAE"] < b["sunMAE"] * 0.1 and a["held"] > 0
            and 0 < a["maxSunErrorRad"] < 0.0001, "sun shimmer")
    hubs = after["hubs"]
    require(hubs["original"]["old"] < 0.1 and hubs["original"]["moved"] > 0.9, "old shadow")
    for event in ("initial", "settled"):
        require(hubs[event]["old"] > 0.9 and hubs[event]["moved"] < 0.1, f"{event} shadow")


def summarize(root):
    data = (root / "results.json").read_bytes()
    r = json.loads(data)
    require(r["api"] in ("WebGPU", "WebGL 2"), "API")
    gpu = r["api"] == "WebGPU"
    result = {k: r[k] for k in ("api", "width", "height", "browser", "sdk")}
    result["reportSHA256"] = sha256(data).hexdigest()
    for mode in ("before", "after"):
        verify_photos(root, r[mode], mode, (r["width"], r["height"]))
        result[mode] = inspect(r, mode, gpu)
    for a, b in zip(r["before"]["records"], r["after"]["records"]):
        for key in ("label", "camera", "sun", "debug"):
            require(a[key] == b[key], f"unmatched {key}")
    require(result["before"]["device"] == result["after"]["device"], "device changed")
    compare(result["before"], result["after"], gpu)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", type=Path, nargs="+")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    reports = [summarize(path) for path in args.runs]
    require(len({r["sdk"] for r in reports}) == 1, "SDK changed between runs")
    data = json.dumps(reports, indent=2, allow_nan=False) + "\n"
    if args.out:
        args.out.write_text(data, encoding="utf-8")
    else:
        print(data, end="")


if __name__ == "__main__":
    main()
