"""Measure the practical light with identical replay poses and temporal history."""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
from PIL import Image


def read(directory, replay, frame):
    expected = next(row["sha256"] for row in replay["captures"] if row["frame"] == frame)
    with Image.open(directory / f"frame-{frame:04d}.png") as image:
        if image.mode != "RGBA" or hashlib.sha256(image.tobytes()).hexdigest() != expected:
            raise ValueError(f"Unexpected image at frame {frame}")
        return np.asarray(image, dtype=np.int16)[:, :, :3], expected


def compare(normal, control):
    runs = [json.loads((root / "replay.json").read_text()) for root in (normal, control)]
    a, b = runs
    if a["meta"]["lamp"]["disabled"] or not b["meta"]["lamp"]["disabled"]:
        raise ValueError("Expected normal and --light-off replays in this order")
    for run in runs:
        del run["meta"]["lamp"]["disabled"], run["meta"]["frames"]
    if a["meta"] != b["meta"] or a["meta"]["name"] != "street":
        raise ValueError("Replay settings differ or route is not street")
    results = []
    for frame in (430, 431, 510):
        stamps = [next(s for s in run["samples"] if s["frame"] == frame) for run in runs]
        for field in ("cameraLE", "clip", "gpuClip", "simulation", "cut"):
            if stamps[0][field] != stamps[1][field]:
                raise ValueError(f"Replay {field} differs at frame {frame}")
        on, on_hash = read(normal, a, frame)
        off, off_hash = read(control, b, frame)
        delta = np.abs(on - off)
        changed = (delta.max(axis=2) > 16).mean()
        if frame == 430 and changed > 0.001:
            raise ValueError("Inconsistent control before switch")
        if frame > 430 and changed < 0.01:
            raise ValueError("Missing or faint lamp response")
        results.append(dict(frame=frame, normal=on_hash, control=off_hash,
                            mean_abs_rgb=round(delta.mean(), 5),
                            fraction_max_channel_gt_16=round(changed, 7)))
    return dict(route_sha256=a["meta"]["routeSha256"], size=a["meta"]["size"], pairs=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("normal", type=Path)
    parser.add_argument("control", type=Path)
    args = parser.parse_args()
    print(json.dumps(compare(args.normal, args.control), indent=2))
