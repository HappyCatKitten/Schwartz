"""Collect paired Lightwalk runs, verify their frames and regenerate the summary."""

from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from statistics import median

HERE = Path(__file__).parent
LAYERS = ("near", "far")
FIELDS = ("spacing occupied active limit relit fresh visible queued queuedVisible "
          "oldest slices rays retained scrolled cold").split()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def encode(sample):
    return [*sample["origin"], *(int(sample[f]) if f in ("scrolled", "cold")
                                  else sample[f] for f in FIELDS)]


def collect(folders, walk, gallery):
    record = {"schema": 1, "columns": ["x", "y", "z", *FIELDS], "routes": {}}
    for name, sources in (("fast", folders), ("walk", [walk]), ("gallery", [gallery])):
        route = record["routes"][name] = {"devices": {}, "samples": {}}
        expected = ["webgpu"] if name == "gallery" else ["webgpu", "webgl2"]
        for folder in sources:
            raw = json.loads((folder / "volume.json").read_bytes())
            require(raw["schema"] == 1 and not raw["quick"] and
                    raw["walk"] == (name == "walk") and raw["gallery"] == (name == "gallery"),
                    f"Wrong run type in {folder}")
            for key in ("sdk", "browser"):
                require(record.setdefault(key, raw[key]) == raw[key], f"{key} changed")
            require([r["backend"] for r in raw["results"]] == expected, "Unexpected device list")
            if len(expected) > 1:
                cross = raw["crossBackend"]
                require(route.setdefault("crossBackend", cross) == cross, "Image deltas changed")
            for r in raw["results"]:
                api, images = r["backend"], r["images"]
                require(record.setdefault("options", r["options"]) == r["options"], "Budget changed")
                resolution = [r["width"], r["height"]]
                require(route.setdefault("size", resolution) == resolution, "View size changed")
                for tag, data in images.items():
                    path = f"{api}-{tag}.png"
                    require(data["path"] == path and Path(path).name == path, "Unexpected image")
                    binary = (folder / path).read_bytes()
                    require(sha256(binary).hexdigest() == data["sha256"], f"Wrong image {path}")
                    require([int.from_bytes(binary[i:i + 4], "big") for i in (16, 20)] == resolution,
                            "Incorrect capture dimensions")
                device = {k: r[k] for k in ("adapter", "images", "difference")}
                require(route["devices"].setdefault(api, device) == device, "Unstable images")
                path = [[e["name"], e["pose"], len(e["frames"]), e["recovered"]] for e in r["events"]]
                frames = [f for e in r["events"] for f in e["frames"]]
                levels = [[encode(f[k]) for k in LAYERS] for f in frames]
                require(route.setdefault("path", path) == path, "Camera or recovery changed")
                require(route.setdefault("levels", levels) == levels, "Lighting telemetry changed")
                timing = [[f["submitUs"], f["serialUs"]] for f in frames]
                route["samples"].setdefault(api, []).append(timing)
    return record


def timing(samples, first, last):
    rows = [[sum(frame[i] for frame in run[first:last]) / 1000 for i in range(2)]
            for run in samples]
    return {"submitMs": median(r[0] for r in rows), "serialMs": median(r[1] for r in rows),
            "worstSerialMs": max(r[1] for r in rows)}


def summarize(data):
    require(data["schema"] == 1 and data["columns"] == ["x", "y", "z", *FIELDS], "Unknown format")
    summary = {k: data[k] for k in ("sdk", "browser", "options")}
    for name, route in data["routes"].items():
        devices, times = route["devices"], route["samples"]
        expected = {"webgpu"} if name == "gallery" else {"webgpu", "webgl2"}
        require(set(devices) == set(times) == expected, "Incomplete pairing")
        require(route["size"] == ([1920, 1080] if name == "gallery" else [960, 540]), "Bad size")
        require(len(route["path"]) == {"gallery": 1, "walk": 516, "fast": 151}[name],
                "Incomplete route")
        levels = [[dict(zip(data["columns"], l, strict=True)) for l in pair] for pair in route["levels"]]
        for pair in levels:
            require(len(pair) == 2 and sum(l["limit"] for l in pair) == data["options"]["surfacesPerFrame"],
                    "Budget changed")
            require(pair[0]["spacing"] == data["options"]["spacing"] == pair[1]["spacing"] / 4,
                    "Spacing changed")
            for l in pair:
                require(0 <= l["fresh"] <= l["relit"] <= l["limit"] and
                        0 <= l["visible"] <= l["relit"] and
                        0 <= l["queuedVisible"] <= l["queued"] <= l["occupied"], "Invalid queue")
        for api, runs in times.items():
            require(len(runs) == (3 if name == "fast" else 1), "Wrong trial count")
            require(all(len(r) == len(levels) for r in runs), "Missing timing")
            require(all(0 <= s <= t for r in runs for s, t in r), "Negative time")
            change = devices[api]["difference"]
            if name != "walk":
                require(change["anchored"]["mean"] > 1 and change["fine"]["mean"] > 0.02,
                        "The far level made no difference")
            if name == "fast":
                require(change["edit"]["mean"] > 0.03, "No response to changed emitter")
            repeat = {"fast": ["home", "back", "restore"], "walk": ["revisit"], "gallery": []}[name]
            for label in repeat:
                require(change[label]["max"] == 0, "Return image changed")
        result = summary[name] = {"draws": len(levels), "stations": {}}
        if name != "gallery":
            delta = route["crossBackend"]
            require(set(delta) == set(devices["webgpu"]["images"]), "Missing image deltas")
            result["maxMeanRgbDifference"] = max(d["mean"] for d in delta.values())
            require(all(d["mean"] < 5 and d["over16"] < .12 for d in delta.values()), "APIs diverged")

        n, motion = 0, []
        for label, pose, count, recovered in route["path"]:
            section = levels[n:n + count]
            stale = [sum(bool(l["queued"] or l["slices"]) for l in pair) for pair in section]
            require(recovered == next((i + 1 for i, v in enumerate(stale) if not v), None),
                    f"Wrong recovery count at {label}")
            if label in ("walk", "return"):
                require(count == 1, "Extra settling frame during motion")
                motion.append((pose, section[0]))
            else:
                require(recovered == count, f"Unsettled station {label}")
                if label == "teleport":
                    require(all(l["cold"] and not l["retained"] for l in section[0]), "Old field after cut")
                if label == "edit":
                    require(0 < section[0][0]["relit"] < section[0][0]["occupied"]
                            and all(not l["rays"] for row in section for l in row), "Non-local update")
                result["stations"][label] = {
                    "draws": count, "stale": stale,
                    **{api: timing(runs, n, n + count) for api, runs in times.items()}}
            n += count
        require(n == len(levels), "Unmatched frames")
        if motion:
            if name == "walk":
                zs = [-22 - i / 16 for i in range(1, 257)] + [-38 + i / 16 for i in range(1, 257)]
                require([pose[2] for pose, _ in motion] == zs, "Unexpected walking path")
            else:
                require(result["stations"]["beyond"]["draws"] > 0, "Missing outside pose")
            result["motion"] = {"draws": len(motion)}
            for i, key in enumerate(LAYERS):
                samples = [pair[i] for _, pair in motion]
                stale = [bool(l["queued"] or l["slices"]) for l in samples]
                scrolls = [j for j, l in enumerate(samples) if l["scrolled"]]
                require(scrolls and any(l["retained"] for l in samples), "No overlapping scroll")
                result["motion"][key] = {
                    "stale": sum(stale), "scrolls": len(scrolls), "peakAge": max(l["oldest"] for l in samples),
                    "peakQueued": max(l["queued"] for l in samples)}
                if name == "walk":
                    recovery = [stale.index(False, j) - j + 1 for j in scrolls]
                    result["motion"][key]["worstRecoveryDraws"] = max(recovery)
    return summary


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("fast", type=Path, nargs="*")
    parser.add_argument("--walk", type=Path)
    parser.add_argument("--gallery", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.fast:
        require(len(set(args.fast)) == 3 and args.walk and args.gallery and args.out, "Need all five runs")
        raw = collect(args.fast, args.walk, args.gallery)
        table = summarize(raw)
        args.out.mkdir(exist_ok=True, parents=True)
        for key, output in (("results", raw), ("summary", table)):
            (args.out / f"volume-{key}.json").write_text(json.dumps(output, separators=(",", ":")) + "\n")
    else:
        root = args.out or HERE
        raw = json.loads((root / "volume-results.json").read_bytes())
        table = summarize(raw)
        require(table == json.loads((root / "volume-summary.json").read_bytes()), "Summary changed")
    for label, station in table["fast"]["stations"].items():
        print(label, station["draws"], station["webgpu"]["serialMs"], station["webgl2"]["serialMs"])
    print("Walk", table["walk"]["motion"])


if __name__ == "__main__":
    main()
