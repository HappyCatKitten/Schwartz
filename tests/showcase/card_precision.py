"""Replay a local Lower Sector build with a test-only unquantized emission atlas."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def extract(site, work):
    html = (site / "index.html").read_bytes()
    node = re.search(rb'<script id="stage" type="application/json">(.*?)</script>', html)
    if not node:
        raise ValueError("Expected a hosted Lower Sector stage in --site")
    stage = json.loads(node[1])
    if stage["meta"]["title"] != "Lower Sector" or "network" not in stage:
        raise ValueError("Expected the Lower Sector stage with its chunks directory")
    net = stage["network"]
    wanted = {net["sdk"]["project"]: "stage.scw", net["compact"]["files"]["bounce.bin"]: "bounce.bin"}
    buffers = {key: bytearray(net["lengths"][key]) for key in wanted}
    for digest, length, spans in net["shared"] + net["compact"]["chunks"]:
        if not any(index in wanted for index, _, _ in spans):
            continue
        if not re.fullmatch("[a-f0-9]{64}", digest):
            raise ValueError("Invalid local chunk ID")
        body = (site / "chunks" / (digest + ".bin")).read_bytes()
        if len(body) != length or hashlib.sha256(body).hexdigest() != digest:
            raise ValueError("Corrupt stage chunk " + digest)
        p = 0
        for index, offset, size in spans:
            if index in wanted:
                buffers[index][offset:offset + size] = body[p:p + size]
            p += size
    table = runpy.run_path(str(ROOT / "examples/showcase/bake/cards.py"))["table"]
    for index, name in wanted.items():
        raw = gzip.decompress(buffers[index])
        if name == "bounce.bin":
            raw = table(stage["pack"]["materials"], raw)
        (work / name).write_bytes(raw)
    return hashlib.sha256(html).hexdigest()


def cook(work, layers):
    # Instrument a throwaway copy of the native cooker, after coverage and
    # material filtering but before the emission encoding. No runtime hook.
    for name in ("Cargo.toml", "Cargo.lock", "build.rs"):
        shutil.copyfile(ROOT / name, work / name)
    for name in ("shaders", "src"):
        shutil.copytree(ROOT / name, work / name)
    for name in ("native", "examples", "tools", "web"):
        (work / name).symlink_to(ROOT / name, target_is_directory=True)
    file = work / "src/radiance/cards.rs"
    src = file.read_text()
    hooks = {
        "let tile_size = meta_size * 4;": "\n        let mut raw = vec![0u8; tile_size * 4];",
        "let energy = s.material.emission;": """
                    for (i, v) in energy.with(s.area).iter().enumerate() {
                        raw[4*(p+i)..4*(p+i+1)].copy_from_slice(&v.to_le_bytes());
                    }""",
    }
    for key, code in hooks.items():
        if src.count(key) != 1:
            raise ValueError("Update cooker hook for " + key)
        src = src.replace(key, key + code)
    end = "\n        out\n    }\n}"
    if src.count(end) != 1:
        raise ValueError("Update cooker output hook")
    file.write_text(src.replace(end, '\n        std::fs::write("raw.f32", raw).unwrap();' + end))
    cmd = ["cargo", "run", "--release", "--locked", "--example", "surface_cards",
           "--features", "levels,radiance,surfaces", "--", "stage.scw", "bounce.bin"]
    env = dict(os.environ, CARGO_TARGET_DIR=str(work / "target"))
    jobs = [["original.bin"], ["precise.bin", "--precise-emission"]]
    if layers:
        jobs.extend([[name, "--precise-emission", "--secondary-cards", str(count)]
                     for name, count in (("capped.bin", 15000), ("full.bin", 131072))])
    for options in jobs:
        subprocess.run(cmd + options, cwd=work, env=env, check=True, stdout=sys.stderr)
        # Keep the single-card reference when the last run has extra layers.
        if options[0] == "precise.bin":
            (work / "raw.f32").rename(work / "single.f32")


def inspect(work):
    # Independent byte decoder. Include zero channels in the error, and
    # count entire RGB texels reduced to zero by the old logarithmic code.
    raw = (work / "single.f32").read_bytes()
    n = len(raw) // 4
    first = (work / "original.bin").read_bytes()
    second = (work / "precise.bin").read_bytes()
    if first[:8] != b"SCCARDS1" or first[:-n] != second[:-n]:
        raise ValueError("Capture geometry changed")
    old, new = memoryview(first)[-n:], memoryview(second)[-n:]
    half = bytearray(n * 2)
    counts, error, total = [0, 0, 0], [0., 0.], 0.
    for i, pixel in enumerate(struct.iter_unpack("<4f", raw)):
        struct.pack_into("<4e", half, 8 * i, *pixel[:3], 1.)
        p = 4 * i
        code = new[p + 3] - 1
        if old[p + 3] or old[p:p + 3] != new[p:p + 3] or code >= 250:
            raise ValueError("Legacy bytes changed or invalid residual")
        if not any(pixel[:3]):
            if code >= 0 or any(old[p:p + 3]):
                raise ValueError("Spurious emission")
            continue
        counts[0] += 1
        lit = [False, False]
        for c, energy in enumerate(pixel[:3]):
            base = old[p + c]
            corrected = base
            if code >= 0:
                digit = code // 5**c % 5
                d = digit - 2
                if base:
                    bias = max(-1, min(1, d)) if code >= 125 else 0
                    corrected += .1 * (2 * d - bias)
                else:
                    corrected = digit**3 * (.0015625 if code >= 125 else .00625)
            total += energy
            for j, x in enumerate((base, corrected)):
                v = 2 ** (min(255, x) * 8 / 255) - 1
                lit[j] |= v > 0
                error[j] += abs(v - energy)
        for j in range(2):
            counts[j + 1] += lit[j]
    if error[0] <= error[1] or counts[2] <= counts[1]:
        raise ValueError("Expected Lower Sector emitters did not improve")
    (work / "raw.f16").write_bytes(half)
    return dict(nonzero=dict(zip(("float", "original", "precise"), counts)),
                originalL1=error[0] / total, preciseL1=error[1] / total)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--site", type=Path, default=ROOT / "dist/site/scenes/lower-sector")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--emission-only", action="store_true", help="skip WebGPU and browser setup")
    group.add_argument("--layers", action="store_true", help="compare two secondary projection budgets")
    parser.add_argument("--software", action="store_true", help="explicitly request SwiftShader")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="schwartz-precision-") as tmp:
        work = Path(tmp).resolve()
        result = dict(stageSHA256=extract(args.site, work))
        cook(work, args.layers)
        result["emission"] = inspect(work)
        if not args.emission_only:
            script = Path(__file__).with_suffix(".mjs")
            cmd = ["node", str(script), str(args.site.resolve()), str(work)]
            if args.layers:
                cmd.append("--layers")
            if args.software:
                cmd.append("--software")
            result["webgpu"] = json.loads(subprocess.check_output(cmd))
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
