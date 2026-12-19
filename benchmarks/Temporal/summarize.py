#!/usr/bin/env python3
"""Check the temporal study CSVs and regenerate summary.csv and summary.json."""
import argparse
import csv
import json
import math
from pathlib import Path
from statistics import median

MODES = ("spatial100", "taa100", "spatial75", "taa75", "spatial50", "taa50")
PATHS = ("fixed", "camera", "object", "combined", "jump", "forced")
N, ROUNDS, WARM = 32, 3, 24
WIDTH, HEIGHT = 1280, 720


def require(condition, message):
    if not condition:
        raise ValueError(message)


def table(path, name, keys):
    rows = {}
    with (path / name).open(newline="", encoding="utf-8") as handle:
        for record in csv.DictReader(handle):
            item = {key: value if key in {"path", "mode", "frame_hash", "rgb_and_mask_crc32"} else
                    float(value) if name == "poses.csv" and key not in {"frame", "jump", "forced_reset"}
                    else int(value) for key, value in record.items()}
            key = tuple(item[k] for k in keys)
            require(key not in rows, f"{name} duplicate key {key}")
            rows[key] = item
    return rows


def center_motion(poses, case):
    """Project the wheel pivot with the stable, unjittered output camera."""
    centers = []
    steps = []
    for i in range(N):
        p = poses[case, i]
        x, y, z = (p[f"object_{axis}"] - p[f"eye_{axis}"] for axis in "xyz")
        yaw, pitch = p["yaw_rad"], p["pitch_rad"]
        dx = x * math.cos(yaw) + z * math.sin(yaw)
        forward = x * math.sin(yaw) - z * math.cos(yaw)
        dy = y * math.cos(pitch) - forward * math.sin(pitch)
        depth = forward * math.cos(pitch) + y * math.sin(pitch)
        require(depth > 0, "Wheel pivot behind camera")
        factor = HEIGHT / (2 * depth * math.tan(math.radians(p["fov_deg"]) / 2))
        center = (WIDTH / 2 + dx * factor, HEIGHT / 2 - dy * factor)
        if i and not p["jump"]:
            steps.append(math.dist(centers[-1], center))
        centers.append(center)
    return dict(pivot_median_px=median(steps), pivot_peak_px=max(steps))


def quality(rows):
    def total(k):
        return sum(row[k] for row in rows)

    def mae(prefix):
        n = total(prefix + "pixels")
        return total(prefix + "absolute_rgb") / (3 * n) if n else None

    px = total("pixels")
    mse = total("squared_rgb") / (3 * px)
    return dict(
        evaluated=len(rows), mae=mae(""), rmse=math.sqrt(mse),
        psnr_db=10 * math.log10(255**2 / mse) if mse else None,
        above_8_pct=100 * total("bad_pixels") / px, delta_mae=mae("delta_"),
        wheel_mae=mae("wheel_"), wheel_pixels=total("wheel_pixels"),
        revealed_mae=mae("revealed_"), revealed_pixels=total("revealed_pixels"),
        history_frames=total("history"), detected_cuts=total("detected_cut"),
        motion_records=total("moving"), rejected_records=total("rejected"),
    )


def timing(rows):
    wall = sorted(r["wall_ns"] for r in rows)
    per_round = [median(r["wall_ns"] for r in rows if r["round"] == k) / 1e6 for k in range(1, ROUNDS + 1)]
    return dict(
        measured=len(rows), median_ms=median(wall) / 1e6,
        p95_ms=wall[math.ceil(0.95 * len(wall)) - 1] / 1e6,
        submit_ms=median(r["submit_ns"] for r in rows) / 1e6,
        best_round_ms=min(per_round), worst_round_ms=max(per_round),
    )


def compare(path, base, current):
    for name in ("poses.csv", "references.csv"):
        require((base / name).read_bytes() == (path / name).read_bytes(),
                f"{name} differs from the baseline. Compare only matching captures.")
    baseline = summarize(base, write=False)
    keys = ("median_ms", "p95_ms", "mae", "psnr_db", "delta_mae", "wheel_mae", "revealed_mae")
    changes = []
    for left, right in zip(baseline, current, strict=True):
        require((left["path"], left["mode"]) == (right["path"], right["mode"]), "Different path or mode")
        row = dict(path=right["path"], mode=right["mode"])
        for key in keys:
            a, b = left.get(key), right.get(key)
            row["previous_" + key] = a
            row["current_" + key] = b
            row["change_" + key] = b - a if a is not None and b is not None else None
        changes.append(row)
    with (path / "comparison.csv").open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=changes[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(changes)
    print("Matching camera paths and all reference image checksums. Wrote comparison.csv.")


def write_viewer_data(path, rows):
    # Local script tags let the viewer work offline without a web server.
    keys = ("median_ms", "mae", "delta_mae", "wheel_mae")
    data = {r["path"] + "/" + r["mode"]: [round(r[k], 3) for k in keys]
            for r in rows if r["path"] in PATHS[:4]}
    (path / "metrics.js").write_text(
        "document.currentScript.metrics=" + json.dumps(data, allow_nan=False, separators=(",", ":")) + ";\n",
        encoding="utf-8")


def summarize(path, write=True):
    references = table(path, "references.csv", ("path", "frame"))
    require(len(references) == len(PATHS) * N, "Wrong reference count")
    poses = table(path, "poses.csv", ("path", "frame"))
    pixels = table(path, "pixels.csv", ("path", "mode", "frame"))
    frames = table(path, "frames.csv", ("path", "mode", "round", "frame"))
    require(len(poses) == len(PATHS) * (N + WARM), "Wrong pose count")
    require(len(pixels) == len(PATHS) * len(MODES) * N, "Wrong quality sample count")
    require(len(frames) == (len(PATHS) - 1) * len(MODES) * ROUNDS * N, "Wrong timing sample count")
    matches = 0
    rows = []
    for case in PATHS:
        for frame in range(-WARM, N):
            p = poses[case, frame]
            jump = case in {"jump", "forced"} and frame >= 0 and frame % 8 == 0
            require(p["jump"] == jump and p["forced_reset"] == (case == "forced" and jump), "Bad cut path")
        motion = center_motion(poses, case)
        for mode in MODES:
            temporal = mode.startswith("taa")
            scale = int(mode.removeprefix("taa").removeprefix("spatial"))
            q = [pixels[case, mode, i] for i in range(N)]
            t = [frames[case, mode, r, i] for r in range(1, ROUNDS + 1)
                 for i in range(N)] if case != "forced" else []
            for item in q + t:
                i = item["frame"]
                cut = poses[case, i]["jump"]
                require(item["jump"] == cut, "Incorrect camera path")
                require(item["detected_cut"] == (temporal and cut), f"{case} {mode} frame {i} cut flag")
                require(item["history"] == (temporal and not cut), f"{case} {mode} frame {i} history")
                moving = temporal and case in {"object", "combined"}
                require(item["moving"] == moving, f"{case} {mode} frame {i} motion")
            for item in t:
                require(item["scale"] == scale and item["temporal"] == temporal, "Mode mismatch")
                require(item["width"] == WIDTH * scale // 100 and item["height"] == HEIGHT * scale // 100,
                        "Wrong internal resolution")
                require(item["wall_ns"] >= item["submit_ns"] > 0, "Inconsistent frame timings")
                require(item["triangles"] >= item["main_triangles"] > 0, "Empty scene")
            for item in q:
                i = item["frame"]
                crc = references[case, i]["rgb_and_mask_crc32"]
                require(len(crc) == 8 and int(crc, 16) >= 0, "Invalid reference CRC")
                if case == "forced":
                    require(references["jump", i]["rgb_and_mask_crc32"] == crc, "Different cut reference")
                require(item["pixels"] == WIDTH * HEIGHT and item["wheel_pixels"] > 0, "Bad image dimensions or ID mask")
                delta = WIDTH * HEIGHT if i and not item["jump"] else 0
                require(item["delta_pixels"] == delta, "Temporal error crosses a cut")
                if case == "forced":
                    other = pixels["jump", mode, i]
                    require(item["frame_hash"] == other["frame_hash"], f"{mode} cut mismatch on frame {i}")
                    matches += 1
            rows.append(dict(path=case, mode=mode, **quality(q), **motion, **(timing(t) if t else {})))
    for mode in MODES:
        q = [r for (case, m, _), r in pixels.items() if m == mode and case != "forced"]
        t = [r for (case, m, _, _), r in frames.items() if m == mode]
        rows.append(dict(path="all", mode=mode, **quality(q), **timing(t)))
    if not write:
        return rows
    result = dict(width=WIDTH, height=HEIGHT, display_units="8-bit RGB", measured=len(frames),
                  evaluated=len(pixels), reset_pairs=matches, rows=rows)
    with (path / "summary.csv").open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    (path / "summary.json").write_text(json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    write_viewer_data(path, rows)
    print(f"Checked {len(frames)} timed frames, {len(pixels)} quality frames and {matches} paired reset hashes.")
    print("Mode            p50 ms   p95 ms   MAE    PSNR  delta  wheel  newly exposed")
    for row in rows[-len(MODES):]:
        print("{mode:14s} {median_ms:7.3f} {p95_ms:8.3f} {mae:6.3f} {psnr_db:6.2f} {delta_mae:6.3f} "
              "{wheel_mae:6.2f} {revealed_mae:6.2f}".format(**row))
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, default=Path("Results"), nargs="?")
    parser.add_argument("--baseline", type=Path, help="verify matching references and generate comparison.csv")
    args = parser.parse_args()
    try:
        current = summarize(args.directory)
        if args.baseline:
            compare(args.directory, args.baseline, current)
    except (OSError, KeyError, ValueError, ZeroDivisionError) as exc:
        parser.error(str(exc))
