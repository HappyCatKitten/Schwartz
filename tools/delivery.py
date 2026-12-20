"""Make independently decodable HTTP ranges from validated Schwartz archives."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import zlib

import paged

MAX = 24 << 20


def describe(path):
    with path.open("rb") as f:
        h = f.read(64)
        if h.startswith(b"SCMESH"):
            info = paged.scan(0, path)
            sizes = [struct.unpack_from("<I", f.read(64), 52)[0] for _ in range(info["pages"])]
            return "mesh", info, sizes[1:]
        if h.startswith(b"SCTILE"):
            info = paged.scan_texture(path)
            return "texture", info, [info["page_bytes"]] * (info["pages"] - 1)
        if h.startswith(b"SCPART"):
            info, _ = paged.scan_partition(path)
            f.seek(64 + 32 * len(info["slots"]))
            sizes = [struct.unpack_from("<I", f.read(64), 36)[0] for _ in range(info["cells"])]
            return "cells", info, sizes
    raise ValueError(f"Unknown paged archive {path}")


def pack(path, dest, raw=False):
    """Range 0 covers the directory and pinned data. Each other range is one page."""
    kind, info, lengths = describe(path)
    parts = []
    digest = hashlib.sha256()
    if dest.exists() or dest.with_suffix(".json").exists() or dest.suffix != ".scd":
        raise ValueError("Choose a fresh .scd output and adjacent .json file")
    with path.open("rb") as f, tempfile.NamedTemporaryFile(dir=dest.parent) as tmp:
        for n in [info["initial_bytes"], *lengths]:
            if n < 1 or n > MAX:
                raise ValueError("Unsupported page size")
            data = f.read(n)
            digest.update(data)
            # Never inflate transfer charges for an incompressible page.
            part = data if raw else gzip.compress(data, compresslevel=5, mtime=0)
            if len(part) >= n:
                part = data
            parts.append([n, len(part), hashlib.sha256(data).hexdigest()])
            tmp.write(part)
        if f.read(1) or digest.hexdigest() != info["sha256"]:
            raise ValueError("Asset changed during packaging")
        manifest = {"version": 1, "kind": kind, "size": info["bytes"],
                    "bytes": tmp.tell(), "sha256": info["sha256"], "parts": parts}
        tmp.seek(0)
        with dest.open("xb") as out:
            while chunk := tmp.read(1 << 20):
                out.write(chunk)
    with dest.with_suffix(".json").open("x", encoding="utf-8") as f:
        json.dump(manifest, f, separators=(",", ":"))
        f.write("\n")
    return manifest


def validate(dest):
    manifest = json.loads(dest.with_suffix(".json").read_bytes())
    if (manifest["version"] != 1 or not 1 <= len(manifest["parts"]) <= 262143
            or manifest["bytes"] != dest.stat().st_size or not 0 < manifest["size"] < 1 << 31):
        raise ValueError("Invalid bundle index")
    digest = hashlib.sha256()
    with dest.open("rb") as f:
        total = 0
        for n, length, expected in manifest["parts"]:
            if (type(n) is not int or type(length) is not int or not 0 < length <= n <= MAX
                    or total + n > manifest["size"]):
                raise ValueError("Invalid delivery range")
            data = f.read(length)
            if length < n:
                decoder = zlib.decompressobj(wbits=31)
                data = decoder.decompress(data, n + 1)
                if decoder.unused_data or not decoder.eof:
                    raise ValueError("Trailing, short or oversized compressed page")
            if len(data) != n or hashlib.sha256(data).hexdigest() != expected:
                raise ValueError("Damaged delivery range")
            digest.update(data)
            total += n
        if total != manifest["size"] or f.read(1) or digest.hexdigest() != manifest["sha256"]:
            raise ValueError("Invalid offline bundle")
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="Output .scd file or existing file to verify")
    parser.add_argument("--pack", type=Path, help="Input .scmesh, .sctex or .scpart")
    parser.add_argument("--raw", action="store_true", help="Omit gzip for hosts without DecompressionStream")
    args = parser.parse_args()
    if args.pack:
        pack(args.pack, args.bundle, args.raw)
    manifest = validate(args.bundle)
    print(f'{manifest["kind"]}: {len(manifest["parts"])} ranges, '
          f'{manifest["bytes"]} encoded bytes, {manifest["size"]} decoded bytes')


if __name__ == "__main__":
    main()
