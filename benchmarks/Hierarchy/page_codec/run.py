"""Verify the Cove graph archives and compare per-page transfer and decode cost."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import struct
import subprocess
import tempfile
import zlib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SLOTS = (9, 12, 15, 24)
TARGET = "wasm32-unknown-unknown"


def sizes(path):
    data = path.read_bytes()
    count = struct.unpack_from("<I", data, 8)[0]
    compressed = []
    coded = 0
    decoded = []
    for i in range(count):
        triangles, vertices, offset, length = struct.unpack_from("<IIII", data, 64 + i * 64 + 40)
        # Match the hosted path. The root GET includes the header and directory.
        chunk = data[offset if i else 0:offset + length]
        compressed.append(len(gzip.compress(chunk, compresslevel=7, mtime=0)))
        coded += struct.unpack_from("<I", data, offset)[0] == 0x7FC1C002
        decoded.append(vertices * 48 + triangles * 12)
    return dict(sha256=hashlib.sha256(data).hexdigest(), archive=len(data), pages=count,
                coded=coded, root_gzip=compressed[0], all_gzip=sum(compressed),
                decoded=sum(decoded), max_decoded=max(decoded))


def probe(work):
    # A local path dependency lets Cargo apply the user's target and linker
    # flags to both Rust builds. Nothing is added to the engine manifest.
    target = Path(os.environ.get("CARGO_TARGET_DIR", work / "target")).resolve()
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    (work / "Cargo.toml").write_text(f"""[package]
name = "page_probe"
version = "0.1.0"
edition = "2021"
[workspace]
[dependencies]
schwartz = {{ path = {json.dumps(str(ROOT), ensure_ascii=False)}, features = ["clusters"] }}
[lib]
crate-type = ["cdylib"]
[profile.release]
panic = "abort"
codegen-units = 1
lto = true
""", encoding="utf-8")
    (work / "src").mkdir()
    for name in ("main.rs", "lib.rs"):
        shutil.copyfile(HERE / "probe.rs", work / "src" / name)
    cmd = ["cargo", "build", "--release", "--offline"]
    subprocess.run([*cmd, "--bin", "page_probe"], cwd=work, env=env, check=True)
    subprocess.run([*cmd, "--lib", "--target", TARGET], cwd=work, env=env, check=True)
    return (target / "release" / ("page_probe.exe" if os.name == "nt" else "page_probe"),
            target / TARGET / "release/page_probe.wasm")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("geometry", type=Path, help="cooked/geometry from --graph, without --page-codec")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    pairs = []
    report = dict(machine=platform.machine(), python=platform.python_version(),
                  zlib=zlib.ZLIB_RUNTIME_VERSION, rustc=subprocess.check_output(
                      ["rustc", "--version"], text=True).strip(),
                  node=subprocess.check_output(["node", "--version"], text=True).strip())
    with tempfile.TemporaryDirectory(prefix="scmesh-") as tmp:
        folder = Path(tmp)
        for slot in SLOTS:
            src = args.geometry / f"{slot}.scmesh"
            if sizes(src)["coded"]:
                parser.error(f"{src.name} already uses the new codec")
            pairs.append((src, folder / src.name))
        native, wasm = probe(folder)
        files = [item for pair in pairs for item in pair]
        for name, cmd in [("native", [native]), ("wasm", ["node", HERE / "wasm.mjs", wasm])]:
            samples = json.loads(subprocess.check_output([*cmd, *files]))
            report[name + "_us"] = dict(legacy=samples[0], codec=samples[1],
                                       medians=list(map(statistics.median, samples)))
        report["archives"] = {a.stem: dict(legacy=sizes(a), codec=sizes(b)) for a, b in pairs}
        for key in ("archive", "pages", "coded", "root_gzip", "all_gzip", "decoded"):
            report[key] = [sum(row[mode][key] for row in report["archives"].values())
                           for mode in ("legacy", "codec")]
    result = json.dumps(report, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(result, encoding="utf-8")
    print(result, end="")


if __name__ == "__main__":
    main()
