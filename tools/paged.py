"""Parse virtual mesh attachments, validate whole archives, stage external assets."""
import hashlib
from pathlib import Path
import re
import shutil
import struct
import zlib


def _slot(key):
    if not re.fullmatch(r"0|[1-9]\d{0,2}", key) or int(key) >= 256:
        raise ValueError(f"Expected a custom geometry slot from 0 to 255, got {key!r}")
    return int(key)


def attachments(settings, directory, command):
    entries = {}
    if not isinstance(settings, dict):
        raise ValueError("Expected a [geometry] section of mesh slot paths")
    for key, path in settings.items():
        if not isinstance(path, str) or "\0" in path:
            raise ValueError("Expected a geometry path string")
        entries[_slot(key)] = directory / path
    overridden = set()
    for pair in command:
        slot, sep, path = pair.partition("=")
        if not sep or not path or slot in overridden:
            raise ValueError("--virtual needs a unique slot=file.scmesh")
        overridden.add(slot)
        entries[_slot(slot)] = Path(path)
    return dict(sorted(entries.items()))


def scan(slot, path):
    with path.open("rb") as f:
        header = f.read(64)
        if (len(header) != 64 or header[:8] != b"SCMESH\x00\x01"
                or zlib.crc32(header[:60]) != int.from_bytes(header[60:], "little")):
            raise ValueError(f"Invalid SCMESH header in {path}")
        nodes, length, triangles, check = struct.unpack_from("<IIII", header, 8)
        if (not 0 < nodes <= 262143 or nodes % 2 == 0 or length != path.stat().st_size
                or length > 1 << 30 or not 1 <= triangles <= 16777216):
            raise ValueError(f"Invalid SCMESH counts in {path}")
        directory = f.read(64 * nodes)
        if len(directory) != 64 * nodes or zlib.crc32(directory) != check:
            raise ValueError(f"Invalid SCMESH directory in {path}")
        digest = hashlib.sha256(header + directory)
        for i in range(nodes):
            offset, n, checksum = struct.unpack_from("<III", directory, 64*i+48)
            if f.tell() != offset or not 0 < n <= 12 * 1024 * 1024:
                raise ValueError(f"Invalid SCMESH page {i} range in {path}")
            page = f.read(n)
            if len(page) != n or zlib.crc32(page) != checksum:
                raise ValueError(f"Invalid SCMESH page {i} in {path}")
            digest.update(page)
            if not i:
                initial = f.tell()
        if f.tell() != length:
            raise ValueError(f"Trailing data in {path}")
    key = digest.hexdigest()
    return dict(slot=slot, pages=nodes, triangles=triangles, bytes=length,
                initial_bytes=initial, sha256=key, filename=f"mesh-{key[:20]}.scmesh")


def stage(entries, info, outputs, report=None):
    """Use a content-derived name so an old deployment can finish in-flight requests."""
    for directory in {p.resolve().parent for p in outputs}:
        for record in info:
            target = directory / record["filename"]
            reserved = [*outputs, *([report] if report else [])]
            if any(target.resolve()==o.resolve() or
                   (target.exists() and o.exists() and target.samefile(o)) for o in reserved):
                raise ValueError(f"Geometry output collision at {target}")
            if target.exists():
                with target.open("rb") as f:
                    if hashlib.file_digest(f, "sha256").hexdigest() != record["sha256"]:
                        raise ValueError(f"Geometry output collision at {target}")
                continue
            directory.mkdir(exist_ok=True, parents=True)
            with entries[record["slot"]].open("rb") as src, target.open("xb") as dest:
                shutil.copyfileobj(src, dest)
