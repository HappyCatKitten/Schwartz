"""Cook the same Dynamo level and authoring palette as dynamic and fixed SDKs."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]


def cook(directory, backdrop=False, sparse=False):
    """Use a fresh directory. Reuse Cargo's cache, never an old measurement."""
    directory = directory.resolve()
    directory.mkdir(parents=True)
    subprocess.run(["cargo", "run", "--locked", "--release", "--no-default-features",
                    "--features", "levels", "--example", "dynamo", "--", directory], cwd=ROOT, check=True)
    level = directory / "dynamo.scw"
    backdrop = backdrop or sparse
    if backdrop:
        data = bytearray(level.read_bytes())
        if struct.unpack_from("<ff", data, 204) != (1., 101.):
            raise ValueError("Dynamo backdrop moved. Verify the fixture before assigning its texture.")
        # The backdrop uses stock style 0 on mesh 1. Retain the highest array layer.
        struct.pack_into("<f", data, 204 + 18*4, 6.)
        if sparse:
            # Exercise both array ends independently. The gasket on mesh 0 uses
            # authored slot 2 while the separate studio mesh still uses slot 6.
            if (data[:8] != b"SCWORLD\x01" or struct.unpack_from("<III", data, 8) != (5, 0, 2)
                    or struct.unpack_from("<ff", data, 204+128) != (2., 100.)):
                raise ValueError("Check the actor table before assigning a second texture.")
            struct.pack_into("<f", data, 204 + 128 + 18*4, 2.)
            mesh = 204 + 5*128
            n, = struct.unpack_from("<I", data, mesh)
            changed = 0
            for i in range(n):
                style = mesh + 8 + i*48 + 11*4
                if struct.unpack_from("<f", data, style)[0] == 5.:
                    struct.pack_into("<f", data, style, 0.)
                    changed += 1
            if not changed:
                raise ValueError("No gasket vertices")
        level.write_bytes(data)
    doc = json.loads((ROOT / "examples/materials/dynamo.json").read_bytes())
    # Intentional dormant style and full palette to exercise stripping on a fixed scene.
    doc["styles"]["31"] = doc["styles"]["16"]
    graph = directory / "attached.json"
    graph.write_text(json.dumps(doc))
    report = {"schema": 1, "backdrop": backdrop, "sparse": sparse, "sourceSHA256": hashlib.sha256(level.read_bytes()).hexdigest()}
    for build, mode in (("before", []), ("after", ["--fixed-level"])):
        path = directory / f"{build}.json"
        sdk = directory / f"{build}.mjs"
        subprocess.run([sys.executable, "build.py", "--compact", "--small", "--level", level, "--materials", graph,
                        "--modules", "webgpu,shadows,bloom,taa,textures,profiling", *mode,
                        "--sdk-only", "--sdk", sdk, "--report", path], cwd=ROOT, check=True)
        record = report[build] = json.loads(path.read_bytes())
        record["sdkSHA256"] = hashlib.sha256(sdk.read_bytes()).hexdigest()
        if record["webgpu_unsupported"] or record["sdk_bytes"] != sdk.stat().st_size:
            raise ValueError("Incomplete SDK")
    before, after = report["before"], report["after"]
    layers = [2, 6] if sparse else [6] if backdrop else []
    if (before["webp_layers"] != 14 or after["webp_layers"] != 2 * len(layers)
            or after["fixed_level"]["stripped_styles"] != [31]
            or after["fixed_level"]["texture_layers"] != layers
            or before["materials"]["styles"] != [16, 17, 18, 19, 20, 21, 31]
            or before["sdk_bytes"] <= after["sdk_bytes"]):
        raise ValueError("Unexpected cook reachability or SDK size")
    (directory / "sizes.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="New output directory")
    parser.add_argument("--backdrop", action="store_true", help="Exercise partial array remapping")
    parser.add_argument("--sparse", action="store_true", help="Retain nonconsecutive layers 2 and 6")
    args = parser.parse_args()
    cook(args.directory, args.backdrop, args.sparse)
