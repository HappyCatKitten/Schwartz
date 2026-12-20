"""Cook a static world one source model at a time. Never assemble the whole level in RAM."""

from collections import Counter
import gzip
import hashlib
from itertools import groupby
import math
import sqlite3
import struct
import zlib

import numpy as np
from scipy.spatial.transform import Rotation

from tools.surface_cook import World, box, camera, normalize, vertices
from .asset_maps import _byte, _linear, _srgb


def _mean(values):
    w = values.shape[0] // 2
    return values.reshape(w, 2, w, 2, -1).mean(axis=(1, 3))


def mip_chain(plane, normal):
    """Match the renderer's sRGB filtering and normal variance roughness correction."""
    while True:
        yield plane.tobytes()
        if len(plane) == 1:
            return
        if normal:
            pixels = plane.astype(np.float32) / 255
            xy = pixels[..., :2] * 2 - 1
            z = np.sqrt(np.maximum(1e-6, 1 - np.sum(xy * xy, axis=-1)))
            n = _mean(normalize(np.dstack((xy, z))))
            variance = np.maximum(0, 1 - np.sum(n * n, axis=-1))
            rough = (_mean(pixels[..., 2] ** 4)[..., 0] + variance * 0.5) ** 0.25
            plane = _byte(np.dstack((normalize(n)[..., :2] * 0.5 + 0.5, rough, _mean(pixels[..., 3]))))
        else:
            rgb = _srgb(_mean(_linear(plane[..., :3])))
            alpha = np.rint(_mean(plane[..., 3])).astype(np.uint8)
            plane = np.dstack((rgb, alpha))


def _level(verts, indices, view, additional=(), settings=None):
    world = World()
    world.settings[5] = 1.
    world.settings[7] = 0.00115
    world.settings[8] = 280.0
    world.settings[30] = .41
    world.settings[27] = 1.0
    world.settings[2:5] = [117, 24, 6.4]
    for key, value in (settings or {}).items():
        if not isinstance(key, int) or not 0 <= key < len(world.settings) or not math.isfinite(value):
            raise ValueError("Invalid city environment setting")
        world.settings[key] = value
    return b"".join((
        struct.pack("<8s3I40f6fII", b"SCWORLD\x01", 0, 0, 1 + len(additional), *world.settings, *view,
                    len(verts), indices.size),
        verts.astype("<f4", copy=False).tobytes(),
        indices.astype("<u4", copy=False).tobytes(),
        *(struct.pack("<II", len(v), ix.size) + v.tobytes() + ix.tobytes() for v, ix in additional),
    ))


def _indices(keys):
    return struct.pack(f"<{1+len(keys)}I", len(keys), *keys)


class Cook:
    def __init__(self, stream, scratch, *, size=128, pitch=96):
        if not 4 <= size <= 1024 or size & (size - 1) or not 1 <= pitch <= 8192:
            raise ValueError("Choose a power-of-two side from 4 to 1024 and cell size from 1 to 8192 metres")
        self.side = size
        self.pitch = pitch
        self.file = stream
        self.file.write(bytes(32))
        self.materials, self.layers, self.meshes = [], [], []
        self._surface, self._layer, self._model = {}, {}, {}
        self.prototypes, self.silhouettes = [], {}
        self.db = sqlite3.connect(scratch)
        self.db.executescript("""
            PRAGMA journal_mode=OFF;
            PRAGMA synchronous=OFF;
            PRAGMA cache_size=-4096;
            CREATE TABLE placements(x INTEGER,z INTEGER,model INTEGER,row BLOB);
            CREATE TABLE owners(id BLOB PRIMARY KEY, signature BLOB);
        """)
        self.totals = Counter()

    def close(self):
        self.db.close()

    def _page(self, data, level=4):
        compressed = gzip.compress(data, compresslevel=level, mtime=0)
        if len(compressed) > 24 << 20 or len(data) > 64 << 20:
            raise ValueError("A city page exceeds the reader limit. Split this export into smaller regions.")
        result = struct.pack("<QIII", self.file.tell(), len(compressed), len(data), zlib.crc32(data))
        self.file.write(compressed)
        return result

    def layer(self, planes):
        if len(planes) != 3 or any(a.shape != (self.side, self.side, 4)
                                   or a.dtype != np.uint8 for a in planes):
            raise ValueError("Expected three matching RGBA8 texture planes")
        key = hashlib.sha256()
        for plane in planes:
            key.update(np.ascontiguousarray(plane))
        digest = key.digest()
        if digest not in self._layer:
            data = b"".join(m for i, plane in enumerate(planes) for m in mip_chain(plane, i == 1))
            self._layer[digest] = len(self.layers)
            self.layers.append(self._page(data))
        return self._layer[digest]

    def material(self, data):
        if (len(data) != 12 or not np.isfinite(data).all() or np.max(np.abs(data)) > 1e6
                or int(data[3]) != data[3] or not -1 <= data[3] < len(self.layers)
                or int(data[8]) != data[8] or not 0 <= data[8] < 1024):
            raise ValueError("Invalid streamed material")
        key = struct.pack("<12f", *data)
        if key not in self._surface:
            self._surface[key] = len(self.materials)
            self.materials.append(data)
        return self._surface[key]

    def model(self, verts, triangles, materials):
        """Return one or more resource IDs, splitting before the staging limit."""
        verts = np.asarray(verts, "<f4")
        triangles = np.asarray(triangles, "<u4").reshape(-1, 3)
        if (not len(triangles) or verts.ndim != 2 or verts.shape[1] != 12
                or triangles.max() >= len(verts) or not np.isfinite(verts).all()
                or np.max(np.abs(verts[:, :3])) > 1e6 or not materials
                or any(not 0 <= m < len(self.materials) for m in materials)):
            raise ValueError("Invalid static geometry")
        result = []

        def page(faces):
            # Compact referenced vertices and local material indices. An Unreal
            # asset split into many glTF primitives can still share one GPU draw.
            used, ix = np.unique(faces.ravel(), return_inverse=True)
            data = verts[used]
            local, remap = np.unique(data[:, 11] - 32, return_inverse=True)
            if np.any(local % 1) or local.min() < 0 or local.max() >= len(materials):
                raise ValueError("Bad mesh material reference")
            refs = [materials[int(i)] for i in local]
            deps = {int(self.materials[m][3]) for m in refs} - {-1}
            if data.nbytes + faces.nbytes > 4 << 20 or len(refs) > 128 or len(deps) > self._layer_batch():
                if len(faces) == 1:
                    raise ValueError("A triangle cannot fit in one city page")
                split = len(faces) // 2
                page(faces[:split])
                page(faces[split:])
                return
            data[:, 11] = 32 + remap.reshape(-1)
            raw = _level(data, ix, [0., 0., 0., 0., 0., 60.])
            key = hashlib.sha256(raw + _indices(refs)).digest()
            if key not in self._model:
                self._model[key] = len(self.meshes)
                lo, hi = data[:, :3].min(axis=0), data[:, :3].max(axis=0)
                self.meshes.append((self._page(raw), refs, deps, lo, hi, len(faces), len(raw)))
            result.append(self._model[key])

        page(triangles)
        return result

    def _layer_batch(self):
        return min(32, (64 << 20) // (16 * self.side**2))

    def silhouette(self, verts, triangles):
        """Pin a small unit proxy. Use RGB style zero or a shared material style (32 + ID)."""
        v = np.asarray(verts, "<f4")
        ix = np.asarray(triangles, "<u4").reshape(-1, 3)
        if (len(self.prototypes) >= 15 or v.ndim != 2 or len(v) < 3 or v.shape[1] != 12
                or not ix.size or ix.max() >= len(v) or not np.isfinite(v).all()
                or np.max(abs(v[:, :3])) > 1 or np.max(abs(v[:, 8:11])) > 1e6):
            raise ValueError("Invalid skyline template or more than 15 additional templates")
        rgb = v[v[:, 11] == 0, 8:11]
        styles = set(np.unique(v[:, 11]))
        for prev, _ in self.prototypes:
            styles.update(np.unique(prev[:, 11]))
        styles.discard(0)
        if (np.any(rgb < 0) or np.any(rgb > 4) or len(styles) > 16
                or any(x % 1 or not 32 <= x < 32 + len(self.materials) for x in styles)):
            raise ValueError("Invalid skyline colours or materials")
        self.prototypes.append((v, ix))
        return len(self.prototypes)

    def use_silhouette(self, models, slot):
        if not 0 <= slot <= len(self.prototypes):
            raise ValueError("Unknown skyline template")
        for model in models:
            self.silhouettes[model] = slot

    def owner(self, identity, signature):
        """One stable component or ISM placement can intersect several export boxes."""
        previous = self.db.execute("SELECT signature FROM owners WHERE id=?", (identity,)).fetchone()
        if previous is not None:
            if previous[0] != signature:
                raise ValueError("Overlapping exports disagree about a component. Re-export the same map revision.")
            self.totals["overlap_removed"] += 1
            return False
        self.db.execute("INSERT INTO owners VALUES(?, ?)", (identity, signature))
        return True

    def place(self, models, position, quaternion=(0, 0, 0, 1), scale=(1, 1, 1), tint=1., ao=1.):
        p = np.asarray(position, float)
        q = np.asarray(quaternion, float)
        s = np.asarray(scale, float)
        if (p.shape != (3,) or q.shape != (4,) or s.shape != (3,)
                or not np.isfinite([*p, *q, *s, tint, ao]).all()
                or np.max(abs(p)) > 1e6 or abs(q @ q - 1) > 0.001
                or np.min(abs(s)) < 1e-5 or np.max(abs(s)) > 1e4
                or not 0 <= tint <= 4 or not 0 <= ao <= 1):
            raise ValueError("Invalid city instance transform")
        basis = Rotation.from_quat(q).as_matrix() * s
        row = struct.pack("<15f", 0, 0, 1e6, *p, *q, *s, tint, ao)
        for key in models:
            _, _, _, low, high, triangles, _ = self.meshes[key]
            center = p + basis @ ((low + high) / 2)
            half = np.abs(basis) @ ((high - low) / 2)
            bounds = struct.pack("<6f", *(center - half), *(center + half))
            self.db.execute("INSERT INTO placements VALUES(?,?,?,?)", (
                math.floor(center[0] / self.pitch), math.floor(center[2] / self.pitch), key, row + bounds
            ))
            self.totals["instances"] += 1
            self.totals["triangles"] += triangles

    def _groups(self):
        self.db.execute("CREATE INDEX coords ON placements(z,x,model)")
        rows = self.db.execute("SELECT z,x,model,row FROM placements ORDER BY z,x,model,rowid")
        for _, square in groupby(rows, lambda r: r[:2]):
            batch, keys, layers, size = [], set(), set(), 0
            for _, _, key, row in square:
                deps, cost = self.meshes[key][2], self.meshes[key][6]
                if (len(batch) == 4096 or (key not in keys and (
                    len(keys) >= 32 or len(layers | deps) > self._layer_batch()
                    or size + cost > 12 << 20 or len({m for k in keys | {key} for m in self.meshes[k][1]}) > 512
                ))):
                    yield batch, sorted(keys)
                    batch, keys, layers, size = [], set(), set(), 0
                if key not in keys:
                    keys.add(key)
                    size += cost
                    layers.update(deps)
                batch.append((key, row))
            if batch:
                yield batch, sorted(keys)

    def finish(self, view=None, *, settings=None):
        if not self.meshes or not self.totals["instances"]:
            raise ValueError("No visible static geometry to stream")
        if max(map(len, (self.materials, self.layers, self.meshes))) > 262144:
            raise ValueError("Too many city resources")
        low, high = np.full(3, np.inf), np.full(3, -np.inf)
        ranges = bytearray(b"".join(self.layers) + b"".join(m[0] for m in self.meshes))
        records = bytearray(b"".join(_indices(m[1]) for m in self.meshes))
        refs = sum(len(m[1]) for m in self.meshes)
        for batch, keys in self._groups():
            local = {k: i for i, k in enumerate(keys)}
            raw = bytearray()
            aabbs = []
            for key, row in batch:
                raw.extend(struct.pack("<f", local[key]) + row[:60])
                aabbs.append(struct.unpack_from("<6f", row, 60))
            boxes = np.array(aabbs)
            lo, hi = boxes[:, :3].min(axis=0), boxes[:, 3:].max(axis=0)
            low, high = np.minimum(low, lo), np.maximum(high, hi)
            # Favor building silhouettes and large flat surfaces over small props.
            dims = np.clip(boxes[:, 3:] - boxes[:, :3], 0.01, 10000.)
            scores = np.prod(np.sort(dims, axis=1)[:, 1:], axis=1)
            picks = np.argsort(-scores, kind="stable")[:12]
            ranges += self._page(raw)
            records += struct.pack("<6f", *lo, *hi) + _indices(keys) + struct.pack("<I", len(picks))
            for j in picks:
                centre = (boxes[j, :3] + boxes[j, 3:]) / 2
                shade = 0.68 + (batch[j][0] % 11) * 0.056
                slot = self.silhouettes.get(batch[j][0], 0)
                records += struct.pack("<8f", *centre, *dims[j], shade, slot)
            refs += len(keys)
            self.totals["proxies"] += len(picks)
            self.totals["cells"] += 1
            if (self.totals["cells"] > 131072 or self.totals["proxies"] > 1048576
                    or refs > 4000000 or max(abs(lo).max(), abs(hi).max()) > 1e6):
                raise ValueError("City directory exceeds limits. Split the source into regions.")
        if view is None:
            target = 0.5 * (low + high)
            offset = np.array([0.38, 0.42, 0.72]) * min(180, max(5, np.linalg.norm(high - low)))
            view = camera(target + offset, -offset, 60)
        proxy, faces = vertices(*box(np.zeros(3), np.full(3, 0.5)), 0)
        proxy[:, 8:12] = [.15, .20, .24, 0]
        base = _level(proxy, faces, view, self.prototypes, settings)
        if len(base) > 512 << 10:
            raise ValueError("Skyline templates exceed 512 KiB")
        directory = b"".join((
            struct.pack("<8s6I", b"SCDIR\0\0\1", self.side, len(self.layers), len(self.materials),
                        len(self.meshes), self.totals["cells"], len(base)),
            base, ranges, *(struct.pack("<12f", *row) for row in self.materials), records,
        ))
        directory_range = self._page(directory)
        total = self.file.tell()
        self.file.seek(0)
        self.file.write(b"SCCITY\0\1" + directory_range + bytes(4))
        self.file.seek(total)
        return dict(version=1, **self.totals, meshes=len(self.meshes), materials=len(self.materials),
                    texture_layers=len(self.layers), size=self.side, pitch=self.pitch,
                    bounds=[low.tolist(), high.tolist()], camera=list(map(float, view)), bytes=total,
                    bootstrap_bytes=32+struct.unpack_from("<I", directory_range, 8)[0],
                    directory_bytes=len(directory), skyline_meshes=1+len(self.prototypes))
