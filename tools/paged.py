"""Validate virtual meshes, partition packs and tiled textures, then stage external assets."""
import hashlib
import math
from pathlib import Path
import re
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


def check_mesh(slot, vertices, indices, manifest):
    """Match the Rust mesh_tag and local-space bounds without copying the mesh."""
    bounds, tag = manifest[slot]
    crc = zlib.crc32(struct.pack("<I", len(vertices) // 48))
    low = [math.inf] * 3
    high = [-math.inf] * 3
    for i in range(0, len(vertices), 48):
        xyz = vertices[i:i+12]
        crc = zlib.crc32(xyz, crc)
        for axis, value in enumerate(struct.unpack("<3f", xyz)):
            low[axis] = min(low[axis], value)
            high[axis] = max(high[axis], value)
    centers = [(a+b)*0.5 for a, b in zip(low, high)]
    halves = [(b-a)*0.5 for a, b in zip(low, high)]
    actual = struct.unpack("<6f", struct.pack("<6f", *centers, *halves))
    if zlib.crc32(indices, crc) != tag or actual != bounds:
        raise ValueError(f"Level geometry differs at partition mesh slot {slot}")


def scan_texture(path):
    """Validate SCTILE v1/v2 without materializing the full image or mip pyramid."""
    with path.open("rb") as f:
        header = f.read(64)
        if len(header) != 64 or header[:7] != b"SCTILE\x00" or header[7] not in (1, 2):
            raise ValueError(f"Invalid SCTILE header in {path}")
        prefix, size, width, height, mip, flags, pages, tile, gutter, stride, crc = struct.unpack_from("<11I", header, 8)
        if (any(not 128 <= dim <= 16384 or dim & (dim-1) for dim in (width, height))
                or (tile, gutter, stride) != (128, 2, 132*132*4)
                or mip != max(width, height).bit_length()-8 or flags & ~3 or any(header[56:])):
            raise ValueError(f"Invalid SCTILE header fields in {path}")
        materials, = struct.unpack_from("<I", header, 52)
        if header[7] == 2:
            grid = 1 << (((materials - 1).bit_length() + 1) // 2)
            if not (1 <= materials <= 64 and width == height >= 128*grid and flags == 2):
                raise ValueError(f"Invalid SCTILE material grid in {path}")
        elif materials:
            raise ValueError(f"Invalid SCTILE header fields in {path}")
        count = sum(max(1, width >> (7+i)) * max(1, height >> (7+i)) for i in range(mip+1))
        if (pages != count or prefix != 64+4*pages or size != prefix+pages*stride
                or size != path.stat().st_size):
            raise ValueError(f"Invalid SCTILE ranges in {path}")
        directory = f.read(prefix-64)
        if len(directory) != prefix-64 or zlib.crc32(directory, zlib.crc32(header[:48]+header[52:])) != crc:
            raise ValueError(f"Invalid SCTILE directory in {path}")
        digest = hashlib.sha256(header + directory)
        for i, (checksum,) in enumerate(struct.iter_unpack("<I", directory)):
            data = f.read(stride)
            if len(data) != stride or zlib.crc32(data) != checksum:
                raise ValueError(f"Invalid SCTILE page {i} in {path}")
            digest.update(data)
        if f.read(1):
            raise ValueError(f"Trailing data in {path}")
    key = digest.hexdigest()
    extra = dict(materials=materials, format="bc3x4") if materials else {}
    return dict(**extra, kind="texture", slot=0, width=width, height=height, mips=mip+1,
                repeat=bool(flags & 1), srgb=bool(flags & 2), tile=tile, gutter=gutter, pages=pages,
                page_bytes=stride, bytes=size, directory_bytes=prefix, initial_bytes=prefix+stride,
                sha256=key, filename=f"texture-{key[:20]}.sctex")


_RECORD = struct.Struct("<HHBBBb18fI")
_MIN_SIZE = struct.unpack("<f", struct.pack("<f", 0.005))[0]
_PRIMITIVES = ((1 << 23) - 1) & ~((1 << 15) | (1 << 16))  # No point lights or spawn markers.


def _inside(cell, local, pos, rotation, scale):
    """Conservative Y-X-Z transform matching the runtime's bounds check."""
    x, y, z = map(math.radians, rotation)
    sx, sy, sz = math.sin(x), math.sin(y), math.sin(z)
    cx, cy, cz = math.cos(x), math.cos(y), math.cos(z)
    axes = ((cy*cz + sy*sx*sz, sy*sx*cz - cy*sz, sy*cx),
            (cx*sz, cx*cz, -sx),
            (cy*sx*sz - sy*cz, sy*sz + cy*sx*cz, cy*cx))
    # Rust cooks in f32. Allow rounding in both rotation angles and world position.
    error = 0.0001 + 3e-7*max(map(abs, pos))
    error += (2e-6 + 2e-7*(abs(x)+abs(y)+abs(z))) * max(scale) * max(map(abs, local))
    for i, row in enumerate(axes):
        ax, ay, az = (a*b for a, b in zip(row, scale))
        c = pos[i] + ax*local[0] + ay*local[1] + az*local[2]
        h = abs(ax)*local[3] + abs(ay)*local[4] + abs(az)*local[5]
        if c-h < cell[i]-error or c+h > cell[i+3]+error:
            return False
    return True


def _check_actors(data, count, proxies, mask, meshes, cell, context, materials):
    for i, record in enumerate(_RECORD.iter_unpack(data), start=1):
        local, kind, flags, body, shape, texture = record[:6]
        if proxies:
            if local > count or body != 0 or not flags & 4:
                raise ValueError(f"Invalid SCPART proxy {i} in {context}")
        elif local != i:
            raise ValueError(f"Invalid SCPART local ID {local} in {context}")
        declared = bool(mask & (1 << kind)) if kind < 23 else kind - 100 in meshes
        x, y, z, rx, ry, rz, sx, sy, sz, r, g, b, rough, metal, glow, radius, friction, bounce = record[6:-1]
        if (not declared or body > 1 or shape > 2 or flags & ~7 or not -5 - materials <= texture <= 6
                or not all(map(math.isfinite, record[6:-1]))
                or max(abs(x), abs(y), abs(z)) > 1_000_000 or max(abs(rx), abs(ry), abs(rz)) > 36000
                or min(sx, sy, sz) < _MIN_SIZE or max(sx, sy, sz) > 1000
                or min(r, g, b) < 0 or max(r, g, b) > 2
                or not 0.025 <= rough <= 1 or not 0 <= metal <= 1 or not 0 <= glow <= 250
                or not 0.05 <= radius <= 500 or not 0 <= friction <= 2 or not 0 <= bounce <= 1):
            raise ValueError(f"Invalid SCPART actor {i} in {context}")
        if kind >= 100:
            local_bounds, _ = meshes[kind-100]
        else:
            # Unit primitives, hard-surface props with trim, then tall vegetation and poles.
            extent = (0.5 if kind in (0, 1, 2, 3, 4, 13, 20) else
                      0.55 if kind in (5, 6, 7, 9, 11, 12, 21, 22) else 1.5)
            local_bounds = (0, 0, 0, extent, extent, extent)
        if not _inside(cell, local_bounds, (x, y, z), (rx, ry, rz), (sx, sy, sz)):
            raise ValueError(f"Invalid SCPART bounds for actor {i} in {context}")


def scan_partition(path, materials=1):
    """Check all ranges using only the resident prefix and one cell at a time."""
    with path.open("rb") as f:
        header = f.read(64)
        if len(header) != 64 or header[:8] != b"SCPART\x00\x01":
            raise ValueError(f"Invalid SCPART header in {path}")
        prefix, size, cells, pitch, proxies, actors, slots = struct.unpack_from("<IIIfIII", header, 8)
        stride, entry, mesh, crc, mask = struct.unpack_from("<5I", header, 36)
        if ((stride, entry, mesh) != (84, 64, 32) or slots > 256 or not 1 <= pitch <= 8192
                or not 1 <= cells <= 131072 or not cells <= proxies <= min(131072, cells*256)
                or not cells <= actors <= cells*4096 or mask & ~_PRIMITIVES or any(header[56:])
                or prefix != 64 + mesh*slots + entry*cells + stride*proxies
                or size != prefix + stride*actors or size >= 1 << 31 or size != path.stat().st_size):
            raise ValueError(f"Invalid SCPART header fields in {path}")
        directory = memoryview(f.read(prefix-64))
        if len(directory) != prefix-64 or zlib.crc32(directory, zlib.crc32(header[:48]+header[52:])) != crc:
            raise ValueError(f"Invalid SCPART directory in {path}")
        digest = hashlib.sha256(header)
        digest.update(directory)
        manifest = {}
        for slot, *data in struct.iter_unpack("<I6fI", directory[:mesh*slots]):
            bounds = tuple(data[:6])
            if (slot >= 256 or (manifest and slot <= next(reversed(manifest)))
                    or not all(abs(v) <= 100000 for v in bounds)
                    or min(bounds[3:]) < 0 or max(bounds[3:]) <= 0):
                raise ValueError(f"Invalid SCPART mesh slot {slot} in {path}")
            manifest[slot] = bounds, data[6]
        base = slots*mesh + cells*entry
        previous, cursor = None, 0
        for i in range(cells):
            start = slots*mesh + i*entry
            x, z, *bounds = struct.unpack_from("<ii6f", directory, start)
            offset, length, count, first, n, checksum, r0, r1 = struct.unpack_from("<8I", directory, start+32)
            if (previous is not None and (z, x) <= previous
                    or not all(abs(v) <= 2_000_000 for v in bounds)
                    or any(a > b for a, b in zip(bounds[:3], bounds[3:]))
                    or r0 or r1 or offset != f.tell() or length != count*stride
                    or not 1 <= count <= 4096 or not 1 <= n <= 256
                    or first != cursor or first+n > proxies or offset+length > size):
                raise ValueError(f"Invalid SCPART cell {i} range or bounds in {path}")
            previous, cursor = (z, x), first+n
            context = f"cell {i} of {path}"
            _check_actors(directory[base+first*stride:base+cursor*stride], count, True, mask, manifest, bounds, context, materials)
            payload = f.read(length)
            if len(payload) != length or zlib.crc32(payload) != checksum:
                raise ValueError(f"Invalid SCPART payload in {context}")
            _check_actors(payload, count, False, mask, manifest, bounds, context, materials)
            digest.update(payload)
        if f.tell() != size or cursor != proxies:
            raise ValueError(f"Unclaimed SCPART data in {path}")
    key = digest.hexdigest()
    info = dict(cells=cells, cell_size=pitch, actors=actors, proxies=proxies,
                slots=list(manifest), primitive_mask=mask, bytes=size, initial_bytes=prefix,
                sha256=key, filename=f"world-{key[:20]}.scpart")
    return info, manifest


def stage(entries, info, outputs, report=None):
    """Use a content-derived name so an old deployment can finish in-flight requests."""
    for directory in {p.resolve().parent for p in outputs}:
        for record in info:
            # Geometry and texture slot zero can coexist in one project.
            if record.get("kind") == "texture":
                source, kind = entries["texture"], "Texture"
            else:
                source = entries[record.get("slot")]
                kind = "Geometry" if "slot" in record else "Partition"
            target = directory / record["filename"]
            reserved = [*outputs, *([report] if report else [])]
            if any(target.resolve()==o.resolve() or
                   (target.exists() and o.exists() and target.samefile(o)) for o in reserved):
                raise ValueError(f"{kind} output collision at {target}")
            if target.exists():
                with target.open("rb") as f:
                    if hashlib.file_digest(f, "sha256").hexdigest() != record["sha256"]:
                        raise ValueError(f"{kind} output collision at {target}")
                continue
            directory.mkdir(exist_ok=True, parents=True)
            # A recook during packaging must not put different bytes under
            # an already published content-derived filename.
            with source.open("rb") as src:
                dest = target.open("xb")
                try:
                    digest = hashlib.sha256()
                    with dest:
                        while block := src.read(1024 * 1024):
                            digest.update(block)
                            dest.write(block)
                    if digest.hexdigest() != record["sha256"]:
                        raise ValueError(f"{kind} source changed during packaging at {source}")
                except BaseException:
                    target.unlink(missing_ok=True)
                    raise
