"""Summarize fresh-launch, paired Lower Sector runs. See docs/card_coverage.md."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def summarize(logs, previous, current):
    order = ["a1", "b1", "b2", "a2", "a3", "b3"]
    result = {
        "order": order,
        "a": {"step": "07.4", "entrySHA256": digest(previous / "index.html")},
        "b": {"step": "08.1", "entrySHA256": digest(current / "index.html")},
        "units": "wall milliseconds per draw, GPU fence before and after each batch",
        "scope": "Full shipped builds with all changes. No attribution to a single feature.",
        "cases": {},
    }
    spec = None
    for run in order:
        data = json.loads((logs / run / "transfer.json").read_text())
        common = {key: data[key] for key in ["browser", "frames", "batches"]}
        if len(data["views"]) != 3:
            raise ValueError(f"{run} incomplete")
        for view in data["views"]:
            signature = common | {k: view[k] for k in ("profile", "backend", "device")}
            if spec is not None and signature != spec:
                raise ValueError(f"{run} changed device or settings")
            spec = signature
            station = {k: view[k] for k in ["width", "height", "time", "position"]}
            case = result["cases"].setdefault(view["shot"], station | {"modes": {}})
            if any(case[k] != station[k] for k in station):
                raise ValueError(f"{run} changed camera")
            for key, row in view["rows"].items():
                times = row["ms"]
                if len(times) != spec["batches"] or not all(0 < x < 60000 for x in times):
                    raise ValueError(f"{run} invalid timings")
                case["modes"].setdefault(key, {"batches": {}})["batches"][run] = times
    result["settings"] = spec
    for case in result["cases"].values():
        if len(case["modes"]) != 5:
            raise ValueError("Missing lighting recipe")
        for row in case["modes"].values():
            times = row["batches"]
            a, b = ([median(times[f"{arm}{i}"]) for i in [1, 2, 3]] for arm in "ab")
            row["previous"] = median(a)
            row["current"] = median(b)
            row["pairedChange"] = [round(y - x, 3) for x, y in zip(a, b)]
            row["fasterPairs"] = sum(y < x for x, y in zip(a, b))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("logs", "previous", "current"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    print(json.dumps(summarize(**vars(args)), indent=2))
