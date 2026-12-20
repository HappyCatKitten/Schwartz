"""Reproduce the two sand archive comparisons from a staged Cove --sand build."""
import argparse
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from page_codec.run import sizes

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "examples/showcase"))
import geometry


def describe(path):
    info = sizes(path)
    with path.open("rb") as stream:
        header = stream.read(128)
    info["source_triangles"] = struct.unpack_from("<I", header, 16)[0]
    info["root_triangles"] = struct.unpack_from("<I", header, 64 + 40)[0]
    return info


def measure(cooked):
    plan = geometry.read(cooked / "geometry/index.json")
    meta = geometry.read(cooked / "meta.json")
    models = geometry.split(cooked, meta)
    proxies = {item["slot"]: item["row"] for item in plan.get("proxies", [])}
    if set(proxies) != {44, 46}:
        raise ValueError("Expected a six-scan geometry cook with --sand")
    if meta.get("geometryError") != 1 or meta.get("fullGeometryError") != 0.5:
        raise AssertionError("Expected 2 px Compact and 0.5 px Full in the six-scan profile")
    # Stale medium tiers must be caught before enumerating package parts.
    changed = geometry.read(cooked / "meta.json")
    changed["detail"] = [row for row in changed["detail"] if row["tier"] != 1]
    try:
        geometry.split(cooked, changed)
    except ValueError as exc:
        if "medium fallback" not in str(exc):
            raise
    else:
        raise AssertionError("A missing input tier escaped validation")

    baseline = geometry.read(HERE / "page_codec/results.json")["archives"]
    unchanged = {slot: geometry.digest(models[int(slot)]) == record["codec"]["sha256"]
                 for slot, record in baseline.items()}
    scans = {}
    with tempfile.TemporaryDirectory() as tmp:
        for name, row in plan["records"].items():
            parts = row["parts"]
            slots = [slot for slot in proxies if any(p["first"] == slot for p in parts)]
            if not slots:
                continue
            command = ["cargo", "run", "--locked", "--release", "--quiet", "--features",
                       "clusters,levels", "--example", "instance_geometry", "--", "--graph", "--page-codec"]
            args = [geometry.local(cooked, name), tmp, str(parts[0]["first"]), *map(str, slots)]
            subprocess.run(command + args, cwd=ROOT, check=True)
            for slot in slots:
                scans[slot] = {"graph": describe(Path(tmp, f"{slot}.scmesh"))}
                medium = proxies[slot]
                command.extend(["--proxy", str(slot), geometry.local(cooked, medium["file"]),
                                str(slot - medium["first"])])
            subprocess.run(command + args, cwd=ROOT, check=True)
            for slot in slots:
                result = describe(Path(tmp, f"{slot}.scmesh"))
                if result["sha256"] != geometry.digest(models[slot]):
                    raise ValueError(f"Unable to reproduce slot {slot} from the medium and near tiers")
                scans[slot]["proxy"] = result
    if scans.keys() != proxies.keys():
        raise ValueError("Unexpected near slot layout")
    return dict(matches_four_scan_build=unchanged, scans=scans)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    cli.add_argument("--out", type=Path)
    args = cli.parse_args()
    result = json.dumps(measure(args.work.resolve() / "cooked"), indent=2)
    if args.out:
        args.out.write_text(result + "\n", encoding="utf-8")
    print(result)
