"""Compare native headless RGB output with and without box occlusion."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import subprocess
import tempfile


WIDTH, HEIGHT = 640, 360
# SCWORLD v1. The stage uses ambient light without sunlight, wind, fog or water.
SETTINGS = [
    2, 0, 42, 38, 0, 1, 1, 0, 59, 0, 0.64, 0, 0, 1.11, 1.095, 0, 0.27,
    1.18, 0.87, 0.28, 0, 0, 0, 2000, 16, 4.7, 6.6, 0, 0.85, 0.95, 0.3,
    0.31, 0.045, 0.32, 0.37, 26, 0, 0.54, 0, 0.68,
]
# Scene, frame number (at 60 Hz), expected sample colour, no valid blockers.
CASES = [
    ("wall", 1, "blue", False),
    ("camera-beyond-wall", 1, "red", True),
    ("rotated", 1, None, False),
    ("near-crossing", 1, None, True),
    ("slit", 1, "red", False),
    ("offset-slit", 1, "red", False),
    ("foreground", 1, "red", False),
    ("hidden-wall", 1, "red", True),
    ("hover", 15, "red", False),
    ("hover", 30, "blue", False),
    ("hover", 45, "red", False),
]
TEMPORAL = [
    ("wall", 8, "blue", False),
    ("slit", 8, "red", False),
    ("hover", 15, "red", False),
    ("hover", 30, "blue", False),
    ("hover", 45, "red", False),
]


def scene(name):
    actors = []

    def actor(kind, xyz, size, colour, *, rotation=(0, 0, 0), hidden=False, slide=False):
        # Box = 0, sphere = 1. HOVER (2) moves a ghost along X at one cycle/s.
        row = [
            len(actors) + 1, kind, int(hidden), *xyz, *rotation, *size, *colour,
            .6, 0, .45, -1, 0, 1, .2, .63, 2 if slide else 0, math.tau, 4.3,
            0, 6, 0, 0, 0, 0,
        ]
        actors.append(struct.pack("<32f", *row))

    gap = name in ("slit", "offset-slit")
    # Aim a narrower gap between grid boundaries at pixel x = 323.
    offset, half = (.056, .0125) if name == "offset-slit" else (0, .02)
    blue = (.02, .14, .95)
    actor(0, (offset-1.5-half if gap else 0, 4, -.24 if name == "near-crossing" else -5),
          (3 if gap else 6, 4, .4), blue, hidden=name == "hidden-wall",
          rotation=(0, 28, 32) if name == "rotated" else (0, 0, 0), slide=name == "hover")
    actor(0, (offset+1.5+half, 4, -5), (3, 4, .4), blue, hidden=not gap)
    for x in (-6.5, -4, -2, 0, 2, 4, 6.5):
        for y in (2, 4, 6):
            colour = (1, .01, .01) if x == 0 else (.02, .9, .16)
            z = -3 if name == "foreground" and x == 0 and y == 4 else -11
            actor(1, (x, y, z), (1, 1, 1), colour)
    eye = -8 if name == "camera-beyond-wall" else 0
    return (struct.pack("<8sIII40f6f", b"SCWORLD\x01", len(actors), 0, 0,
                        *SETTINGS, 0, 4, eye, 0, 0, 60) + b"".join(actors))


def capture(player, directory, frame, scale, enabled):
    image = directory / ("on.ppm" if enabled else "off.ppm")
    image.unlink(missing_ok=True)
    command = [player, "--headless", "--fly", "--level", directory / "fixture.scw",
               "--frames", str(frame), "--quality", "2", "--size", f"{WIDTH}x{HEIGHT}",
               "--capture", image]
    if scale != 100:
        command.extend(["--scale", str(scale)])
    if not enabled:
        command.append("--no-occlusion")
    log = subprocess.check_output(command, text=True)
    magic, size, depth, pixels = image.read_bytes().split(b"\n", 3)
    if (magic, size, depth, len(pixels)) != (
        b"P6", f"{WIDTH} {HEIGHT}".encode(), b"255", WIDTH * HEIGHT * 3
    ):
        raise ValueError("Invalid PPM capture")
    grid = re.search(
        r"Occlusion (\d+) x (\d+), covered (\d+), occluders (\d+), tested (\d+), "
        r"hidden (\d+), clusters (\d+), hidden clusters (\d+)", log)
    if not grid:
        raise ValueError(log)
    if scale != 100 and f"Internal {WIDTH*scale//100} × {HEIGHT*scale//100} " not in log:
        raise ValueError(log)
    names = "width height covered occluders tested hidden clusterTests hiddenClusters"
    stats = dict(zip(names.split(), map(int, grid.groups())))
    triangles = int(re.search(r"(\d+) visible triangles", log)[1])
    renderer = re.search(r"Renderer  (.+)", log)[1]
    return pixels, stats, triangles, renderer


def compare(player, directory, case, scale, captures):
    name, frame, colour, clear = case
    (directory / "fixture.scw").write_bytes(scene(name))
    before, off, count, renderer = capture(player, directory, frame, scale, False)
    after, on, reduced, device = capture(player, directory, frame, scale, True)

    def check(ok, detail):
        if not ok:
            raise RuntimeError(f"{name}, frame {frame}, {scale}%: {detail}, {off=}, {on=}")

    check(renderer == device, "renderer changed")
    if before != after:
        changed = sum(a != b for a, b in zip(before, after))
        check(False, f"{changed} changed bytes")
    check(not any(off.values()), "off switch failed")
    check((on["width"], on["height"]) ==
          (math.ceil(WIDTH*scale/800), math.ceil(HEIGHT*scale/800)), "wrong grid size")
    check(on["hidden"] <= on["tested"] and not on["clusterTests"], "invalid counters")
    if clear:
        check(not (on["covered"] or on["occluders"] or on["hidden"]) and count == reduced,
              "unexpected blocker")
    else:
        check(on["covered"] and on["occluders"] and on["hidden"] and reduced < count,
              "no triangles saved")
    sample_x = WIDTH//2 + (3 if name == "offset-slit" else 0)
    sample = 3 * ((HEIGHT//2)*WIDTH + sample_x)
    rgb = list(after[sample:sample+3])
    if colour:
        delta = rgb[0] - rgb[2]
        check(delta > 20 if colour == "red" else delta < -20, f"expected {colour}, got {rgb}")
    if captures:
        prefix = captures / f"{scale}-{name}-{frame}"
        prefix.with_suffix(".scw").write_bytes((directory / "fixture.scw").read_bytes())
        for state in ("off", "on"):
            prefix.with_suffix(f".{state}.ppm").write_bytes((directory / f"{state}.ppm").read_bytes())
    return renderer, dict(name=name, frame=frame, scale=scale, **on,
                          trianglesBefore=count, trianglesAfter=reduced,
                          sampleX=sample_x, sampleY=HEIGHT//2, sampleRGB=rgb,
                          rgbSHA256=hashlib.sha256(after).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path, help="player with desktop,levels,gameplay,occlusion")
    parser.add_argument("--temporal", type=Path, help="second player with upscale added")
    parser.add_argument("--captures", type=Path, help="new directory for each fixture and PPM pair")
    args = parser.parse_args()
    if args.captures:
        args.captures.mkdir(parents=True)
    frames = []
    runs = [(args.player.resolve(), CASES, 100)]
    if args.temporal:
        runs.extend((args.temporal.resolve(), TEMPORAL, scale) for scale in (75, 50))
    modules = {}
    with tempfile.TemporaryDirectory() as temp:
        for player, cases, scale in runs:
            modules[scale] = subprocess.check_output([player, "--modules"], text=True).strip()
            required = {"desktop", "occlusion", "gameplay", "levels"}
            features = set(modules[scale].split(","))
            if not required <= features or ("taa" in features) != (scale < 100):
                raise ValueError(f"Unexpected player modules for {scale}%: {features}")
            for case in cases:
                renderer, entry = compare(player, Path(temp), case, scale, args.captures)
                frames.append(entry)
            poses = {f["rgbSHA256"] for f in frames if f["name"] == "hover" and f["scale"] == scale}
            if len(poses) != 3:
                raise RuntimeError(f"Expected three distinct wall poses at {scale}%")
    print(json.dumps(dict(width=WIDTH, height=HEIGHT, renderer=renderer, modules=modules,
                          comparedPixels=WIDTH*HEIGHT*len(frames), changedBytes=0,
                          frames=frames), indent=2))


if __name__ == "__main__":
    main()
