"""Cook a static card capture with the same material gains as the runtime."""
import argparse
import json
import math
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[3]


def table(materials, raw):
    source = bytearray(raw)
    side, count = struct.unpack_from("<II", source)
    stride = 32 + 8 * side ** 2
    if len(materials) != count or len(source) != 8 + count * stride:
        raise ValueError("Surface and bounce tables do not match")
    for i, material in enumerate(materials):
        address = 8 + stride * i
        # The CPU probe solver uses the mean power of the sign flicker.
        # Apply this before the static capture, preserving any normalization
        # applied by tools/bounce_cook.py to low-intensity emissive maps.
        if material[8] & 8:
            gain, = struct.unpack_from("<f", source, address + 8)
            struct.pack_into("<f", source, address + 8, gain / math.pi)
    return source


def coverage_views(cameras):
    if not cameras or any(len(camera) != 6 for camera in cameras):
        raise ValueError("Expected authored [X, Y, Z, yaw, pitch, FOV] cameras")
    return [arg for camera in cameras for arg in ("--view", *map(str, camera), "640", "360")]


def cook(folder, precise=False, secondary=0, coverage=False):
    folder = folder.resolve()
    meta_path = folder / "meta.json"
    meta = json.loads(meta_path.read_text())
    pack = json.loads((folder / "pack.json").read_text())
    maps = table(pack["materials"], (folder / "bounce.bin").read_bytes())
    name = "cards.bin"
    with TemporaryDirectory(dir=folder) as temp:
        path = Path(temp)
        source = path / "mean.bin"
        source.write_bytes(maps)
        subprocess.run(["cargo", "run", "--release", "--manifest-path", str(ROOT / "Cargo.toml"),
                        "--example", "surface_cards", "--features", "levels,radiance,surfaces",
                        "--", str(folder / "stage.scw"), str(source), str(path / name),
                        *(["--precise-emission"] if precise else []),
                        *(["--secondary-cards", str(secondary)] if secondary else []),
                        *(coverage_views(meta["cameras"]) if coverage else [])],
                       cwd=ROOT, check=True)
        with (path / name).open("rb") as capture:
            count, = struct.unpack_from("<I", capture.read(64), 40)
        meta["surfaceCache"] = dict(file=name)
        if count:
            meta["surfaceCache"]["secondary"] = count
        if name not in meta["streams"]:
            meta["streams"].append(name)
        (path / "meta.json").write_text(json.dumps(meta, ensure_ascii=False, separators=(",", ":")))
        (path / name).replace(folder / name)
        (path / "meta.json").replace(meta_path)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("cooked", type=Path)
    cli.add_argument("--precise-emission", action="store_true")
    cli.add_argument("--secondary-cards", type=int, default=0)
    cli.add_argument("--card-coverage", action="store_true", help="Prioritize material views visible to authored cameras")
    args = cli.parse_args()
    if not 0 <= args.secondary_cards <= 131072:
        cli.error("--secondary-cards must be between 0 and 131072")
    if args.card_coverage and not args.secondary_cards:
        cli.error("--card-coverage needs --secondary-cards")
    cook(args.cooked, args.precise_emission, args.secondary_cards, args.card_coverage)
