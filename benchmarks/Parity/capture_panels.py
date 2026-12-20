"""Capture the same two emission panels with two SDKs, or verify existing raw PNGs offline."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image

from lower_buffers import require


FIXTURE = Path(__file__).resolve().parents[2] / "tests/surfaces_gpu.mjs"
PHASES = ("noEmission", "stationary", "moving", "stopped")
PLANES = ("display", "base", "normal", "identity", "irradiance")


def read_capture(folder):
    meta = json.loads((folder / "capture.json").read_text())
    require((meta["version"], meta["width"], meta["height"]) == (1, 384, 224), "Invalid panel format")
    motion = meta["motion"]
    require(motion["moving"] == 1 and motion["history"] and not motion["cut"],
            "Expected one moving panel and a valid previous frame")
    result = {}
    for phase in PHASES:
        frame = result[phase] = {}
        for key in PLANES:
            name = f"{phase}-{key}.png"
            data = (folder / name).read_bytes()
            require(sha256(data).hexdigest() == meta["hashes"][name], f"Checksum mismatch for {name}")
            with Image.open(BytesIO(data)) as im:
                require(im.format == "PNG" and im.mode == "RGBA" and im.size == (384, 224), f"Invalid {name}")
                frame[key] = np.asarray(im)
    return meta, result


def actor_ids(frame):
    low, high = frame["identity"][..., :2].astype(np.uint16).transpose(2, 0, 1)
    return low + 256 * high


def compare(before, after):
    """Use the emission-off material as a base-colour reference only at the matching stationary pose."""
    control = after["noEmission"]
    for key in PLANES[1:]:
        require(np.array_equal(before["noEmission"][key], control[key]), f"Emission-off {key} mismatch")
    source_ids = actor_ids(control)
    require(np.any(source_ids == 42), "Missing control panel")
    start_x = np.nonzero(source_ids == 42)[1].mean()
    summary = {}
    for phase in PHASES[1:]:
        a, b = before[phase], after[phase]
        require(np.array_equal(a["normal"], b["normal"]), "Normal, roughness or metallic changed")
        require(np.array_equal(a["base"][..., 3], b["base"][..., 3]), "AO changed")
        identity = b["identity"]
        require(np.array_equal(a["identity"][..., :3], identity[..., :3]), "Actor or emission intensity changed")
        ids = actor_ids(b)
        if phase == "stationary":
            require(np.array_equal(ids, source_ids), "Control pose changed")
        row = summary[phase] = {}
        for actor, label in ((41, "baked"), (42, "unbaked")):
            mask = ids == actor
            require(mask.sum() > 3000 and np.all(identity[mask, 2] >= 10), f"Missing {label} emitter")
            code = identity[mask, 3]
            if actor == 41:
                require(np.all((code >= 195) & (code <= 254)), "Missing baked hue code")
                require(np.array_equal(a["irradiance"][mask], b["irradiance"][mask]), "Lightmap changed")
            else:
                require(np.array_equal(a["identity"][mask, 3], code), "Motion records changed")
                expected = (code >= 3) & (code <= 194) if phase == "moving" else code == 0
                require(np.all(expected), "Wrong motion record")
                if phase != "stationary":
                    require(np.nonzero(mask)[1].mean() > start_x + 1, "No visible rightward movement")
                light = b["irradiance"][mask]
                valid = (light[:, 0] < 50) & (light[:, 1] > 30) & (light[:, 2] == 255) & (light[:, 3] == 0)
                require(np.all(valid), "Missing free-panel hue")
            old = a["base"][mask, :3]
            new = b["base"][mask, :3]
            require(np.all(new[:, 0].astype(int) > new[:, 2] + 80), "Lost warm base colour")
            stats = dict(pixels=len(new), identityAlpha=np.unique(code).tolist(),
                         beforeMeanBase=old.mean(axis=0).round(3).tolist(),
                         afterMeanBase=new.mean(axis=0).round(3).tolist())
            row[label] = stats
            if phase == "stationary":
                source = control["base"][mask, :3].astype(int)
                require(not control["identity"][mask, 2].any(), "Control is emitting")
                stats.update(beforeMAE=float(np.abs(old - source).mean()),
                             afterMAE=float(np.abs(new - source).mean()))
                require(stats["afterMAE"] == 0, "Emission altered the candidate base colour")
                blue = b["display"][mask, 2].mean() - control["display"][mask, 2].mean()
                require(blue > 0, "Blue light is absent from the lit frame")
                stats["displayBlueIncrease"] = round(float(blue), 3)
    return summary


def analyse(out):
    old, before = read_capture(out / "before")
    new, after = read_capture(out / "after")
    for field in ("fixture", "inputs", "adapter", "format", "batching"):
        require(old[field] == new[field], f"Paired runs differ in {field}")
    require(old["sdk"] != new["sdk"], "Provide different before and after SDKs")
    result = compare(before, after)
    result["capture"] = dict(adapter=new["adapter"], width=new["width"], height=new["height"],
                             batching=new["batching"], fixtureSha256=new["fixture"],
                             beforeSdkSha256=old["sdk"], afterSdkSha256=new["sdk"])
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="Paired capture directory")
    parser.add_argument("--before", type=Path, help="Pre-fix SDK")
    parser.add_argument("--after", type=Path, help="Candidate SDK")
    parser.add_argument("--fixture", type=Path, default=FIXTURE)
    parser.add_argument("--batching", action="store_true")
    parser.add_argument("--hardware", action="store_true")
    opt = parser.parse_args()
    if bool(opt.before) != bool(opt.after):
        parser.error("--before and --after must be supplied together")
    if opt.before:
        args = ["node", str(opt.fixture), "--before-sdk", str(opt.before), "--sdk", str(opt.after),
                "--panels", str(opt.out)]
        if opt.batching:
            args.append("--batching")
        if opt.hardware:
            args.append("--hardware")
        subprocess.run(args, stdout=subprocess.DEVNULL, check=True)
    elif opt.hardware or opt.batching:
        parser.error("Capture options require --before and --after")
    print(json.dumps(analyse(opt.out), indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
