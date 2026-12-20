"""Verify the player-start depth delta directly from two unjittered UE game sessions."""
import argparse
import json
from pathlib import Path
import subprocess

import numpy as np

from compare_buffers import load_exr, player_start_mask
from ue_buffers import validate
from ue_cook import NAME, require


def difference(old, new, camera, spawn):
    require(old.shape == new.shape, "Different depth dimensions")
    before = player_start_mask(old, camera, spawn)
    after = player_start_mask(new, camera, spawn)
    changed = old != new
    require(before.any(), "Expected an original player body at the start")
    require(not after.any(), "Player body still visible")
    require(np.array_equal(before, changed), "Depth changed outside the player, or not at every body pixel")
    y, x = np.nonzero(changed)
    return dict(playerPixels=int(before.sum()), remaining=int(after.sum()),
                changedDepthPixels=int(changed.sum()), changedOutside=int((changed & ~before).sum()),
                boundsInclusive=[int(x.min()), int(y.min()), int(x.max()), int(y.max())])


def verify(original, clean, inputs, media=None):
    records = [validate(original, inputs, True), validate(clean, inputs, True, True)]
    folders = [root / NAME / "Saved/Screenshots/LinuxEditor" for root in (original, clean)]
    source = json.loads(inputs.read_text())
    spawn = source["environment"]["PlayerStart_0"]["position_cm"]
    result = dict(schema=1, scope="UE unjittered radial-depth delta at PlayerStart_0, no spatial alignment.",
                  radiusMetres=.4, views={})
    for name in ("street", "bridge"):
        refs = [r["views"][name]["files"] for r in records]
        z = [layer["SceneDepthWorldUnits"] for layer in refs]
        a, b = [load_exr(folder / layer["filename"])[..., 0] for folder, layer in zip(folders, z)]
        measured = difference(a, b, source["cameras"][name], spawn)
        measured.update(originalDepth=z[0]["sha256"], spectatorDepth=z[1]["sha256"])
        result["views"][name] = measured
        if media and name == "street":
            # Use a fixed 640x360 native crop from each diagnostic final image. No relighting.
            media.mkdir(parents=True, exist_ok=True)
            for label, folder, files in zip(("before", "after"), folders, refs):
                subprocess.run([
                    "ffmpeg", "-v", "error", "-y", "-threads", "1",
                    "-i", str(folder / files["image"]["filename"]),
                    "-vf", "crop=640:360:962:580", "-frames:v", "1",
                    "-c:v", "libwebp", "-lossless", "1", str(media/f"quality-01-pawn-{label}.webp"),
                ], check=True)
            result["preview"] = dict(view=name, crop=[962, 580, 640, 360],
                                     scope="UnrealEditor -game PNGs. Exposure and temporal lighting can vary.")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--original", required=True, type=Path)
    parser.add_argument("--spectator", required=True, type=Path)
    parser.add_argument("--inputs", type=Path, default=Path(__file__).with_name("lower-inputs.json"))
    parser.add_argument("--media", type=Path)
    args = parser.parse_args()
    print(json.dumps(verify(args.original, args.spectator, args.inputs, args.media), indent=2))
