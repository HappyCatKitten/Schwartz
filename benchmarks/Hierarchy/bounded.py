"""Rebuild both policies from a staged Cove --sand cook and audit resident zooms."""
import argparse
import json
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "examples/showcase"))
import geometry


def binaries():
    output = subprocess.check_output([
        "cargo", "build", "--locked", "--release", "--no-default-features", "--features", "levels,clusters",
        "--example", "instance_geometry", "--example", "cluster_bench", "--message-format=json-render-diagnostics",
    ], cwd=ROOT, text=True)
    records = map(json.loads, output.splitlines())
    return {r["target"]["name"]: r["executable"] for r in records if r.get("executable")}


def collect(cooked):
    plan = geometry.read(cooked / "geometry/index.json")
    if plan.get("bounded") or plan.get("pageCodec") != "planes" or not plan.get("graph"):
        raise ValueError("Expected the original graph + page codec cook with --sand")
    archives = geometry.split(cooked, geometry.read(cooked / "meta.json"))
    proxies = {item["slot"]: item["row"] for item in plan["proxies"]}
    if sorted(archives) != [9, 12, 15, 24, 44, 46] or sorted(proxies) != [44, 46]:
        raise ValueError("Expected the six-scan Cove stage")
    exe = binaries()
    report = {"schema": 1, "viewport": [1280, 720], "focal_px": 720,
              "scope": "CPU, resident pages, camera translation, 241 frames per scan. Same lens correction in both modes. Sampled projected geometry distances. No rendered image or timing claim.",
              "slots": {}}
    for slot, expected in archives.items():
        source = geometry.local(cooked, f"geometry/near_{slot}.scw")
        data = {"source_sha256": geometry.digest(source)}
        opts = []
        if slot in proxies:
            proxy = proxies[slot]
            path = geometry.local(cooked, proxy["file"])
            opts = ["--proxy", str(slot), path, str(slot - proxy["first"])]
            data["medium_sha256"] = geometry.digest(path)
        for label, flag in [("before", "--graph"), ("after", "--bounded")]:
            with tempfile.TemporaryDirectory() as tmp:
                subprocess.run([exe["instance_geometry"], flag, "--page-codec", *opts, source, tmp,
                                str(slot), str(slot)], check=True)
                archive = Path(tmp, f"{slot}.scmesh")
                digest = geometry.digest(archive)
                with archive.open("rb") as stream:
                    center_extent = list(struct.unpack_from("<6f", stream.read(88), 64))
                if data.setdefault("camera_center_extent", center_extent) != center_extent:
                    raise ValueError(f"Different camera path for slot {slot}")
                if label == "before" and geometry.digest(expected) != digest:
                    raise ValueError(f"Original staged archive for slot {slot} changed")
                mode = "--zoom-proxy" if opts else "--zoom"
                args = ["--reference"] if label == "before" else []
                log = subprocess.check_output([exe["cluster_bench"], mode, archive, *args], text=True)
                result = data[label] = json.loads(log.splitlines()[-1])
                result["sha256"] = digest
                if not opts:
                    match = re.search(r"Passed (\d+) complete exterior and chart checks with (\d+) paired", log)
                    if not match or int(match[1]) != (result["pages"] - 1) // 2:
                        raise ValueError("Incomplete interface audit")
                    result["checked_interfaces"], result["paired_seam_contractions"] = map(int, match.groups())
                if result["frames"] != 241 or not result["projected_pairs"]:
                    raise ValueError("Incomplete zoom")
                rows = result["zoom"]
                if (len(rows) != result["frames"] or max(row[0] for row in rows) != result["sample_peak_px"]
                        or sum(row[1] for row in rows) != result["triangles_sum"]
                        or sum(row[2] for row in rows) != result["projected_pairs"]
                        or any(row[3] and row[2] for row in rows)):
                    raise ValueError("Zoom trace differs from summary")
        if data["before"]["source_triangles"] != data["after"]["source_triangles"]:
            raise ValueError("Changed source triangle count")
        report["slots"][slot] = data
    return report


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path, help="Workspace containing cooked/geometry")
    cli.add_argument("--out", type=Path, required=True, help="New JSON report")
    args = cli.parse_args()
    result = collect(args.work.resolve() / "cooked")
    with args.out.open("x", encoding="utf-8") as file:
        json.dump(result, file, indent=2)
        file.write("\n")
