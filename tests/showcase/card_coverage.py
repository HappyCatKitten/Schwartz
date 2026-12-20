"""Create equal-budget and dense controls from a local Full Lower Sector stage."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def card_hash(site, net):
    """Read the actual hosted atlas independently of the re-cook."""
    key = net["full"]["files"]["cards.bin"]
    packed = bytearray(net["lengths"][key])
    for name, length, spans in net["shared"] + net["full"]["chunks"]:
        if not any(index == key for index, _, _ in spans):
            continue
        if not re.fullmatch("[a-f0-9]{64}", name):
            raise ValueError("Invalid local chunk ID")
        body = (site / "chunks" / (name + ".bin")).read_bytes()
        if len(body) != length or digest(body) != name:
            raise ValueError("Bad card chunk " + name)
        p = 0
        for index, offset, size in spans:
            if index == key:
                packed[offset:offset+size] = body[p:p+size]
            p += size
    return digest(gzip.decompress(packed))


def prepare(site, out):
    out.mkdir(parents=True)
    extract = runpy.run_path(str(Path(__file__).with_name("card_precision.py")))["extract"]
    site_hash = extract(site, out)
    stage = json.loads(re.search(rb'id="stage" type="application/json">(.*?)</script>',
                                 (site / "index.html").read_bytes())[1])
    net = stage["network"]
    if net["compact"]["files"]["bounce.bin"] != net["full"]["files"]["bounce.bin"]:
        raise ValueError("The material table must match the Full renderer")
    hosted = card_hash(site, net)
    view_args = runpy.run_path(str(ROOT / "examples/showcase/bake/cards.py"))["coverage_views"]
    views = view_args(stage["meta"]["cameras"])
    report = {"site": site_hash, "hosted": hosted, "viewSize": [640, 360]}
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    cargo = ["cargo", "build", "--release", "--locked", "--example", "surface_cards",
             "--example", "coverage_room", "--features", "levels,radiance,surfaces"]
    subprocess.run(cargo, cwd=ROOT, check=True)
    examples = target / "release" / "examples"
    for name, budget, args in [("before", 15000, []), ("after", 15000, views), ("full", 131072, [])]:
        path = out / (name + ".bin")
        cmd = [examples / "surface_cards", out / "stage.scw", out / "bounce.bin", path,
               "--precise-emission", "--secondary-cards", str(budget), *args]
        start = time.perf_counter()
        output = subprocess.check_output(cmd, cwd=ROOT, text=True)
        elapsed = time.perf_counter() - start
        print(output, end="")
        raw = path.read_bytes()
        if raw[:8] != b"SCCARDS2":
            raise ValueError("Expected layered surface cards")
        count, secondary = struct.unpack_from("<I16xI", raw, 20)
        row = report[name] = dict(sha256=digest(raw), seconds=round(elapsed, 4), cards=count,
                                  secondary=secondary, staticBytes=len(raw)-64)
        if args:
            row["coverage"] = {k: int(v) for k, v in re.findall(r"(\w+)=(\d+)", output.splitlines()[0])}
    for name in ("before", "after"):
        if report[name]["secondary"] != 15000 or report[name]["staticBytes"] != report["before"]["staticBytes"]:
            raise ValueError("Mismatched 15k controls")
    if report["full"]["secondary"] <= 15000 or report["after"]["sha256"] == report["before"]["sha256"]:
        raise ValueError("Controls must be distinct")
    if hosted not in (report["before"]["sha256"], report["after"]["sha256"]):
        raise ValueError("The hosted atlas does not match either 15k control")
    subprocess.run([examples / "coverage_room", out], cwd=ROOT, check=True)
    subprocess.run([sys.executable, ROOT / "build.py", "--compact", "--modules",
                    "layered_cards,transport_links,levels", "--sdk-only", "--sdk", out / "room.mjs"],
                   cwd=ROOT, check=True)
    (out / "cook.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--site", type=Path, default=ROOT / "dist/site/scenes/lower-sector")
    cli.add_argument("--out", type=Path, required=True, help="Fresh directory for local controls")
    opts = cli.parse_args()
    prepare(opts.site.resolve(), opts.out.resolve())
