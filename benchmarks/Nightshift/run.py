#!/usr/bin/env python3
"""Compare Nightshift in v0.1.0 and the local checkout on a surfaceless Linux GPU."""
import argparse
import csv
import json
import math
from pathlib import Path
import shutil
import statistics
import tempfile

from build import CURRENT, digest, prepare, run


VARIANTS = {
    "baseline100": ("baseline", 100),
    "current100": ("current", 100),
    "current75": ("current", 75),
}
STEPS = (1, 90, 180)
SAMPLES = 180


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def quantiles(values):
    ordered = sorted(values)

    def convert(ns):
        return round(ns / 1e6, 4)

    return {
        "medianMs": convert(statistics.median(ordered)),
        "p95Ms": convert(ordered[math.ceil(0.95 * len(ordered)) - 1]),
        "p99Ms": convert(ordered[math.ceil(0.99 * len(ordered)) - 1]),
    }


def summary(rows):
    def field(name):
        return [int(row[name]) for row in rows]

    def span(name):
        values = field(name)
        return [min(values), max(values)]

    return {
        "frames": len(rows),
        "internal": [int(rows[0]["width"]), int(rows[0]["height"])],
        "rig": quantiles(field("rig_ns")),
        "submit": quantiles(field("submit_ns")),
        "synchronized": quantiles(field("wall_ns")),
        "framesOver16_67ms": sum(t > 1e9 / 60 for t in field("wall_ns")),
        "movingRecords": span("moving"),
        "mainTriangles": span("main_triangles"),
        "drawCalls": span("draws"),
        "probeSide": span("probe_side"),
        "probeFaces": span("probe_faces"),
        "probeTriangles": span("probe_triangles"),
        "maxProbeCenterErrorM": max(float(row["probe_error_m"]) for row in rows),
    }


class Replay:
    def __init__(self, work, temp, out):
        self.work = work
        self.temp = temp
        self.out = out
        self.renderers = set()

    def launch(self, variant, mode, path):
        engine, scale = VARIANTS[variant]
        directory = self.work / engine
        text = run(directory / "drive", directory / "night.scw", path, mode, str(scale))
        renderer = [line.split(None, 1)[1] for line in text.splitlines()
                    if line.startswith("Renderer ")]
        check(len(renderer) == 1, "Missing renderer information")
        self.renderers.update(renderer)
        check(len(self.renderers) == 1, "Different graphics devices used across runs")
        return text

    def timing(self):
        names = list(VARIANTS)
        all_rows = []
        rounds = []
        for sweep in range(3):
            for order, name in enumerate(names[sweep:] + names[:sweep], 1):
                file = self.temp / f"{name}-{sweep}.csv"
                self.launch(name, "time", file)
                with file.open() as stream:
                    data = list(csv.DictReader(stream))
                check([int(d["frame"]) for d in data] == list(range(1, SAMPLES + 1)),
                      "Incomplete measurements")
                check(all(0 < int(d["rig_ns"]) <= int(d["submit_ns"]) <= int(d["wall_ns"])
                          for d in data), "Clock or submission error")
                if name.startswith("current"):
                    check(sum(int(d["probe_faces"]) for d in data) > 0, "Probe never refreshed")
                run_id = dict(round=sweep + 1, order=order, variant=name)
                stats = quantiles([int(row["wall_ns"]) for row in data])
                print("Timed", name, "round", sweep + 1, stats, flush=True)
                rounds.append({**run_id, **stats})
                all_rows.extend({**run_id, **row} for row in data)
        with (self.out / "frames.csv").open("w", newline="") as stream:
            table = csv.DictWriter(stream, fieldnames=all_rows[0].keys(), lineterminator="\n")
            table.writeheader()
            table.writerows(all_rows)
        per_mode = {name: summary([r for r in all_rows if r["variant"] == name]) for name in names}
        return {"variants": per_mode, "runs": rounds}

    def images(self):
        samples = {}
        root = self.temp / "images"
        root.mkdir()
        for name in [*VARIANTS, "probe-off", "contacts-off", "lamps-off"]:
            variant = name if name in VARIANTS else "current100"
            mode = "images" if name in VARIANTS else name
            dest = root / name
            dest.mkdir()
            print("Capturing", name, flush=True)
            data = self.launch(variant, mode, dest)
            entries = []
            for line in data.splitlines():
                if line.startswith("Capture "):
                    index, crc, bright, dark, *counts = line.split()[1].split(",")
                    entries.append(dict(frame=int(index), rgbaCRC32=crc,
                                        highlightPixels=int(bright), shadowPixels=int(dark),
                                        visiblePartPixels=list(map(int, counts))))
            check(tuple(e["frame"] for e in entries) == STEPS, "Missing image checks")
            check(len({e["rgbaCRC32"] for e in entries}) == len(STEPS), "Frozen image")
            samples[name] = {"captures": entries}
            if name in VARIANTS:
                screenshot = self.out / (name + ".png")
                shutil.copyfile(dest / "pursuit.png", screenshot)
                samples[name]["pngSHA256"] = digest(screenshot)
                # Re-run with a fresh EGL context. Compare both RGB and the
                # nearest-neighbour actor mask for all three checkpoints.
                repeat = root / (name + "-again")
                repeat.mkdir()
                self.launch(variant, "repeat", repeat)
                for frame in STEPS:
                    file = f"{frame}.raw"
                    check((dest / file).read_bytes() == (repeat / file).read_bytes(),
                          f"Unstable replay at {name} frame {frame}")
                samples[name]["identicalReplayPixels"] = 1440 * 900 * len(STEPS)

        pairs = {}
        for name in samples:
            if name == "current100":
                continue
            entries = []
            for frame in STEPS:
                values = run(self.work / "current/drive", "compare",
                             root / "current100" / f"{frame}.raw", root / name / f"{frame}.raw")
                changed, peak, mae, rmse, shared, car_changed, car_mae, iou = values.strip().split(",")
                entries.append(dict(frame=frame, changedPixels=int(changed), maxChannelDelta=int(peak),
                                    meanAbsError=float(mae), rmsError=float(rmse),
                                    sharedCarPixels=int(shared), changedCarPixels=int(car_changed),
                                    carMeanAbsError=float(car_mae), carMaskIoU=float(iou)))
            check(min(e["carMaskIoU"] for e in entries) >= 0.9, "Car silhouette drifted")
            check(sum(e["changedPixels"] for e in entries) > 0, f"No image change for {name}")
            if name == "probe-off":
                check(sum(e["changedCarPixels"] for e in entries) > 0,
                      "Probe had no visible effect on the vehicle")
            if name == "lamps-off":
                # A heap permutation alone can introduce a few one-code
                # differences. Verify that lamp energy reaches the street.
                check(all(e["changedPixels"] > 1000 and e["maxChannelDelta"] >= 8
                          for e in entries), "Moving lamps have no appreciable effect")
            pairs[name] = entries
        return {"samples": samples, "comparedWithCurrent100": pairs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True, help="Local v0.1.0 source directory")
    parser.add_argument("--work", type=Path, default=CURRENT / "target/nightshift-drivers",
                        help="Directory for generated levels, compilation and temporary images")
    parser.add_argument("--out", type=Path, help="New directory for captured results")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--prepare", action="store_true", help="Compile and compare paths without a GPU")
    mode.add_argument("--images-only", action="store_true", help="Skip the three timed sweeps")
    args = parser.parse_args()
    if not args.prepare and (not args.out or args.out.exists()):
        parser.error("Provide a new --out directory")
    work = args.work.resolve()
    baseline = args.baseline.resolve()
    metadata = prepare(baseline, work)
    if args.prepare:
        print(json.dumps(metadata, indent=2))
        return
    args.out.mkdir(parents=True)
    metadata.update(dict(width=1440, height=900, quality=2, kmh=72, simulationHz=60,
                         warmup=36, frames=SAMPLES, imageFrames=STEPS))
    for engine in ("baseline", "current"):
        shutil.copyfile(work / engine / "path.csv", args.out / (engine + "-path.csv"))
    with tempfile.TemporaryDirectory(dir=work) as directory:
        replay = Replay(work, Path(directory), args.out)
        if not args.images_only:
            metadata["timing"] = replay.timing()
        metadata["images"] = replay.images()
        metadata["renderer"] = next(iter(replay.renderers))
    report = args.out / "report.json"
    report.write_text(json.dumps(metadata, indent=2, allow_nan=False) + "\n")
    print("Wrote", report)


if __name__ == "__main__":
    main()
