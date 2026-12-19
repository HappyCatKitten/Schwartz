#!/usr/bin/env python3
"""Check matched inputs, controls and image response. Rebuild summary.json."""
import argparse
from collections import defaultdict
import csv
from hashlib import sha256
import json
from math import ceil
from pathlib import Path
from statistics import median


def rows(path):
    def number(x):
        try:
            return float(x) if any(s in x for s in ".eE") else int(x)
        except ValueError:
            return x
    with path.open(newline="") as file:
        return [{k: number(v) for k, v in row.items()} for row in csv.DictReader(file)]


def check(ok, message):
    if not ok:
        raise ValueError(message)


def ms(ns):
    return round(ns / 1e6, 6)


def reduce_frames(records):
    def series(name):
        return [r[name] for r in records]
    wall = sorted(series("wall_ns"))
    result = {
        "frames": len(records),
        "median_ms": ms(median(wall)),
        "p95_ms": ms(wall[ceil(0.95 * len(wall)) - 1]),
        "median_submit_ms": ms(median(series("submit_ns"))),
        "median_triangles": median(series("triangles")),
        "median_draws": median(series("draws")),
    }
    if "drawn" in records[0]:
        result.update(
            drawn=sum(series("drawn")),
            hits=sum(series("hits")),
            requested=sum(series("requested")),
            evicted=sum(series("evicted")),
            peak_resident=max(series("resident")),
            peak_drawn=max(series("drawn")),
            frames_drawing=sum(n > 0 for n in series("drawn")),
        )
    else:
        result.update(
            updates=sum(series("updated")),
            rasterizations=sum(series("rasterized")),
            rays=sum(series("rays")),
            peak_rays=max(series("rays")),
            upload_bytes=sum(series("upload_bytes")),
            peak_pending=max(series("pending")),
        )
    return result


def timing(file):
    court = file.parent.name == "court"
    paths = {"gallery": ["fixed", "slide"], "relay": ["orbit"],
             "court": ["court", "spin", "walk"]}[file.parent.name]
    groups = defaultdict(list)
    same = ("width", "height", "camera_x", "camera_y", "camera_z", "yaw", "pitch",
            "time", "main_triangles")
    same += ("wheel_yaw_degrees",) if court else ("panel_x", "draws", "triangles", "passes")
    for row in rows(file):
        order = ["off", "on"] if row["round"] % 2 else ["on", "off"]
        check(row["scene"] == file.parent.name and row["path"] in paths,
              "Unexpected scene or path")
        check(row["order"] in (1, 2) and row["profile"] == order[row["order"] - 1],
              "Incorrect trial order")
        check(row["wall_ns"] >= row["submit_ns"] > 0, "Invalid frame timer")
        check(row["width"] == 1280 and row["height"] == 720 and row["main_triangles"] > 0,
              "Unexpected frame dimensions or empty render")
        if court:
            check_pages(row)
        else:
            check(row["updated"] in (0, 1) and row["upload_bytes"] == row["updated"] * 387072,
                  "Unexpected field update size")
        if not court and row["profile"] == "off":
            check(row["active"] == row["updated"] == row["rays"] == row["rasterized"] == 0,
                  "Inactive renderer did lighting work")
        elif not court:
            check(row["active"] > 0, "Missing probe volume")
            if row["path"] == "fixed":
                check(row["updated"] == row["pending"] == row["rasterized"] == 0,
                      "Stationary volume should be settled")
        groups[row["path"], row["profile"], row["round"]].append(row)
    check(len(groups) == 6 * len(paths), "Incomplete rounds")
    result = {}
    for path in paths:
        result[path] = {}
        paired = {}
        for profile in ["off", "on"]:
            runs = [groups[path, profile, i] for i in [1, 2, 3]]
            for run in runs:
                check([r["frame"] for r in run] == list(range(180)), "Invalid frame order")
            paired[profile] = records = sum(runs, [])
            values = reduce_frames(records)
            values["rounds"] = [reduce_frames(run) for run in runs]
            result[path][profile] = values
            counter = "drawn" if court else "updates"
            print(f"{path:6} {profile:3} median {values['median_ms']:.4f} ms  "
                  f"p95 {values['p95_ms']:.4f} ms  {counter} {values[counter]}")
        deltas = []
        for off, on in zip(paired["off"], paired["on"]):
            check(all(off[k] == on[k] for k in same), f"Unmatched workload on {path}")
            if court:
                check(on["passes"] - off["passes"] == on["drawn"],
                      "Unexpected geometry outside the page passes")
            deltas.append(on["wall_ns"] - off["wall_ns"])
        result[path]["median_paired_delta_ms"] = ms(median(deltas))
    return result


def compare(file):
    values = {}
    for row in rows(file):
        key = (row["a"], row["b"], row["region"])
        check(key not in values, f"Duplicate comparison {key}")
        check(0 <= row["changed_ge_8"] <= row["changed"] <= row["pixels"],
              "Invalid image counts")
        check(0 <= row["mae"] <= row["max"] <= 255 and row["p95_max"] <= row["max"],
              "Invalid absolute error")
        if row["region"] == "full":
            check(row["pixels"] == 1280 * 720, "Incorrect comparison area")
        values[key] = row
    return values


def gallery(folder):
    diffs = compare(folder / "differences.csv")
    samples = rows(folder / "patches.csv")
    controls = {(r["sample"], r["frame"], r["region"]): r for r in samples}
    check(len(controls) == len(samples) == 96 and len(diffs) == 156,
          "Incomplete gallery image checks")
    rooms = {}
    for room in ["lit", "dark"]:
        def full(a, b):
            return diffs[f"{room}-{a}", f"{room}-{b}", "full"]
        patches = {}
        for profile in ["off", "on"]:
            for panel in ["warm", "right", "cool", "unlit"]:
                name = f"{profile}-{panel}"
                patches[name] = {}
                for roi in ["matte", "chrome"]:
                    sample = controls[f"{room}-{name}", 8, roi]
                    check(sample["pending"] == sample["updated"] == 0, "Unsettled still")
                    patches[name][roi] = {
                        "rgb": [sample[k] for k in "rgb"],
                        "red_center_x": sample["red_center_x"],
                        "diffuse_query": [sample[f"bounce_{k}"] for k in "rgb"],
                    }
                if profile == "off" and panel != "warm":
                    check(full("off-warm", name)["changed"] == 0, "Source affected control")
        transition = []
        for i in range(1, 9):
            check(full(f"off-settled-{i}", f"off-step-{i}")["changed"] == 0,
                  "Hidden source altered the off transition")
            sample = controls[f"{room}-on-step", i, "matte"]
            delta = full(f"on-settled-{i}", f"on-step-{i}")
            transition.append({"frame": i, "pending": sample["pending"],
                               "mae": delta["mae"], "changed": delta["changed"]})
        first = next((i + 1 for i in range(8)
                      if all(r["pending"] == r["changed"] == 0 for r in transition[i:])), None)
        check(first and first <= 4, "Source transition failed to settle within four frames")
        dx = (patches["on-right"]["chrome"]["red_center_x"]
              - patches["on-warm"]["chrome"]["red_center_x"])
        check(dx > 8, "Missing reflected motion")
        if room == "dark":
            for roi in ("matte", "chrome"):
                black = patches["on-unlit"][roi]["rgb"]
                check(max(black) < 1 and patches["on-warm"][roi]["rgb"][0] > 8
                      and patches["on-cool"][roi]["rgb"][2] > 8, f"No response on {roi}")
        rooms[room] = {
            "patches": patches, "chrome_shift_px": round(dx, 4),
            "warm_off_on": full("off-warm", "on-warm"),
            "step": transition, "first_exact_frame": first,
        }
        print(f"{room:6} chrome shift {dx:.2f} px  matched cool reference at frame {first}")
    return {"rooms": rooms}


def check_pages(row):
    check(0 <= row["hits"] <= row["requested"] <= 44 and
          0 <= row["evicted"] <= row["drawn"] <= 3 and
          row["resident"] <= 64 and row["refreshed"] == 0,
          "Unexpected Q2 page counters")
    if row["profile"] == "off":
        check(row["drawn"] == row["requested"] == row["resident"] == 0, "Disabled tile work")
    elif row.get("path") in ("court", "spin"):
        check(row["requested"] == row["hits"] > 0 and row["drawn"] == 0,
              "Redrawing static pages unnecessarily")


def shadows(job):
    warm = rows(job / "warmup.csv")
    check(len(warm) == 96, "Incomplete warmup")
    for row in warm:
        check_pages(row)
    stable = [r for r in warm if r["profile"] == "on" and r["drawn"] == 0]
    check(stable and stable[-1]["hits"] == 44, "Warm cache not fully populated")
    motion = rows(job / "motion.csv")
    check(len(motion) == 2 and all(r["changed_ge_8"] and not r["static_redraws"]
                                 for r in motion), "Moving caster or cache reuse failed")
    raw = rows(job / "slats.csv")
    scores = {(r["view"], r["side"], r["profile"]): r for r in raw}
    curves = rows(job / "profile.csv")
    check(len(raw) == len(scores) == 30 and len(curves) == 320, "Incomplete slat comparisons")
    views = {}
    for view in ("home", "left", "right", "high-left", "high-right"):
        total = 0
        for side in ("left", "right", "all"):
            off, on = [scores[view, side, p] for p in ("off", "on")]
            check(off["pixels"] == on["pixels"] and off["reference_shadow"] == on["reference_shadow"],
                  "Unmatched slat sample populations")
            check(on["mae"] < off["mae"] and on["contrast"] > off["contrast"]
                  and on["iou"] > off["iou"], f"Missing coverage improvement on {view} {side}")
            if side != "all":
                total += on["pixels"]
            else:
                views[view] = {"off": off, "on": on}
        check(total == views[view]["on"]["pixels"] ==
              sum(r["pixels"] for r in curves if r["view"] == view),
              "Inconsistent coverage histogram")
    print(f"court  {sum(v['on']['pixels'] for v in views.values()):,} paired slat samples")
    return {"views": views, "motion": motion, "first_idle_frame": stable[0]["frame"],
            "image": compare(job / "differences.csv")["court-off", "court-on", "full"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    folder = parser.parse_args().folder
    result = {}
    for scene in ["gallery", "relay", "court"]:
        job = folder / scene
        if (job / "frames.csv").is_file():
            result.setdefault("timing", {}).update(timing(job / "frames.csv"))
        if (job / "differences.csv").is_file():
            if scene == "gallery":
                result["gallery"] = gallery(job)
            elif scene == "court":
                result["court"] = shadows(job)
            else:
                orbit = compare(job / "differences.csv")
                frames = [0, 45, 90, 135, 179]
                result["relay"] = [orbit[f"orbit-off-{n:03}", f"orbit-on-{n:03}", "full"]
                                   for n in frames]
                check(len(orbit) == 5 and any(r["changed"] for r in orbit.values()),
                      "Incomplete or unchanged Relay comparisons")
    check(result, "No observations found")
    result["sha256"] = {
        str(path.relative_to(folder)): sha256(path.read_bytes()).hexdigest()
        for path in sorted(folder.glob("*/*"))
        if path.suffix in (".csv", ".txt", ".png")
    }
    (folder / "summary.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
