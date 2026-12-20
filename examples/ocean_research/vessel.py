#!/usr/bin/env python3
"""Build SABLE, an original 15 m coastal research vessel for Schwartz.

Run with Python, NumPy, SciPy and Pillow 10.1+. No source models or texture files
are needed. Hull stations, fittings, lettering and PBR maps are generated
here. Local +Z points toward the bow, Y is up, -X is starboard. Distances
are metres relative to the vessel pivot. The loaded waterline is Y=0.68.

Run `python3 vessel.py SABLE.glb` for two 1536 px map sets. Use `--size 1024`
for a smaller package. The outward-facing Bridge glazing primitive can be
assigned transmission by the player and has a tinted fallback here.
"""

import argparse
import io
import json
import math
import struct
from collections import defaultdict
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy.interpolate import PchipInterpolator
from scipy.ndimage import gaussian_filter

X, Y, Z = np.eye(3)
TAU = math.tau
SIDES = (-1, 1)
ORANGE = "Signal enamel"
W = "Porcelain white"
A = "Zinc primer"
N = "Midnight blue"
R = "Fender rubber"
S = "Brushed stainless"
T = "Weathered alloy"
D = "Dry graphite"
C = "Bronze"
B = "Marine blue"
G = "Solar glass"
PANE = "Bridge glazing"
H = "Hull paint"
F = "Deck fittings"
YELLOW = "Safety yellow"
RED = "Vermilion"
ROPE = "Manila line"
TEAL = "Instruments"
IVORY = (0.413, 0.515, 0.675, 0.848)
LACQUER = (0.713, 0.515, 0.975, 0.701)
NONSKID = (0.713, 0.724, 0.975, 0.847)

# Colours are specified in sRGB for the artist and converted to linear
# glTF base factors at export. Only two surfaces require texture layers.
PAINT = {
    H: ("ffffff", 1, 1),
    F: ("ffffff", 1, 1),
    ORANGE: ("e85920", 0.41, 0.15),
    W: ("e4e6df", 0.4, 0.12),
    A: ("a3b6b9", 0.57, 0.19),
    N: ("162d40", 0.44, 0.12),
    R: ("18232a", 0.68, 0.01),
    S: ("bbcbd0", 0.27, 0.73),
    T: ("748994", 0.44, 0.57),
    D: ("35424b", 0.49, 0.29),
    C: ("b97c42", 0.34, 0.54),
    B: ("20557b", 0.43, 0.22),
    G: ("19394b", 0.115, 0.43),
    PANE: ("255067", 0.13, 0.5),
    YELLOW: ("ffb32a", 0.44, 0.11),
    RED: ("dc3929", 0.42, 0.16),
    ROPE: ("c1b992", 0.72, 0.01),
    TEAL: ("178799", 0.41, 0.17),
}


def unit(a):
    a = np.asarray(a)
    return a / np.maximum(1e-10, np.linalg.norm(a, axis=-1, keepdims=True))


def frame(axis):
    """Right-handed plane with normal along axis."""
    n = unit(axis)
    u = unit(np.cross(Y if abs(n[1]) < 0.9 else Z, n))
    return u, np.cross(n, u)


def rectangle(a, b, chamfer):
    c = min(chamfer, a * 0.95, b * 0.95)
    return np.array(
        [
            [-a + c, -b],
            [a - c, -b],
            [a, -b + c],
            [a, b - c],
            [a - c, b],
            [-a + c, b],
            [-a, b - c],
            [-a, -b + c],
        ]
    )


def linear(rgb):
    x = np.frombuffer(bytes.fromhex(rgb), np.uint8) / 255
    return np.where(x < 0.04045, x / 12.92, ((x + 0.055) / 1.055) ** 2.4).tolist()


def glb(parts, maps):
    """Single glTF node and one indexed primitive per material."""
    raw, views, accessors, primitives = bytearray(), [], [], []
    materials, images, textures = [], [], []

    def data(blob, target=0):
        raw.extend(bytes(-len(raw) % 4))
        v = {"buffer": 0, "byteOffset": len(raw), "byteLength": len(blob)}
        if target:
            v["target"] = target
        raw.extend(blob)
        views.append(v)
        return len(views) - 1

    def attribute(a, kind, is_position=False):
        index = kind == "SCALAR"
        v = data(a.tobytes(), 34963 if index else 34962)
        attr = {"bufferView": v, "count": len(a), "type": kind, "componentType": 5126}
        if index:
            attr["componentType"] = 5123 if a.dtype.itemsize == 2 else 5125
        if is_position:
            attr.update(min=a.min(axis=0).tolist(), max=a.max(axis=0).tolist())
        accessors.append(attr)
        return len(accessors) - 1

    def texture(name, pixels):
        blob = io.BytesIO()
        Image.fromarray(pixels).save(blob, "PNG", compress_level=4)
        images.append({"name": name, "bufferView": data(blob.getvalue()), "mimeType": "image/png"})
        textures.append({"source": len(images) - 1})
        return {"index": len(textures) - 1}

    total = vertices = 0
    for name, records in parts.items():
        count, tri = 0, []
        for v, ix in records:
            tri.append(ix + count)
            count += len(v)
        v = np.concatenate([v for v, _ in records]).astype("<f4")
        ix = np.concatenate(tri).reshape(-1).astype("<u2" if count < 65535 else "<u4")
        if not np.isfinite(v).all() or ix.max() >= len(v) or len(ix) % 3:
            raise ValueError(f"Invalid surface {name}")
        pos = v[ix.reshape(-1, 3), :3]
        area = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
        if np.min(np.linalg.norm(area, axis=1)) < 1e-10 or not np.allclose(
            np.linalg.norm(v[:, 3:6], axis=1), 1.0, atol=1e-5
        ):
            raise ValueError(f"Degenerate geometry in {name}")
        normals = v[ix.reshape(-1, 3), 3:6].sum(axis=1)
        if np.any((area * normals).sum(axis=1) <= 0):
            raise ValueError(f"Mismatched triangle winding and shading normals in {name}")
        attrs = {"POSITION": attribute(v[:, :3], "VEC3", True), "NORMAL": attribute(v[:, 3:6], "VEC3")}
        if name in maps:
            attrs["TEXCOORD_0"] = attribute(v[:, 6:], "VEC2")
        primitives.append(
            {"attributes": attrs, "indices": attribute(ix, "SCALAR"), "material": len(materials)}
        )
        vertices += len(v)
        total += len(ix) // 3
        color, rough, metallic = PAINT[name]
        pbr = {
            "baseColorFactor": linear(color) + [1],
            "roughnessFactor": rough,
            "metallicFactor": metallic,
        }
        mat = {"name": name, "pbrMetallicRoughness": pbr}
        if name in maps:
            base, normal, orm, light = maps[name]
            pbr["baseColorTexture"] = texture(name + " colour", base)
            mat["normalTexture"] = texture(name + " normal", normal)
            mat["occlusionTexture"] = pbr["metallicRoughnessTexture"] = texture(name + " ORM", orm)
            if light is not None:
                mat["emissiveFactor"] = [1.0, 1.0, 1.0]
                mat["emissiveTexture"] = texture(name + " light", light)
                mat["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": 4.0}}
        materials.append(mat)
    raw.extend(bytes(-len(raw) % 4))
    doc = {
        "asset": {"version": "2.0", "generator": "Schwartz / SABLE"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "SABLE", "mesh": 0}],
        "meshes": [{"name": "RV 07", "primitives": primitives}],
        "materials": materials,
        "buffers": [{"byteLength": len(raw)}],
        "bufferViews": views,
        "accessors": accessors,
    }
    if images:
        doc.update(images=images, textures=textures)
    if any("extensions" in m for m in materials):
        doc["extensionsUsed"] = ["KHR_materials_emissive_strength"]
    text = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    text += b" " * (-len(text) % 4)
    head = struct.pack("<4sIII4s", b"glTF", 2, 28 + len(text) + len(raw), len(text), b"JSON")
    print(f"SABLE  {len(materials)} materials  {vertices:,} vertices  {total:,} triangles")
    return head + text + struct.pack("<I4s", len(raw), b"BIN\0") + raw


class Vessel:
    """Small lofting and fitting tools. Planar profiles use CCW alignment."""

    def __init__(self):
        self.parts = defaultdict(list)

    def mesh(self, m, p, ix, n=None, uv=None, facing=None):
        p = np.asarray(p, float).reshape(-1, 3)
        ix = np.asarray(ix, int).reshape(-1, 3)
        edges = p[ix[:, 1:]] - p[ix[:, :1]]
        area = np.cross(edges[:, 0], edges[:, 1])
        if facing is not None and np.dot(area.sum(axis=0), facing) < 0:
            ix = ix[:, ::-1]
            area = -area
        if n is None:
            n = np.zeros_like(p)
            for i in range(3):
                np.add.at(n, ix[:, i], area)
        n = unit(np.asarray(n).reshape(-1, 3))
        if isinstance(m, tuple):
            # Local box projection of the aged coating swatches. Opposite
            # faces share a pattern while bevels keep their own normals.
            x, y, a, b = m
            m = F
            t = (p - p.min(axis=0)) / np.maximum(np.ptp(p, axis=0), 1e-8)
            axis = np.abs(n).argmax(axis=1)
            u = np.where(axis == 0, t[:, 2], t[:, 0])
            v = np.where(axis == 1, t[:, 2], t[:, 1])
            uv = np.stack((x + (a - x) * u, b + (y - b) * v), axis=1)
        if uv is None:
            uv = np.zeros((len(p), 2))
        uv = np.broadcast_to(np.asarray(uv).reshape(-1, 2), (len(p), 2))
        self.parts[m].append((np.column_stack((p, n, uv)), ix))

    def face(self, m, p, facing=None, uv=None):
        self.mesh(m, p, [(0, i, i + 1) for i in range(1, len(p) - 1)], facing=facing, uv=uv)

    def grid(self, m, p, facing=None, uv=None, wrap=False, normal=None):
        p = np.asarray(p)
        r, c = p.shape[:2]
        a = np.arange((r - 1) * c).reshape(-1, c)
        b = np.roll(a, -1, axis=1)
        if not wrap:
            a, b = a[:, :-1], b[:, :-1]
        tri = np.stack((a, b, b + c, a, b + c, a + c), axis=-1)
        self.mesh(m, p, tri, normal, uv, facing)

    def loft(self, m, rings, closed=True, flat=True):
        """Join profile rings, ordered CCW looking back along the extrusion."""
        rings = np.asarray(rings)
        if flat:
            sides = np.stack(
                (rings[:-1], np.roll(rings[:-1], -1, axis=1), np.roll(rings[1:], -1, axis=1), rings[1:]),
                axis=2,
            )
            base = 4 * np.arange(sides.size // 12)[:, None]
            self.mesh(m, sides, base + [0, 1, 2, 0, 2, 3])
        else:
            self.grid(m, rings, wrap=True)
        if closed:
            self.face(m, rings[0, ::-1])
            self.face(m, rings[-1])

    def slab(self, m, center, size, corner=0.08, edge=0.018, u=X, w=Y):
        """Rectangular plate with clipped corners and bevelled lips."""
        center, w, u = np.asarray(center), unit(w), unit(u)
        v = np.cross(w, u)
        a, t, b = np.array(size) / 2
        e = min(edge, t * 0.85, a * 0.35, b * 0.35)
        sections = [(-t, e), (-t + e, 0), (t - e, 0), (t, e)] if e else [(-t, 0), (t, 0)]
        rings = []
        for h, z in sections:
            x, y = rectangle(a - z, b - z, max(0.0001, corner - z * 0.45)).T
            rings.append(center + w * h + np.outer(x, u) + np.outer(y, v))
        self.loft(m, rings)

    def box(self, m, center, size, u=X, w=Y):
        u, w = unit(u), unit(w)
        a, t, b = np.array(size) / 2
        v = np.cross(w, u)
        p = np.asarray(center) + np.outer([-a, a, a, -a], u) + np.outer([-b, -b, b, b], v)
        self.loft(m, [p - t * w, p + t * w])

    def beam(self, m, start, end, width, depth=None, up=None):
        a, b = np.asarray(start), np.asarray(end)
        t = unit(b - a)
        u = frame(t)[0] if up is None else unit(np.cross(t, up))
        self.box(m, (a + b) / 2, [width, np.linalg.norm(b - a), depth or width], u, t)

    def rod(self, m, start, end, radius, sides=10, cap=True, end_radius=None):
        a, b = np.asarray(start), np.asarray(end)
        t = unit(b - a)
        u, v = frame(t)
        ang = TAU * np.arange(sides) / sides
        n = np.outer(np.cos(ang), u) + np.outer(np.sin(ang), v)
        r = radius if end_radius is None else end_radius
        p = np.array([a + n * radius, b + n * r])
        self.grid(m, p, wrap=True, normal=np.tile(n + t * (radius - r) / np.linalg.norm(b - a), (2, 1)))
        if cap:
            self.face(m, p[0, ::-1])
            self.face(m, p[1])

    def tube(self, m, path, radius, sides=8, closed=False):
        """Sweep tubing along a 3D path, including gently falling cables."""
        p = np.asarray(path)
        d = unit(np.diff(p, axis=0))
        if closed:
            d = unit(np.vstack([d, unit(p[0] - p[-1])]))
            d = unit(d + np.roll(d, 1, axis=0))
        else:
            d = unit(np.vstack((d[0], d[1:] + d[:-1], d[-1])))
        u = frame(d[0])[0]
        rings = []
        previous = d[0]
        for t in d:
            # Parallel transport about the bend keeps a binder perpendicular
            # even when the path makes an exact quarter turn.
            denom = 1 + np.dot(previous, t)
            u = unit(u - (previous + t) * (np.dot(u, t) / denom)) if denom > 1.0e-6 else frame(t)[0]
            previous = t
            rings.append(u)
        ang = TAU * np.arange(sides) / sides
        u = np.asarray(rings)
        n = (
            u[:, None] * np.cos(ang)[None, :, None]
            + np.cross(d, u)[:, None] * np.sin(ang)[None, :, None]
        )
        q = p[:, None] + n * radius
        if closed:
            q = np.concatenate([q, q[:1]])
            n = np.concatenate([n, n[:1]])
        self.grid(m, q, wrap=True, normal=n)

    def hoop(self, m, center, axis, radius, thickness, sides=24, detail=6):
        a = TAU * np.arange(sides) / sides
        u, v = frame(axis)
        p = np.asarray(center) + radius * (np.outer(np.cos(a), u) + np.outer(np.sin(a), v))
        self.tube(m, p, thickness, detail, True)

    def ellipsoid(self, m, center, radii, sides=18, rows=9):
        a, b = np.meshgrid(TAU * np.arange(sides) / sides, np.linspace(-1.54, 1.54, rows + 1))
        r = np.stack((np.cos(a) * np.cos(b), np.sin(b), -np.sin(a) * np.cos(b)), axis=-1)
        p = np.asarray(center) + r * np.asarray(radii)
        self.grid(m, p, wrap=True, normal=r / np.asarray(radii))
        self.face(m, p[0, ::-1])
        self.face(m, p[-1])

    def panel(self, m, center, width, height, normal, uv, u=None, corner=0.0):
        """Apply one atlas region to a plane. Coordinates refer to its edges."""
        u = unit(np.cross(Y, normal)) if u is None else unit(u)
        v = unit(np.cross(normal, u))
        if corner:
            dx, dy = rectangle(width / 2, height / 2, corner).T
        else:
            dx = np.array([-0.5, 0.5, 0.5, -0.5]) * width
            dy = np.array([-0.5, -0.5, 0.5, 0.5]) * height
        p = np.asarray(center) + np.outer(dx, u) + np.outer(dy, v)
        x, y, a, b = uv
        self.face(
            m,
            p,
            normal,
            np.stack([x + (a - x) * (0.5 + dx / width), b + (y - b) * (0.5 + dy / height)], axis=1),
        )

    def lens(self, center, axis, radius, length, color):
        """Cylinder with UVs over a small, shared luminous swatch."""
        i = len(self.parts[F])
        self.rod(
            F,
            np.asarray(center) - axis * (length / 2),
            np.asarray(center) + axis * (length / 2),
            radius,
            14,
        )
        for v, _ in self.parts[F][i:]:
            v[:, 6:] = [0.47 + 0.12 * color, 0.93]


# The sheer rises to protect the foredeck. The forefoot falls aft of the
# stem and the aft section opens to a broad, working transom.
STATIONS = np.array([-6.84, -6.69, -6.22, -4.0, -0.8, 1.3, 3.8, 5.2, 6.65, 7.55, 7.94])
BEAM = PchipInterpolator(STATIONS, [2.10, 2.25, 2.39, 2.51, 2.56, 2.55, 2.38, 2.03, 1.28, 0.45, 0.05])
SHEER = PchipInterpolator(STATIONS, [2.04, 2.04, 2.04, 2.06, 2.15, 2.30, 2.55, 2.76, 2.94, 3.03, 3.08])
DECK = 1.68
PORTLIGHTS = [(0.413, 0.302, 0.675, 0.487), (0.713, 0.302, 0.975, 0.487)]
WARM = (0.908, 0.884, 0.973, 0.973)
AMBER = (0.728, 0.231, 0.779, 0.269)


def hull_uv(u, y, row):
    return np.stack((0.5 + u / 15.4, 0.25 * row + (3.3 - y) / 15.4), axis=-1)


def hull(b):
    z = np.unique(np.r_[STATIONS, np.linspace(STATIONS[0], STATIONS[-1], 45)])
    w, top = BEAM(z), SHEER(z)
    rake = np.maximum((z - 3.0) / 5, 0) ** 3
    stern = np.maximum((-z - 4.0) / 3.0, 0) ** 2
    # Section parameters: height, fraction of top beam, forefoot pullback.
    shape = [
        (-0.405 + stern * 0.52, 0.012, 1.62),
        (-0.28 + stern * 0.51, 0.43, 1.54),
        (0.08 + stern * 0.33, 0.79, 1.27),
        (0.40 + stern * 0.15, 0.929, 1.08),
        (0.61, 0.954, 0.96),
        (1.24, 0.975, 0.67),
        (1.80, 0.991, 0.39),
        (top, 1.0, 0.0),
    ]
    for s in SIDES:
        side = np.asarray(
            [
                np.stack(
                    (s * w * f, np.broadcast_to(y, z.shape), z - r * rake + 0.26 * r * stern), axis=-1
                )
                for y, f, r in shape
            ]
        )
        uv = hull_uv(np.broadcast_to(-s * (z - 0.55), side.shape[:2]), side[:, :, 1], 0 if s == 1 else 1)
        for i, j in [(0, 3), (3, 7)]:
            b.grid(H, side[i : j + 1], s * X, uv[i : j + 1])
        if s == 1:
            # Close the transom and the raked stem on the centre plane.
            for k, axis in [(0, -Z), (-1, Z)]:
                p = side[:, k]
                r = np.stack((p, p * [-1, 1, 1]), axis=1)
                b.grid(H, r, axis, hull_uv(-r[:, :, 0], r[:, :, 1], 2))
            b.grid(N, [side[0], side[0] * [-1, 1, 1]], -Y)

        gunwale = side[-1]
        inside = gunwale.copy()
        inside[:, 0] = s * np.maximum(w - 0.115, 0.012)
        # Project the inner wall down the raked shell. Taking the upper
        # beam at low elevations would expose the lining through the bow.
        walk = side[5] + (side[6] - side[5]) * ((DECK - 1.24) / (0.56))
        ledge = walk.copy()
        ledge[:, 0] = s * np.maximum(abs(walk[:, 0]) - 0.115, 0.012)
        ledge[:, 1] = DECK - 0.007
        b.grid(A, [inside, ledge], -s * X)
        b.grid(W, [inside, gunwale], Y)
        for dy, offset, radius, m in [
            (0.05, 0.024, 0.044, N),
            (0.116, 0.018, 0.036, N),
            (0.23, 0.043, 0.082, R),
            (0.244, 0.109, 0.016, T),
        ]:
            p = gunwale.copy()
            p[:, 0] += s * offset
            p[:, 1] -= dy
            p[:, 2] -= rake * dy * 0.34
            b.tube(m, p, radius)
        b.tube(W, inside + [0, 0.02, 0], 0.028, 6)
        for a in [-5.48, -4.61, -2.87, -1.81, -0.25, 1.06, 2.07, 3.68]:
            n = unit(s * X - float(BEAM.derivative()(a)) * Z)
            p = np.array([s * (BEAM(a) - 0.011), SHEER(a) - 0.45, a])
            b.slab(T, p, [0.442, 0.035, 0.114], 0.046, 0, u=np.cross(Y, n), w=n)
            b.slab(R, p + n * 0.018, [0.387, 0.018, 0.083], 0.03, 0, u=np.cross(Y, n), w=n)
            for h in SIDES:
                pt = p + h * np.cross(Y, n) * 0.202
                b.rod(D, pt, pt + n * 0.026, 0.012, 6)
        # Welded deck ribs and capped gunwale bases.
        for a in np.linspace(-6.48, 7.22, 17):
            start = [np.interp(a, z, ledge[:, 0]) - 0.025 * s, DECK, np.interp(a, z, ledge[:, 2])]
            end = [s * (BEAM(a) - 0.145), SHEER(a) - 0.012, a]
            b.beam(W, start, end, 0.085, 0.064, Z)
        for a in [-6.15, -3.3, -0.48, 2.55, 5.54]:
            p = np.array([s * (BEAM(a) - 0.24), SHEER(a) - 0.05, a])
            b.slab(T, p, [0.34, 0.10, 0.55], 0.04, 0)
            for k in SIDES:
                c = p + k * Z * 0.135
                b.rod(D, c, c + Y * 0.23, 0.066)
                b.rod(T, c + Y * 0.20, c + Y * 0.246, 0.087)
        # Guardrails with doubled lower wire and a radiused top tube.
        stations = np.r_[np.linspace(-6.49, -2.45, 5), np.linspace(-1.5, 6.98, 10), 7.52, 7.81]
        q = np.stack((s * (BEAM(stations) - 0.084), SHEER(stations), stations), axis=-1)
        height = 0.63 - 0.25 * np.clip((stations - 2) / 4, 0, 1)
        for c, h in zip(q, height):
            b.rod(S, c, c + Y * h, 0.023, 7, False)
            b.rod(T, c, c + Y * 0.08, 0.044, 8)
        for j, r in [(0.36, 0.011), (0.66, 0.011), (1, 0.024)]:
            b.tube(S, q + np.outer(height * j, Y), r, 6)
        if s == 1:
            d = walk.copy()
            d[:, 0] = np.maximum(d[:, 0] - 0.028, 0.026)
            p = np.stack([d, d * [-1, 1, 1]])
            b.grid(F, p, Y, np.stack((0.2 - p[:, :, 0] / 15.4, 0.51 - p[:, :, 2] / 15.7), axis=-1))
            for k, axis in [(0, Z), (-1, -Z)]:
                lip = np.stack([inside[k], ledge[k]]) + axis * 0.018
                b.grid(W, [lip, lip * [-1, 1, 1]], axis)

    b.box(W, [0, SHEER(z[0]) - 0.025, z[0] + 0.068], [4.15, 0.048, 0.12])
    for h, z0, radius, m in [
        (1.985, -6.85, 0.055, N),
        (1.816, -6.865, 0.086, R),
        (1.817, -6.946, 0.012, T),
    ]:
        b.rod(m, [-2.15, h, z0], [2.15, h, z0], radius)
    b.rod(N, [0, 2.83, 7.88], [0, 3.07, 7.94], 0.09, 12)
    b.rod(T, [0, 0.64, 6.99], [0, 2.76, 7.83], 0.04, 12)


def cabin(b):
    # Lower house and raised storm bridge. The front windscreens slope
    # outward to throw spray and avoid reflecting the illuminated console.
    b.slab(N, [0, 1.745, 0.95], [3.77, 0.16, 5.45], 0.47)
    b.slab(IVORY, [0, 2.604, 0.95], [3.59, 1.67, 5.27], 0.43, 0.045)
    b.slab(B, [0, 3.035, 0.95], [3.60, 0.14, 5.28], 0.43, 0)
    b.slab(N, [0, 3.345, 0.95], [3.67, 0.20, 5.37], 0.44)
    b.slab(T, [0, 3.444, 0.95], [3.74, 0.052, 5.44], 0.44, 0.008)

    def shape(y):
        t = (y - 3.45) / 1.30
        x, z = rectangle(1.805 + 0.138 * t, 2.59 + 0.19 * t, 0.54).T
        return np.stack((x, np.full(8, y), 0.95 - z), axis=-1)

    lo, hi = shape(3.43), shape(4.79)
    b.face(D, lo, Y)
    b.face(D, hi, -Y)

    def bounds(i, j, k, count, edge, normal):
        def window(a, h, offset):
            p = lo + (hi - lo) * h
            p0 = p[i] + (p[j] - p[i]) * k / count + a * edge
            p1 = p[i] + (p[j] - p[i]) * (k + 1) / count - a * edge
            return np.stack((p0, p1)) + offset * normal

        def rim(a, h, d):
            return np.vstack([window(a, h, d), window(a, 1.0 - h, d)[::-1]])

        return window, rim

    for i in range(8):
        j = (i + 1) % 8
        edge = unit(lo[j] - lo[i])
        normal = unit(np.cross(edge, hi[i] - lo[i]))
        length = np.linalg.norm(lo[j] - lo[i])
        count = 4 if length > 3 else 3 if length > 2 else 1
        for k in range(count):
            window, rim = bounds(i, j, k, count, edge, normal)
            # Recessed glazing surrounded by polished gasket lips.
            outer = rim(0.025, 0.038, 0.016)
            inner = rim(0.057, 0.064, 0.03)
            pane = rim(0.076, 0.085, 0.033)
            b.loft(N, [rim(0, 0, 0), outer], False)
            b.loft(T, [outer, inner], False)
            b.loft(R, [inner, pane], False)
            b.loft(D, [pane, pane - normal * 0.102], False)
            b.loft(N, [pane - normal * 0.102, rim(0.007, 0.005, -0.05)], False)
            b.face(PANE, pane - 0.012 * normal, normal)
            if count > 1:
                b.rod(W, outer[0], outer[3], 0.023, 8)
            if normal[2] > 0.8:
                center = window(0, 0.15, 0.062).mean(axis=0)
                hub = center - edge * 0.24
                wiper = window(0, 0.64, 0.084).mean(axis=0)
                b.rod(D, hub, wiper, 0.019, 7)
                b.rod(S, hub + edge * 0.043, wiper + edge * 0.043, 0.009, 6)
                b.rod(R, wiper - edge * 0.288 + Y * 0.018, wiper + edge * 0.27 - Y * 0.018, 0.021, 7)
                b.rod(T, hub, hub + normal * 0.026, 0.052)
            # Narrow blue sun blind and protected upper cable run.
            b.rod(N, pane[2] - normal * 0.09, pane[3] - normal * 0.09, 0.039, 8, False)
            if count > 1 and k % 2 == 0:
                p = (pane[2] + pane[3]) * 0.5 - normal * 0.172 - Y * 0.051
                b.box(N, p, [0.482, 0.071, 0.089], edge, Y)
                b.panel(F, p + normal * 0.058, 0.399, 0.034, normal, AMBER, u=edge)
    b.slab(N, [0, 4.78, 0.95], [4.19, 0.13, 5.91], 0.59)
    b.slab(IVORY, [0, 4.91, 0.95], [4.26, 0.205, 6.02], 0.58, 0.036)
    b.slab(ORANGE, [0, 4.98, 0.95], [4.27, 0.048, 6.03], 0.58, 0.008)
    b.slab(A, [0, 5.035, 0.95], [4.05, 0.076, 5.81], 0.59, 0.024)
    b.slab(IVORY, [0, 5.105, 0.95], [3.81, 0.115, 5.51], 0.52, 0.04)
    for s in SIDES:
        # Bank of cabin portlights with deep powder-coated coamings.
        for index, z in enumerate([1.04, 1.96, 2.88]):
            p = np.array([s * 1.79, 2.65, z])
            for m, dx, a, h in [
                (T, 0.018, 0.79, 0.53),
                (R, 0.034, 0.738, 0.485),
                (G, 0.044, 0.664, 0.414),
            ]:
                b.slab(m, p + s * X * dx, [a, 0.028, h], 0.092, 0.007, u=Z, w=s * X)
            b.panel(F, p + s * X * 0.061, 0.631, 0.388, s * X, PORTLIGHTS[index % 2], corner=0.09)
        door(b, np.array([s * 1.805, 2.59, -0.58]), s * X)
        for z in [-1.12, -0.056]:
            b.rod(S, [s * 1.87, 2.15, z], [s * 1.87, 3.28, z], 0.024, 8)
            for y in [2.16, 3.26]:
                b.rod(T, [s * 1.765, y, z], [s * 1.87, y, z], 0.03, 8)
        for y in [1.748, 1.856]:
            b.box(D, [s * 2.00, y, -0.55], [0.51, 0.045, 0.94])
        for z in [-1.08, -0.05, 1.0, 2.0, 3.0]:
            b.rod(T, [s * 1.79, 1.86, z], [s * 1.824, 1.86, z], 0.023, 6)
        # Forward and aft gangway lamps, cast mounts and weather shields.
        for z in [0.41, 2.54]:
            p = np.array([s * 1.863, 3.32, z])
            b.slab(N, p, [0.366, 0.13, 0.142], 0.031, 0.008, u=Z, w=X)
            b.panel(F, p + s * X * 0.067, 0.281, 0.073, s * X, WARM, corner=0.013)
            b.box(T, p + Y * 0.077 + X * s * 0.022, [0.169, 0.026, 0.356])
    p = np.array([-0.422, 3.32, -1.778])
    b.slab(N, p, [0.366, 0.13, 0.142], 0.031, 0.008, u=X, w=Z)
    b.panel(F, p - Z * 0.067, 0.281, 0.073, -Z, WARM, corner=0.013)
    b.box(T, p + Y * 0.077 - Z * 0.022, [0.356, 0.026, 0.169])
    for s in SIDES:
        # Roof grab rail.
        pts = [[s * 1.83, 5.26, z] for z in [-1.2, -0.18, 0.86, 1.90, 3.10]]
        for p in pts:
            b.rod(S, np.asarray(p) - Y * 0.18, p, 0.019, 7, False)
        b.tube(S, pts, 0.02, 7)
    door(b, np.array([-0.45, 2.59, -1.703]), -Z)
    for index, x in enumerate([-0.84, 0, 0.84]):
        b.slab(N, [x, 2.61, 3.59], [0.64, 0.08, 0.54], 0.112, 0.014, u=X, w=Z)
        b.slab(G, [x, 2.63, 3.64], [0.55, 0.026, 0.434], 0.089, 0.007, u=X, w=Z)
        b.panel(F, [x, 2.63, 3.656], 0.513, 0.395, Z, PORTLIGHTS[index % 2], corner=0.086)


def bridge(b):
    # Survey console, instrument stacks and a pair of shock-mount seats.
    b.slab(D, [0, 3.54, 2.936], [2.98, 0.191, 0.762], 0.16, 0.038)
    b.slab(N, [0, 3.632, 2.936], [3.02, 0.108, 0.83], 0.16)
    b.rod(S, [-1.27, 3.694, 2.562], [1.27, 3.694, 2.562], 0.018)
    screens = [(0.413, 0.021, 0.675, 0.195), (0.713, 0.021, 0.975, 0.195)]

    def monitor(p, n, w, k):
        h = w * 0.72
        u = unit(np.cross(Y, n))
        b.slab(R, p, [w, 0.104, h], 0.034, 0.009, u=u, w=n)
        b.panel(F, p + n * 0.053, w * 0.892, h * 0.812, n, screens[k], u)
        for i in range(3):
            q = p + u * ((0.35 - i * 0.059) * w) - Y * h * 0.458 + n * 0.055
            b.rod(T, q, q + n * 0.012, 0.008, 6)

    for k in range(4):
        x = (k - 1.5) * 0.696
        p = np.array([x, 3.91, 2.947 - abs(x) * 0.104])
        n = unit(np.array([-x * 0.14, 0.12, -1]))
        b.rod(T, p - Y * 0.36, p, 0.045, 10)
        monitor(p, n, 0.641, k % 2)
        b.box(T, p - Y * 0.217 - Z * 0.25, [0.386, 0.025, 0.165])
    # Smaller wing displays, chart table and radio consoles aft.
    for s in SIDES:
        c = np.array([s * 1.396, 3.562, 1.975])
        b.slab(D, c, [0.42, 0.307, 1.352], 0.07, 0.023)
        b.slab(N, c + Y * 0.151, [0.462, 0.061, 1.398], 0.077)
        n = unit(-s * X + Y * 0.148 - Z * 0.37)
        monitor(c + Y * 0.345 + Z * 0.09, n, 0.458, 1 if s == 1 else 0)
        b.box(B, c + Y * 0.193 - Z * 0.412, [0.298, 0.062, 0.36])
        # Upholstery shells with contrasting seams, grab bar and headrest.
        p = np.array([s * 0.642, 3.808, 1.653])
        b.slab(N, p, [0.561, 0.117, 0.629], 0.099, 0.028, u=X, w=Z)
        b.slab(B, p + Z * 0.051, [0.493, 0.114, 0.575], 0.094, 0.035, u=X, w=Z)
        b.slab(D, p + Y * 0.341, [0.412, 0.124, 0.193], 0.06, 0.029, u=X, w=Z)
        b.box(T, p - Y * 0.196 - Z * 0.064, [0.412, 0.029, 0.017])
        for i in SIDES:
            b.rod(T, p + X * i * 0.151 + Y * 0.201, p + X * i * 0.151 + Y * 0.389, 0.019, 7)
            b.slab(D, p + X * i * 0.31 - Y * 0.186 + Z * 0.211, [0.105, 0.069, 0.468], 0.036)
        b.tube(
            S,
            [
                p - X * 0.173 + Y * 0.083 - Z * 0.06,
                p - X * 0.173 + Y * 0.166 - Z * 0.166,
                p + X * 0.173 + Y * 0.166 - Z * 0.166,
                p + X * 0.173 + Y * 0.083 - Z * 0.06,
            ],
            0.018,
            6,
        )
        c = np.array([s * 1.0, 3.579, -0.886])
        b.slab(N, c, [1.007, 0.285, 0.733], 0.098)
        b.slab(C, c + Y * 0.146, [1.024, 0.048, 0.743], 0.102, 0.008)
        if s == 1:
            monitor(c + Y * 0.334, unit(Z + Y * 0.13), 0.445, 1)
            b.box(T, c + Y * 0.221 - X * 0.376, [0.19, 0.105, 0.27])
        else:
            for i in range(3):
                b.box(D, c + Y * (0.242 + i * 0.11), [0.47, 0.098, 0.424])
                b.panel(
                    F,
                    c + Y * (0.242 + i * 0.11) + Z * 0.213,
                    0.433,
                    0.08,
                    Z,
                    (0.414, 0.219, 0.677, 0.27),
                )
        for z in [-0.477, 1.036]:
            # Internal stanchions with amber safety handles.
            pole = np.array([s * 1.627, 3.44, z])
            b.rod(A, pole, pole + Y * 1.31, 0.048, 10)
            b.tube(
                YELLOW,
                [
                    pole + Y * 0.239,
                    pole + Y * 0.28 - X * s * 0.104,
                    pole + Y * 0.663 - X * s * 0.104,
                    pole + Y * 0.708,
                ],
                0.018,
                7,
            )
    # Rudder wheel and twin throttle levers.
    p = np.array([-0.65, 3.733, 2.486])
    n = unit(Y * 0.371 - Z)
    b.hoop(R, p, n, 0.204, 0.023, 24, 7)
    u, v = frame(n)
    for i in range(5):
        a = TAU * i / 5
        b.rod(S, p, p + 0.199 * (u * math.cos(a) + v * math.sin(a)), 0.015, 7, False)
    b.rod(T, p - 0.14 * n, p + 0.031 * n, 0.051)
    for i in range(2):
        c = np.array([0.032 + 0.072 * i, 3.656, 2.61])
        b.rod(T, c, c + Y * 0.157 - Z * 0.04, 0.013, 6)
        b.ellipsoid(RED, c + Y * 0.157 - Z * 0.04, [0.031, 0.031, 0.048], 10, 5)

    # Recessed overhead electronics and flush downlights.
    b.slab(A, [0, 4.701, 0.95], [3.468, 0.081, 5.14], 0.51)
    for z in [-0.3, 2.25]:
        b.slab(D, [0, 4.663, z], [1.063, 0.107, 0.316], 0.045, 0.013)
        b.panel(F, [0, 4.605, z], 0.935, 0.225, -Y, (0.908, 0.884, 0.973, 0.973), u=X)
        for s in SIDES:
            b.box(T, [s * 1.19, 4.614, z], [0.049, 0.101, 0.69])
    for s in SIDES:
        # Chain of shaded ceiling instruments, angled toward the crew.
        for i in range(3):
            p = np.array([s * (0.22 + i * 0.382), 4.581, 3.172])
            b.slab(D, p, [0.365, 0.264, 0.207], 0.026)
            b.panel(F, p - Z * 0.104, 0.309, 0.134, -Z, (0.414, 0.219, 0.677, 0.27))
        for i in range(2):
            c = np.array([s * (0.76 + 0.438 * i), 4.585, -1.272])
            b.slab(N, c, [0.37, 0.218, 0.314], 0.025)
            b.panel(F, c + Z * 0.16, 0.309, 0.126, Z, (0.414, 0.219, 0.677, 0.27))
    b.box(D, [0, 4.712, 3.707], [0.924, 0.156, 0.232])
    b.panel(F, [0, 4.628, 3.707], 0.754, 0.163, -Y, (0.908, 0.884, 0.973, 0.973), u=X)
    b.box(D, [0, 4.414, -6.343], [0.719, 0.095, 0.191])
    b.panel(F, [0, 4.363, -6.343], 0.62, 0.133, -Y, (0.908, 0.884, 0.973, 0.973), u=X)


def door(b, p, n):
    u = np.cross(Y, n)
    for m, d, width, h, e in [
        (D, 0.006, 0.914, 1.666, 0.126),
        (A, 0.031, 0.866, 1.63, 0.118),
        (W, 0.055, 0.809, 1.56, 0.108),
    ]:
        b.slab(m, p + n * d, [width, 0.046, h], e, 0.008, u=u, w=n)
    for m, d, width, h in [(T, 0.077, 0.584, 0.575), (N, 0.087, 0.532, 0.523), (G, 0.096, 0.462, 0.454)]:
        b.slab(m, p + n * d + Y * 0.372, [width, 0.032, h], 0.075, 0.008, u=u, w=n)
    b.panel(F, p + n * 0.115 + Y * 0.372, 0.436, 0.421, n, PORTLIGHTS[1], corner=0.072)
    c = p + n * 0.113 + u * 0.318 - Y * 0.138
    b.rod(S, c, c + n * 0.06, 0.047)
    b.rod(D, c + n * 0.074, c + n * 0.074 - u * 0.20, 0.025, 7)
    for y in [-0.57, 0, 0.57]:
        c = p + n * 0.086 - u * 0.39 + Y * y
        b.rod(T, c - Y * 0.082, c + Y * 0.082, 0.026, 7)
    for y in [-0.362, -0.408, -0.454, -0.5]:
        b.box(A, p + n * 0.088 + Y * y, [0.45, 0.038, 0.019], u, n)
    b.panel(F, p + n * 0.084 + Y * 0.027, 0.279, 0.087, n, (0.82, 0.219, 0.965, 0.274))


def mast(b):
    def pole(p, segments):
        for m, start, stop, r, r2 in segments:
            b.rod(m, p + Y * start, p + Y * stop, r, 12, True, r2)

    # Central welded trapezoid and forward radar platform.
    b.slab(N, [0, 5.19, 0.25], [1.23, 0.135, 1.08], 0.14)
    b.slab(W, [0, 5.29, 0.25], [1.00, 0.126, 0.89], 0.16)
    for s in SIDES:
        bottom = [s * 0.39, 5.32, 0.48]
        b.beam(W, bottom, [s * 0.11, 7.40, -0.18], 0.172, 0.22, X)
        b.beam(W, [s * 0.39, 5.28, -0.12], [s * 0.14, 7.33, -0.18], 0.126, 0.165, X)
        b.rod(S, [s * 0.18, 6.99, -0.04], [s * 1.775, 5.19, 1.05], 0.011, 7, False)
        b.rod(S, [s * 0.145, 7.26, -0.14], [s * 1.52, 5.16, -1.37], 0.011, 7, False)
    for y, z, width in [
        (5.50, 0.12, 0.87),
        (6.06, 0.02, 0.72),
        (6.61, -0.04, 0.59),
        (6.98, -0.10, 0.50),
        (7.32, -0.17, 0.41),
    ]:
        b.box(W, [0, y, z], [width, 0.1, 0.132])
    b.slab(W, [0, 6.105, 0.69], [1.45, 0.125, 1.32], 0.18)
    b.rod(D, [0, 6.12, 0.87], [0, 6.31, 0.87], 0.27, 20)
    b.rod(A, [0, 6.24, 0.87], [0, 6.47, 0.87], 0.205, 20)
    b.slab(W, [0, 6.51, 0.87], [2.46, 0.18, 0.28], 0.059)
    b.box(N, [0, 6.54, 1.009], [0.57, 0.063, 0.024])
    for s in SIDES:
        b.box(ORANGE, [s * 1.084, 6.51, 0.87], [0.096, 0.18, 0.285])
        b.rod(T, [s * 0.2, 5.36, 0.4], [s * 0.43, 6.03, 1.04], 0.045)
    # Separate instrument and lightning tiers, offset whip antennas.
    b.box(N, [0, 7.32, -0.16], [2.30, 0.126, 0.18])
    b.box(ORANGE, [0, 7.4, -0.16], [2.33, 0.047, 0.18])
    for s in SIDES:
        b.rod(T, [0.14 * s, 6.88, -0.11], [0.93 * s, 7.30, -0.16], 0.029)
        b.rod(S, [s * 1.06, 7.31, -0.16], [s * 1.06, 7.71, -0.16], 0.026)
        b.rod(D, [s * 1.06, 7.58, -0.16], [s * 1.06, 7.74, -0.16], 0.064)
    b.ellipsoid(W, [1.06, 7.76, -0.16], [0.125, 0.079, 0.125], 14, 6)
    for k in range(3):
        t = k * TAU / 3
        p = np.array([-1.06, 7.85, -0.16])
        q = p + np.array([0.213 * math.cos(t), 0, 0.213 * math.sin(t)])
        b.rod(S, p, q, 0.015, 7, False)
        b.ellipsoid(D, q, [0.069] * 3, 10, 5)

    pole(
        np.array([0, 7.36, -0.16]),
        [
            (W, 0, 0.92, 0.097, 0.055),
            (N, 0.09, 0.19, 0.103, 0.103),
            (T, 0.86, 1.05, 0.08, 0.08),
            (D, 1.03, 1.23, 0.07, 0.07),
            (S, 1.20, 2.1, 0.015, 0.007),
        ],
    )
    b.lens([0, 8.48, -0.16], Y, 0.081, 0.099, 0)
    for s in SIDES:
        p = np.array([s * 1.42, 5.162, -0.91])
        pole(
            p,
            [
                (A, -0.02, 0.16, 0.132, 0.095),
                (S, 0.12, 0.53, 0.046, 0.039),
                (R, 0.46, 0.88, 0.056, 0.046),
                (W, 0.84, 3.54 - (0.6 if s == 1 else 0), 0.026, 0.009),
            ],
        )
        b.slab(N, [s * 1.92, 5.09, 2.60], [0.37, 0.17, 0.73], 0.079)
        b.slab(W, [s * 1.92, 5.19, 2.60], [0.38, 0.074, 0.72], 0.079)
        b.lens([s * 1.96, 5.308, 2.65], Y, 0.107, 0.177, 1 if s > 0 else 2)
        b.rod(R, [s * 1.96, 5.38, 2.65], [s * 1.96, 5.43, 2.65], 0.125)
        b.box(N, [s * 1.83, 5.32, 2.60], [0.045, 0.22, 0.52])
        # Survey floodlights, forward and aft.
        for k in SIDES:
            p = np.array([s * 1.28, 5.19, 0.95 + k * 2.35])
            b.rod(N, p - Y * 0.07, p + Y * 0.151, 0.092)
            b.slab(T, p + Y * 0.203, [0.47, 0.234, 0.25], 0.044, 0.018)
            b.box(D, p + Y * 0.203 + k * Z * 0.134, [0.443, 0.204, 0.046])
            for i in [-0.13, 0, 0.13]:
                b.lens(p + X * i + Y * 0.203 + k * Z * 0.159, k * Z, 0.047, 0.016, 3)
    # White composite SATCOM radome, contrasting recessed waist.
    p = np.array([0.97, 5.14, 1.45])
    pole(
        p,
        [
            (D, -0.04, 0.1, 0.27, 0.25),
            (A, 0.09, 0.27, 0.21, 0.23),
            (W, 0.23, 0.39, 0.325, 0.392),
            (N, 0.39, 0.44, 0.397, 0.397),
            (W, 0.44, 0.83, 0.395, 0.395),
        ],
    )
    b.ellipsoid(W, p + Y * 0.83, [0.395, 0.326, 0.395], 20, 10)
    p = np.array([-1.21, 5.15, 1.47])
    pole(
        p,
        [
            (N, 0, 0.08, 0.19, 0.19),
            (T, 0.05, 0.22, 0.117, 0.117),
            (W, 0.191, 0.44, 0.132, 0.155),
            (A, 0.45, 0.6, 0.078, 0.073),
        ],
    )
    b.rod(W, p + Y * 0.522 - Z * 0.21, p + Y * 0.522 + Z * 0.13, 0.184, 16)
    b.rod(D, p + Y * 0.522 + Z * 0.115, p + Y * 0.522 + Z * 0.151, 0.192, 16)
    b.lens(p + Y * 0.522 + Z * 0.163, Z, 0.149, 0.023, 3)
    # Black stack pair under tall stainless heat shields.
    for s in SIDES:
        x, z = 1.36 * s, -1.77
        p = np.array([x, DECK, z])
        b.slab(IVORY, p + Y * 0.83, [0.47, 1.68, 0.56], 0.09)
        pole(
            p,
            [(D, 1.62, 3.69, 0.195, 0.195), (T, 1.73, 3.79, 0.215, 0.206), (R, 3.6, 4.14, 0.167, 0.167)],
        )
        for k in range(14):
            y = 1.79 + 0.134 * k
            b.rod(D, p + Y * y, p + Y * (y + 0.038), 0.22, 10)
        b.rod(D, p + Y * 4.05, p + Y * 4.28 - Z * 0.34, 0.167, 14)
        q = p + Y * 4.28 - Z * 0.34
        b.rod(R, q, q + Y * 0.02 - Z * 0.026, 0.134, 14)
        for k in range(6):
            b.box(D, [x, 2.14 + 0.078 * k, z - 0.28], [0.326, 0.024, 0.059])


def gantry(b):
    """Stern gantry with paired hydraulic rams and a traveling lifting block."""
    for s in SIDES:
        base = np.array([s * 1.945, DECK, -5.51])
        knee = np.array([s * 1.88, 2.43, -5.71])
        tip = np.array([s * 1.54, 4.55, -6.50])
        b.slab(N, base + Y * 0.102, [0.68, 0.21, 1.10], 0.09)
        b.slab(T, base + Y * 0.243, [0.62, 0.092, 1.02], 0.068)
        for i in SIDES:
            b.beam(ORANGE, base + Y * 0.23 + X * (0.189 * i), knee + X * (0.189 * i), 0.093, 0.486, Z)
            b.rod(D, knee + X * (0.19 * i), knee + X * (0.25 * i), 0.144, 14)
            b.rod(S, knee + X * (0.25 * i), knee + X * (0.28 * i), 0.095, 14)
        b.beam(LACQUER, knee, tip, 0.276, 0.297, X)
        b.beam(N, knee + Y * 0.07, knee + (tip - knee) * 0.94, 0.295, 0.141, X)
        b.beam(ORANGE, knee + Y * 0.12, knee + (tip - knee) * 0.88, 0.301, 0.096, X)
        a = base + Z * 0.79 + Y * 0.242
        end = knee + (tip - knee) * 0.534 + Z * 0.09
        b.slab(D, base + Z * 0.79 + Y * 0.126, [0.33, 0.26, 0.45], 0.04)
        b.rod(T, a, end, 0.112)
        b.rod(S, a + (end - a) * 0.64, end, 0.124)
        b.rod(ORANGE, a + (end - a) * 0.06, a + (end - a) * 0.656, 0.153)
        for p in (a, end):
            b.rod(D, p - X * 0.19, p + X * 0.19, 0.112)
            b.rod(T, p - X * 0.204, p + X * 0.204, 0.072)
        b.tube(
            R,
            [
                base + Z * 0.51 + Y * 0.132,
                base + Z * 0.64 + Y * 0.76,
                base + Z * 0.35 + Y * 1.29,
                end + Y * 0.08,
                tip + Y * 0.20 - X * 0.08 * s,
            ],
            0.021,
            7,
        )
        b.beam(ORANGE, tip - (tip - knee) * 0.235, tip - X * s * 0.60, 0.134, 0.163, X)
        b.box(LACQUER, tip, [0.365, 0.29, 0.46])
        b.box(D, tip + Y * 0.168, [0.236, 0.079, 0.32])
        b.lens(tip + Y * 0.255, Y, 0.084, 0.144, 0)
    b.slab(LACQUER, [0, 4.6, -6.5], [3.32, 0.34, 0.372], 0.08)
    for k in SIDES:
        b.box(T, [0, 4.692, -6.5 + k * 0.19], [2.94, 0.06, 0.037])
        b.box(N, [0, 4.49, -6.5 + k * 0.19], [2.94, 0.04, 0.038])
    p = np.array([-0.31, 4.471, -6.5])
    b.slab(N, p, [0.589, 0.496, 0.506], 0.047)
    b.rod(D, p - X * 0.34, p + X * 0.34, 0.128)
    for k in SIDES:
        c = p + X * (0.274 * k)
        b.rod(YELLOW, c - X * 0.024, c + X * 0.024, 0.226, 16)
        b.rod(R, p + X * 0.101 * k, p + X * 0.101 * k - Y * 0.706, 0.017, 7, False)
        b.rod(T, p - X * 0.15 - Y * 0.714, p + X * 0.15 - Y * 0.714, 0.132, 12)
        b.box(YELLOW, p - Y * 0.727 - X * 0.141 * k, [0.035, 0.328, 0.232])
    b.rod(D, p - Y * 0.84, p - Y * 1.01, 0.067)
    b.hoop(T, p - Y * 1.106, Z, 0.121, 0.043, 18, 8)
    b.rod(S, p - Y * 1.007, p - Y * 1.123 + X * 0.131, 0.017, 7)


def winch(b, p, scale=1.0):
    """Level-wind cable drum, with cheek plates and a geared reduction motor."""
    p = np.asarray(p)

    def drum(m, x1, x2, r):
        b.rod(m, p + X * x1 * scale, p + X * x2 * scale, r * scale, 20)

    b.slab(N, p - Y * 0.531 * scale, scale * np.array([1.98, 0.17, 1.22]), 0.104)
    drum(R, -0.76, 0.76, 0.411)
    for k in range(27):
        x = -0.611 + k * 0.047
        b.hoop(ROPE, p + X * x * scale, X, 0.414 * scale, 0.024 * scale, 16, 5)
    for s in SIDES:
        drum(ORANGE, s * 0.65, s * 0.70, 0.524)
        drum(D, s * 0.702, s * 0.729, 0.464)
        c = p + X * s * 0.758 * scale
        b.slab(T, c - Y * 0.172 * scale, scale * np.array([0.923, 0.075, 0.784]), 0.147, 0.017, u=Z, w=X)
        drum(D, s * 0.79, s * 0.842, 0.285)
        drum(ORANGE, s * 0.837, s * 0.884, 0.191)
        for k in range(6):
            q = c + scale * (Y * math.sin(TAU * k / 6) + Z * math.cos(TAU * k / 6)) * 0.244
            b.rod(S, q + X * 0.08 * s * scale, q + X * 0.123 * s * scale, 0.032 * scale, 6)
    drum(T, -1.18, -0.846, 0.176)
    for k in range(5):
        a = -1.173 + k * 0.054
        drum(D, a, a + 0.019, 0.19)
    for dy in [-0.27, 0.286]:
        c = p + (Y * dy - Z * 0.476) * scale
        b.rod(S, c - X * 0.797 * scale, c + X * 0.797 * scale, 0.044 * scale)
    return p


def rescue(b, center, n):
    u, v = frame(n)
    b.hoop(ORANGE, center, n, 0.336, 0.086, 32, 8)
    for a in range(4):
        t = np.linspace(a * math.pi / 2 + 0.577, a * math.pi / 2 + 0.98, 5)
        p = center + 0.336 * (np.outer(np.cos(t), u) + np.outer(np.sin(t), v))
        b.tube(W, p, 0.089)
    t = np.linspace(0, TAU, 32, endpoint=False)
    r = 0.473 - 0.035 * np.cos(t * 4)
    b.tube(ROPE, center + np.outer(r * np.cos(t), u) + np.outer(r * np.sin(t), v), 0.014, 5, True)


def telegraph(b):
    # Roof-mounted liferaft in a split fibreglass capsule. The contrasting
    # straps continue underneath the launch cradle.
    c = np.array([-0.283, 5.562, -0.993])
    b.slab(D, c - Y * 0.349, [1.78, 0.106, 0.735], 0.133)
    b.rod(IVORY, c - X * 0.679, c + X * 0.679, 0.325, 20)
    for s in SIDES:
        q = c + s * X * 0.67
        b.ellipsoid(W, q, [0.185, 0.325, 0.325], 16, 8)
        b.rod(ORANGE, q - X * s * 0.076, q + X * s * 0.025, 0.339, 18, False)
        b.rod(T, c + X * s * 0.417, c + X * s * 0.49, 0.342, 18, False)
        for k in SIDES:
            b.rod(
                S,
                c + X * s * 0.45 + Z * k * 0.319,
                c + X * s * 0.45 + Z * k * 0.322 - Y * 0.315,
                0.023,
                7,
            )
        b.box(T, c + Z * s * 0.321, [1.316, 0.047, 0.036])
    b.box(RED, c - Z * 0.337, [0.30, 0.117, 0.037])
    b.panel(H, c - Z * 0.358, 0.241, 0.077, -Z, (0.635, 0.763, 0.981, 0.885))
    b.rod(T, c - X * 0.873, c - X * 0.852, 0.083)
    b.rod(RED, c - X * 0.942, c - X * 0.855, 0.047)
    # Access hatch and conduits on a sheltered roof section.
    p = np.array([0, 5.154, 2.52])
    b.slab(R, p, [1.163, 0.101, 0.943], 0.119)
    b.slab(A, p + Y * 0.065, [1.123, 0.081, 0.906], 0.114)
    b.slab(IVORY, p + Y * 0.103, [1.021, 0.096, 0.822], 0.113)
    b.slab(N, p + Y * 0.151, [0.695, 0.055, 0.504], 0.08)
    b.slab(G, p + Y * 0.184, [0.612, 0.031, 0.421], 0.063, 0.01)
    for s in SIDES:
        b.rod(
            T,
            p + X * s * 0.309 + Y * 0.121 - Z * 0.439,
            p + X * s * 0.493 + Y * 0.121 - Z * 0.439,
            0.042,
        )
        b.rod(D, [0.87 * s, 5.19, 0.47], [0.87 * s, 5.19, 3.54], 0.035, 8)
        b.tube(
            T,
            [
                [0.83 * s, 5.19, 2.11],
                [0.83 * s, 5.19, 0.62],
                [0.73 * s, 5.19, 0.52],
                [0.17 * s, 5.19, 0.52],
            ],
            0.021,
            6,
        )
        for z in [2.28, 2.39, 3.09, 3.17]:
            b.box(T, [0.87 * s, 5.229, z], [0.12, 0.019, 0.036])
        # Trumpet air horns on a raised crossbar.
        q = np.array([s * 0.47, 5.407, 3.133])
        b.slab(D, q - Y * 0.196, [0.218, 0.146, 0.535], 0.047, 0.015)
        b.rod(T, q - Y * 0.184, q, 0.053, 9)
        b.rod(A, q - Z * 0.241, q + Z * 0.107, 0.080, 12)
        b.rod(S, q + Z * 0.053, q + Z * 0.448, 0.045, 12, True, 0.132)
        b.rod(D, q + Z * 0.448, q + Z * 0.464, 0.108, 14)
    # Mounts on top of the roof keep the stays clear of the SATCOM dome.
    for s in SIDES:
        for a, z in [(1.775, 1.05), (1.524, -1.37)]:
            p = np.array([s * a, 5.174, z])
            b.rod(T, p, p + Y * 0.084, 0.054, 8)
    # VHF array and radar aerial connector boxes.
    for s in SIDES:
        p = np.array([1.414 * s, 5.24, -0.912])
        b.box(D, p, [0.337, 0.133, 0.295])
        b.rod(S, p + Y * 0.04, p + Y * 0.132, 0.129)
        for i in range(3):
            b.rod(T, p + Y * (0.627 + 0.044 * i), p + Y * (0.642 + 0.044 * i), 0.063)
        b.tube(
            R,
            [
                p + Y * 0.248,
                p + Y * 0.199 - X * 0.14 * s,
                p - X * 0.19 * s,
                p - X * 0.34 * s - Y * 0.044,
            ],
            0.021,
            6,
        )


def broadside(z, y, s):
    """Point, tangent and normal on the raked upper shell at a station."""

    def sample(z, y):
        r = ((z - 3) / 5) ** 3
        t = (SHEER(z) - y) / (SHEER(z) - 1.80)
        return np.array([s * BEAM(z) * (1 - 0.009 * t), y, z - 0.39 * r * t])

    p = sample(z, y)
    t = unit(sample(z + 0.001, y) - p)
    n = unit(s * np.cross(sample(z, y + 0.001) - p, t))
    return p, -s * t, n


def forecastle(b):
    # Recessed hawsepipes, rollers and flukes. Paint the bolted collar with
    # an iron liner set slightly below the lip.
    for s in SIDES:
        p, u, n = broadside(7.107, 2.139, s)
        a = unit(np.cross(n, u))
        b.slab(D, p, [0.633, 0.107, 0.415], 0.15, 0.027, u=u, w=n)
        b.slab(T, p + n * 0.045, [0.596, 0.082, 0.393], 0.159, 0.022, u=u, w=n)
        b.slab(R, p + n * 0.081, [0.456, 0.029, 0.252], 0.117, 0.009, u=u, w=n)
        for k in range(8):
            angle = TAU * (k + 0.49) / 8
            c = p + u * 0.253 * math.cos(angle) + a * 0.171 * math.sin(angle)
            b.rod(S, c + n * 0.081, c + n * 0.103, 0.021, 6)
        # Starboard bow anchor, lashed just below its roller.
        if s < 0:
            axle = p + n * 0.151 - Y * 0.433
            b.rod(T, p + n * 0.08, axle, 0.057, 10)
            b.rod(D, axle - u * 0.326, axle + u * 0.326, 0.071)
            for k in SIDES:
                q = axle + u * k * 0.227
                shoulder = q + Y * 0.084 + n * 0.049
                tip = q + Y * 0.311 + n * 0.094 + u * k * 0.031
                points = [
                    q - Y * 0.041 - u * 0.055,
                    shoulder - u * 0.121,
                    tip - u * 0.018,
                    tip + u * 0.018,
                    shoulder + u * 0.121,
                    q - Y * 0.041 + u * 0.055,
                ]
                b.loft(T, [np.array(points[::-1]) + n * h for h in [-0.056, 0.045]])
                b.beam(S, q - Y * 0.039, tip + n * 0.019, 0.034, 0.041, n)
                b.rod(S, q, q + u * k * 0.107, 0.081)
            b.hoop(T, p + n * 0.128 - Y * 0.048, n, 0.069, 0.021, 12, 6)
            b.rod(D, axle - u * 0.141 - Y * 0.073, axle + u * 0.141 - Y * 0.073, 0.103)
        else:
            c = p + n * 0.116
            b.rod(T, c - u * 0.163, c + u * 0.163, 0.054, 12)
        # Paired deck chocks by the stem.
        c = np.array([s * 0.493, DECK + 0.06, 5.97])
        b.slab(D, c, [0.468, 0.118, 0.472], 0.079)
        for k in SIDES:
            q = c + X * k * 0.154
            b.rod(T, q, q + Y * 0.349, 0.066)
            b.rod(S, q + Y * 0.32, q + Y * 0.38, 0.089)
        b.rod(D, c - X * 0.146 + Y * 0.14, c + X * 0.146 + Y * 0.14, 0.072)
        b.rod(S, c - X * 0.094 + Y * 0.14, c + X * 0.094 + Y * 0.14, 0.083)
        # Capstan overload wheels and bollard base.
        c = np.array([s * 1.181, DECK + 0.092, 4.284])
        b.slab(T, c, [0.476, 0.171, 0.524], 0.089)
        b.rod(D, c, c + Y * 0.204, 0.147)
        b.rod(S, c + Y * 0.20, c + Y * 0.397, 0.082)
        b.rod(D, c + Y * 0.362, c + Y * 0.431, 0.15)
        for j in range(3):
            b.hoop(ROPE, c + Y * (0.227 + 0.042 * j), Y, 0.104, 0.023, 14, 5)
    # Mooring line coiled against the forward locker.
    c = np.array([0.92, 1.694, 5.316])
    t = np.linspace(0, TAU * 5, 97)
    r = np.linspace(0.138, 0.304, len(t))
    b.tube(ROPE, c + np.outer(np.cos(t) * r, X) + np.outer(np.sin(t) * r, Z), 0.019, 5)
    # Alternating links lead from the anchor drum to the bow roller.
    begin = np.array([-0.166, 2.188, 4.86])
    end = np.array([-0.49, 1.923, 5.976])
    axis = unit(end - begin)
    for i, c in enumerate(np.linspace(begin, end, 16)):
        normal = unit(np.cross(axis, X)) if i % 2 else unit(np.cross(axis, Y))
        side = np.cross(normal, axis)
        t = TAU * np.arange(10) / 10
        b.tube(
            T, c + np.outer(0.067 * np.cos(t), axis) + np.outer(0.032 * np.sin(t), side), 0.012, 5, True
        )
    # Raised bow inspection hatch, tow fitting and cable-guide rollers.
    b.slab(T, [0, 1.766, 6.514], [0.863, 0.176, 0.706], 0.101)
    b.slab(NONSKID, [0, 1.867, 6.514], [0.793, 0.101, 0.655], 0.084)
    b.box(T, [0, 1.943, 6.676], [0.296, 0.063, 0.071])
    b.rod(S, [0, 1.68, 7.084], [0, 2.929, 7.226], 0.056)
    b.rod(W, [0, 2.86, 7.226], [0, 3.596, 7.369], 0.036)
    b.rod(N, [0, 3.537, 7.36], [0, 3.705, 7.39], 0.062)
    b.lens([0, 3.624, 7.385], Y, 0.066, 0.085, 3)
    for k in range(3):
        h = [0.36, 0.66, 1.0][k]
        x = BEAM(7.81) - 0.084
        p = np.array([x, SHEER(7.81) + 0.38 * h, 7.81])
        b.tube(S, [p, [0, p[1], 7.914], p * [-1, 1, 1]], 0.024 if k == 2 else 0.011, 6)


def towing(b):
    # Outboard spools and the wire fall to the gantry. The messenger line
    # feeds over the top of the drum and into the hanging block.
    b.tube(
        D,
        [
            [-0.31, 2.71, -3.04],
            [-0.31, 2.89, -3.20],
            [-0.31, 4.39, -5.802],
            [-0.31, 4.615, -6.12],
            [-0.31, 4.642, -6.307],
        ],
        0.022,
        7,
    )
    for s in SIDES:
        # Crane pin keepers, fasteners, pivot bearings and service lights.
        for y in [4.52, 4.654]:
            for o in [-0.09, 0.09]:
                p = np.array([s * 1.563 + o, y, -6.727])
                b.rod(T, p + Z * 0.026, p - Z * 0.018, 0.022, 6)
        c = np.array([s * 1.549, 4.717, -6.495])
        b.rod(D, c, c + Y * 0.062, 0.132, 12)
        for i in range(4):
            q = c + 0.106 * (X * math.cos(TAU * i / 4) + Z * math.sin(TAU * i / 4))
            b.rod(T, q + Y * 0.06, q + Y * 0.25, 0.008, 6, False)
        b.rod(T, c + Y * 0.243, c + Y * 0.268, 0.106, 12)
        for k in SIDES:
            base = np.array([s * 1.945, DECK + 0.21, -5.51])
            for dx in [-0.217, 0.217]:
                q = base + Z * k * 0.391 + X * dx
                b.rod(S, q, q + Y * 0.048, 0.028, 6)
        # Short stainless transom step and a recessed flushing outlet.
        q = np.array([s * 1.72, 1.236, -6.789])
        b.rod(N, q + Z * 0.04, q - Z * 0.084, 0.123, 14)
        b.rod(T, q - Z * 0.081, q - Z * 0.114, 0.094, 14)
        b.rod(R, q - Z * 0.113, q - Z * 0.121, 0.064, 14)
        # Raised stern gate with a stainless wire at handling height.
        q = np.array([s * 1.781, 2.01, -6.687])
        b.rod(S, q, q + Y * 0.472, 0.028, 7)
        b.rod(T, q, q + Y * 0.123, 0.061)
        b.rod(S, q + Y * 0.413, [s * 2.15, 2.59, -6.47], 0.023, 7)
    t = np.linspace(-1, 1, 19)
    b.tube(
        T,
        np.stack((t * 1.781, 2.483 - 0.19 * (1.0 - t * t), np.full_like(t, -6.687)), axis=-1),
        0.012,
        6,
    )
    b.hoop(T, [-0.31, 4.469, -6.766], Z, 0.139, 0.029, 16, 6)
    b.rod(YELLOW, [-0.31, 4.469, -6.73], [-0.31, 4.469, -6.789], 0.052)
    # Portable sample lockers with rubber ribs, transport labels and straps.
    for p in (np.array([-1.38, 1.96, -4.178]), np.array([-0.31, 1.96, -4.852])):
        for j in [-1, 0, 1]:
            b.box(D, p + X * j * 0.17 - Y * 0.019 - Z * 0.392, [0.044, 0.33, 0.041])
        for s in SIDES:
            b.box(T, p + X * s * 0.417 + Y * 0.279, [0.035, 0.119, 0.805])
            b.box(R, p + X * s * 0.437 - Y * 0.014, [0.059, 0.432, 0.77])
            b.box(D, p + X * s * 0.489 - Y * 0.07, [0.029, 0.106, 0.201])
        b.panel(H, p + Y * 0.336, 0.446, 0.14, Y, (0.64, 0.763, 0.981, 0.886), u=-X)
        b.panel(H, p - Z * 0.421 + Y * 0.027, 0.354, 0.076, -Z, (0.634, 0.917, 0.984, 0.981))
    # Lead on a second reel and a guarded hydraulic distributor.
    p = np.array([-1.723, 2.597, -3.178])
    b.slab(D, p - Y * 0.465, [0.457, 1.021, 0.639], 0.056)
    b.rod(N, p - X * 0.201, p + X * 0.214, 0.345)
    for k in range(8):
        b.hoop(ORANGE, p - X * (0.151 - k * 0.043), X, 0.337, 0.025, 16, 5)
    for s in SIDES:
        c = p + X * (s * 0.191)
        b.rod(T, c - X * 0.016, c + X * 0.016, 0.384, 16)
        b.rod(D, c, c + X * (s * 0.126), 0.079)
        b.rod(S, c, c + X * (s * 0.154), 0.037)
    b.tube(
        ORANGE,
        [p + Y * 0.316, p + Z * 0.468 + Y * 0.23, p + Z * 0.688 - Y * 0.41, p + Z * 0.839 - Y * 0.586],
        0.023,
        8,
    )
    q = np.array([-1.73, 2.54, -2.16])
    b.slab(D, q, [0.445, 0.709, 0.44], 0.062)
    b.box(T, q - Y * 0.468, [0.28, 0.419, 0.298])
    b.panel(F, q - Z * 0.224 + Y * 0.181, 0.37, 0.117, -Z, (0.414, 0.219, 0.677, 0.27))
    for k in range(4):
        t = q - X * (0.125 - k * 0.081) - Z * 0.246
        b.rod(T, t, t + Y * 0.16 - Z * 0.123, 0.014, 7)
        b.ellipsoid(YELLOW, t + Y * 0.16 - Z * 0.123, [0.024, 0.033, 0.024], 9, 5)
    # Etched drainage panels, access handles and non-skid matting.
    for s in SIDES:
        q = np.array([s * 1.53, DECK + 0.011, -6.146])
        b.slab(N, q, [0.398, 0.022, 0.638], 0.047, 0)
        for i in range(10):
            b.box(T, q + Z * (i - 4.5) * 0.056 + Y * 0.016, [0.351, 0.014, 0.02])
    b.slab(NONSKID, [0, DECK + 0.017, -5.628], [2.28, 0.034, 0.504], 0.089, 0.004)
    b.slab(NONSKID, [0, DECK + 0.011, -4.10], [1.297, 0.021, 0.627], 0.069, 0.004)


def running_gear(b):
    # Twin screws with handed variable-pitch blades. Close each foil at
    # both edges, where the thin suction and pressure surfaces meet.
    def section(f, k, s, hub):
        t = TAU * k / 4 + s * (0.105 * f + 0.214 * f * f)
        radial = math.cos(t) * X + math.sin(t) * Y
        side = np.cross(Z, radial)
        x = hub + radial * (0.069 + 0.212 * f)
        a = (0.081 + 0.026 * math.sin(math.pi * f)) * math.sqrt(1.0 - 0.91 * f * f)
        beta = (0.79 - 0.38 * f) * s
        width = side * math.cos(beta) + Z * math.sin(beta)
        normal = np.cross(radial, width)
        p = x + side * 0.055 * f**3
        r = 0.024 * (1.0 - 0.703 * f)
        return [
            p + width * (a * u) + normal * (r * v)
            for u, v in [
                (-1.0, 0.0),
                (-0.53, -0.42),
                (0.49, -0.50),
                (1.0, 0.0),
                (0.41, 0.44),
                (-0.32, 0.56),
            ]
        ]

    for s in SIDES:
        hub = np.array([s * 1.052, -0.290, -5.988])
        b.rod(D, hub, hub + Y * 0.329 + Z * 2.087, 0.076, 12)
        b.rod(T, hub + Z * 0.185, hub + Y * 0.013 + Z * 0.351, 0.101, 14)
        b.rod(C, hub - Z * 0.166, hub + Z * 0.162, 0.107, 16)
        b.rod(C, hub - Z * 0.263, hub - Z * 0.15, 0.021, 16, True, 0.106)
        for k in range(4):
            # Split the thin trailing edge to avoid averaging the normals of
            # opposite faces across the blade. Keep curvature along the span.
            blade = np.asarray([section(t, k, s, hub) for t in np.linspace(0, 1, 7)])
            b.grid(C, blade[:, [0, 1, 2, 3]])
            b.grid(C, blade[:, [3, 4, 5, 0]])
            b.face(C, blade[0, ::-1])
            b.face(C, blade[-1])
        # Shaft support and rudder stock.
        for k in SIDES:
            b.rod(T, hub + Z * 0.30, hub + Y * 0.438 + Z * 0.452 + X * (k * 0.297), 0.042, 8)
        q = hub - Z * 0.512
        b.rod(T, q, q + Y * 0.59, 0.061, 10)
        b.slab(N, q, [0.419, 0.094, 0.665], 0.074, 0.023, u=Z, w=X)
        b.box(T, q - Z * 0.175, [0.105, 0.412, 0.044])
        b.rod(D, hub + Z * 0.489 - Y * 0.335, hub - Z * 0.657 - Y * 0.378, 0.048)
        b.rod(D, hub + Z * 0.489 - Y * 0.335, hub + Z * 0.719 + Y * 0.374, 0.04)
        # External sacrificial anodes along the transom and bilge.
        for z in [-6.50, -5.37, -4.32]:
            # Halfway along the bilge panel. Match the tangent of the
            # narrowing stern instead of leaving fittings in free space.
            stern = ((z + 4) / 3) ** 2
            dz = 2 * (z + 4) / 9
            p = np.array([s * BEAM(z) * 0.8595, 0.24 + 0.24 * stern, z + 0.26 * 1.175 * stern])
            tangent = unit([s * BEAM.derivative()(z) * 0.8595, 0.24 * dz, 1 + 0.26 * 1.175 * dz])
            b.rod(T, p - tangent * 0.139, p + tangent * 0.139, 0.064, 8)
    b.rod(N, [0, -0.394, -4.6], [0, -0.394, 4.2], 0.062)


def fittings(b):
    # Tackle and hand tools on the back of the house.
    for s in SIDES:
        for i in range(5):
            p = np.array([s * 1.36, 2.77 + i * 0.086, -2.047])
            b.slab(T, p, [0.313, 0.041, 0.066], 0.021, 0, u=X, w=Z)
        p = np.array([s * 1.364, 2.85, -2.077])
        b.box(D, p, [0.385, 0.106, 0.017])
        b.panel(H, p - Z * 0.011, 0.31, 0.055, -Z, (0.635, 0.925, 0.982, 0.979))
        for y in [2.287, 3.43, 4.30, 5.13]:
            q = np.array([s * 1.353, y, -1.784])
            b.rod(T, q - Y * 0.04, q + Y * 0.04, 0.224, 14)
    # Guarded extinguisher mounted next to the landing.
    q = np.array([0.182, 2.07, -1.851])
    b.slab(D, q + Y * 0.237 + Z * 0.179, [0.236, 0.586, 0.054], 0.042, 0.009)
    b.rod(RED, q, q + Y * 0.466, 0.089, 12)
    b.ellipsoid(RED, q + Y * 0.456, [0.087, 0.086, 0.087], 12, 6)
    b.rod(T, q + Y * 0.482, q + Y * 0.581, 0.03, 8)
    b.box(D, q + Y * 0.592, [0.202, 0.035, 0.045])
    b.tube(
        R,
        [q + Y * 0.541, q + X * 0.137 + Y * 0.456, q + X * 0.157 + Y * 0.308, q + X * 0.121 + Y * 0.065],
        0.015,
        6,
    )
    for h in [0.051, 0.38]:
        b.rod(T, q + Y * h, q + Y * (h + 0.034), 0.094, 12, False)
    b.panel(H, q + Y * 0.235 - Z * 0.096, 0.119, 0.201, -Z, (0.634, 0.768, 0.978, 0.889))
    # Coaming connections and lashing plates at the transom.
    for s in SIDES:
        for a in [1.341, 1.87]:
            p = np.array([s * a, 1.583, -6.828])
            b.slab(D, p, [0.267, 0.034, 0.155], 0.031, 0, u=X, w=-Z)
            b.hoop(T, p - Z * 0.093, X, 0.079, 0.023, 12, 6)
            for k in SIDES:
                q = p + k * X * 0.087
                b.rod(T, q + Z * 0.061, q - Z * 0.026, 0.018, 6)
        # Guard fittings around each engine vent.
        p = np.array([s * 1.37, 2.49, -2.049])
        for k in SIDES:
            b.tube(
                S,
                [
                    p + X * k * 0.196 + Y * 0.182,
                    p + X * k * 0.196 + Y * 0.145 - Z * 0.063,
                    p + X * k * 0.196 - Y * 0.49 - Z * 0.063,
                    p + X * k * 0.196 - Y * 0.546,
                ],
                0.019,
                7,
            )
        # Crane notification plates, corner pins and electrical junctions.
        q = np.array([s * 1.946, 1.97, -5.501])
        b.slab(D, q + Z * 0.349, [0.36, 0.213, 0.162], 0.043, 0.012)
        for i in [-0.125, 0, 0.125]:
            b.rod(T, q + Z * 0.401 + X * i, q + Z * 0.457 + X * i, 0.032, 8)
    # Depth logger, toggles, bright cable loom and pressure bottles.
    c = np.array([1.32, DECK + 0.06, -4.417])
    b.rod(D, c + Y * 1.266, c + Y * 1.403, 0.181, 14)
    b.rod(T, c + Y * 1.397, c + Y * 1.429, 0.142, 14)
    for i in range(10):
        angle = i * TAU / 10
        d = X * math.cos(angle) + Z * math.sin(angle)
        q = c + d * 0.390
        b.rod(T, q + Y * 1.072, q + Y * 1.148, 0.057, 8)
        b.rod(D, q + Y * 1.14, q + Y * 1.18, 0.037, 8)
        b.tube(YELLOW, [q + Y * 1.178, q + Y * 1.226 - d * 0.05, c + Y * 1.29 + d * 0.127], 0.012, 5)
        b.rod(T, q + Y * 0.395, q + Y * 0.432, 0.094, 10, False)
    # Light guards, horn wiring and navigation light covers.
    for s in SIDES:
        p = np.array([s * 1.96, 5.289, 2.648])
        for j in [-1, 0, 1]:
            q = p + X * (s * 0.113 * math.cos(j * 0.982)) + Z * (0.113 * math.sin(j * 0.982))
            b.rod(T, q - Y * 0.081, q + Y * 0.118, 0.008, 6, False)
        b.tube(
            D,
            [
                [s * 1.28, 5.26, 3.29],
                [s * 1.28, 5.197, 3.133],
                [s * 1.185, 5.197, 2.989],
                [s * 0.858, 5.186, 2.969],
            ],
            0.023,
            7,
        )
        b.tube(
            R,
            [
                [s * 1.411, 5.19, -0.87],
                [s * 1.247, 5.184, -0.521],
                [s * 0.84, 5.183, -0.477],
                [s * 0.386, 5.187, -0.203],
            ],
            0.018,
            7,
        )
        # Foredeck watertight locker and fairlead guides.
        p = np.array([s * 1.39, DECK + 0.187, 5.144])
        b.slab(N, p, [0.422, 0.354, 0.686], 0.089)
        b.slab(IVORY, p + Y * 0.203, [0.438, 0.077, 0.703], 0.073)
        b.box(D, p + Y * 0.224 - X * (s * 0.221), [0.03, 0.099, 0.085])
        for k in SIDES:
            b.box(T, p + Y * 0.067 + Z * k * 0.204 - X * (s * 0.211), [0.025, 0.132, 0.079])
    # Small bridge coaming fittings and handrails above the portlights.
    for s in SIDES:
        for z in [-0.127, 0.799, 1.725, 2.651]:
            p = np.array([s * 1.859, 3.004, z])
            b.rod(S, p, p - s * 0.129 * X, 0.016, 7)
        b.rod(S, [s * 1.864, 3.004, -0.127], [s * 1.864, 3.004, 2.651], 0.014, 7)
        b.tube(
            S,
            [
                [s * 1.31, 3.357, 3.543],
                [s * 1.34, 3.318, 3.638],
                [s * 1.34, 1.911, 3.638],
                [s * 1.27, 1.849, 3.547],
            ],
            0.026,
        )
    b.panel(H, [0, 3.093, 3.599], 1.61, 0.189, Z, (0.019, 0.909, 0.611, 0.97))


def equipment(b):
    gantry(b)
    winch(b, [0.235, 2.314, -3.04])
    winch(b, [0, 1.999, 4.79], 0.496)
    for s in SIDES:
        rescue(b, np.array([s * 2.037, 2.64, 0.471]), s * X)
        b.box(N, [s * 1.893, 2.7, 0.47], [0.18, 0.434, 0.062])
        # Protective side fenders with stainless eyes.
        for a in [-4.02, -1.13, 2.645]:
            t = np.array([s * (BEAM(a) + 0.11), SHEER(a) - 0.295, a])
            end = t - Y * 0.68
            b.rod(R, t, end, 0.113, 12)
            b.ellipsoid(R, t, [0.113, 0.113, 0.113], 12, 6)
            b.ellipsoid(R, end, [0.113, 0.113, 0.113], 12, 6)
            b.rod(T, t + Y * 0.166, end - Y * 0.111, 0.026, 7)
            tip = t + Y * (0.925 - 0.25 * np.clip((a - 2) / 4, 0, 1)) - X * s * 0.20
            b.tube(
                ROPE,
                [
                    t + Y * 0.102,
                    t + Y * 0.30 - X * s * 0.118,
                    tip - X * s * 0.04,
                    tip + Y * 0.039,
                    tip + X * s * 0.038,
                    tip - Y * 0.205 + X * s * 0.012,
                ],
                0.014,
                6,
            )
            b.hoop(T, t + Y * 0.151, Z, 0.045, 0.009, 12, 5)
            for y in [0.081, 0.148, 0.537, 0.607]:
                b.rod(D, t - Y * y, t - Y * (y + 0.024), 0.117, 12, False)
    # Survey bottles on a CTD rosette.
    p = np.array([1.32, DECK + 0.06, -4.417])
    b.rod(N, p, p + Y * 0.122, 0.555, 24)
    for y in [0.155, 0.24, 1.15, 1.33]:
        b.hoop(S, p + Y * y, Y, 0.515, 0.023, 24, 7)
    for k in range(10):
        a = TAU * k / 10
        d = X * math.cos(a) + Z * math.sin(a)
        q = p + d * 0.39
        b.rod(TEAL, q + Y * 0.258, q + Y * 1.08, 0.089, 10)
        for y in [0.235, 1.025]:
            b.rod(R, q + Y * y, q + Y * (y + 0.085), 0.094, 10)
            b.rod(T, q + Y * (y + 0.037), q + Y * (y + 0.064), 0.099, 10, False)
        if k % 2 == 0:
            b.rod(S, p + d * 0.52, p + d * 0.52 + Y * 1.32, 0.019, 7, False)
            b.rod(S, p + d * 0.52 + Y * 1.32, p + Y * 1.58, 0.018, 7, False)
    b.rod(YELLOW, p + Y * 0.09, p + Y * 1.33, 0.155)
    b.hoop(T, p + Y * 1.63, X, 0.076, 0.022, 14, 6)
    # An aft ladder to the upper radio equipment.
    for x in [0.446, 0.922]:
        b.rod(T, [x, 1.74, -1.932], [x, 5.13, -1.932], 0.033, 8)
        b.tube(
            T,
            [
                [x, 5.13, -1.932],
                [x, 5.38, -1.932],
                [x, 5.435, -1.84],
                [x, 5.435, -1.65],
                [x, 5.39, -1.55],
                [x, 5.15, -1.55],
            ],
            0.031,
            8,
        )
    for y in np.arange(2.06, 5.14, 0.277):
        b.rod(S, [0.428, y, -1.932], [0.935, y, -1.932], 0.028, 7, False)
    # Watertight equipment cases, modular skid and latches.
    for p, m in [(np.array([-1.38, 1.96, -4.178]), B), (np.array([-0.31, 1.96, -4.852]), N)]:
        b.slab(m, p, [0.96, 0.564, 0.754], 0.089, 0.035)
        b.slab(R, p + Y * 0.221, [0.976, 0.037, 0.77], 0.089, 0.007)
        b.slab(m, p + Y * 0.279, [0.999, 0.102, 0.794], 0.088)
        for s in SIDES:
            for k in SIDES:
                b.box(T, p + X * s * 0.303 + Y * 0.213 + Z * k * 0.40, [0.098, 0.131, 0.035])
                b.box(D, p + X * s * 0.33 + Y * 0.336, [0.05, 0.028, 0.594])


def lettering(image, bounds, text, color, weight=3, tracking=6):
    """Fit tracked, heavy block lettering to one rectangle of the UV sheet."""
    x, y, a, b = (round(k * image.width) for k in bounds)
    font = ImageFont.load_default(size=92)
    glyphs = [font.getbbox(c) for c in text]
    top = min(r[1] for r in glyphs)
    low = max(r[3] for r in glyphs)
    spacing = [round(font.getlength(c)) + tracking for c in text]
    mask = Image.new("L", (sum(spacing) - tracking + weight * 2 + 2, low - top + weight * 2 + 2))
    draw = ImageDraw.Draw(mask)
    t = weight + 1
    for ch, dx in zip(text, spacing):
        draw.text((t, weight + 1 - top), ch, font=font, fill=255, stroke_width=weight)
        t += dx
    mask = mask.resize((a - x, b - y), Image.Resampling.LANCZOS)
    image.paste(color, (x, y, a, b), mask)


def channels(base, relief, ao, roughness, metallic, emission=None):
    """Tangent-space normal and linear packed occlusion / roughness / metal."""

    def rgb(a):
        return np.rint(np.clip(a, 0, 255)).astype(np.uint8)

    y, x = np.gradient(relief)
    n = unit(np.stack([-x, -y, np.ones_like(x)], axis=-1))
    orm = np.stack(np.broadcast_arrays(ao, roughness, np.asarray(metallic, np.float32)), axis=-1)
    return rgb(base), rgb(127.5 + 127.5 * n), rgb(orm), emission


def fields(size, seed):
    """Seeded multiscale wear. Use low-frequency fields to keep maps compact."""
    rng = np.random.default_rng(seed)
    y, x = np.indices((size, size), dtype=np.float32) / size

    def noise(r, k):
        data = rng.standard_normal((r, k)).astype(np.float32)
        return np.array(Image.fromarray(data).resize((size, size), Image.Resampling.BICUBIC))

    return x, y, noise


def hull_maps(size):
    x, y, noise = fields(size, 739)
    v = 3.30 - (y % 0.25) * 15.4
    u = (x - 0.5) * 15.4
    tone = np.empty((*v.shape, 3), np.uint8)
    tone[:] = [237, 83, 22]
    tone[v < 0.876] = [18, 39, 54]
    canvas = Image.fromarray(tone)
    draw = ImageDraw.Draw(canvas)
    white = (247, 243, 216)
    for row in range(3):

        def point(a, h, row=row):
            return round((0.50 + a / 15.4) * size), round((row * 0.25 + (3.3 - h) / 15.4) * size)

        def label(a, c, lo, hi, text, fill=white, weight=4):
            p = point(a, hi) + point(c, lo)
            lettering(canvas, [k / size for k in p], text, fill, weight)

        for h, dh, ink in [(0.845, 0.082, (43, 133, 155)), (0.961, 0.039, white)]:
            draw.rectangle([point(-8, h + dh), point(8, h)], ink)
        if row < 2:
            s = 1 if row == 1 else -1

            def coords(x0, x1, s=s):
                return sorted([s * (x0 - 0.55), s * (x1 - 0.55)])

            label(*coords(4.44, 6.52), 1.52, 2.067, "SABLE", white, 4)
            label(*coords(4.56, 5.84), 1.225, 1.392, "RV 07", white, 2)
            label(*coords(-5.96, -4.59), 1.13, 1.308, "SURVEY", white, 1)
            # Midships load reference, waterline marks and draught scales.
            m = s * 0.212
            draw.ellipse(
                [point(m - 0.114, 1.229), point(m + 0.114, 1.001)],
                outline=white,
                width=max(1, size // 680),
            )
            draw.line([point(m - 0.206, 1.115), point(m + 0.206, 1.115)], white, max(1, size // 680))
            draw.line([point(m + 0.316, 0.899), point(m + 0.316, 1.292)], white, max(1, size // 680))
            for h in [1.052, 1.115, 1.191, 1.284]:
                draw.line([point(m + 0.316, h), point(m + 0.49, h)], white, max(1, size // 680))
            for x0, a, ink in [
                (3.46, 0.53, (22, 46, 61)),
                (3.21, 0.117, white),
                (3.029, 0.092, (25, 151, 166)),
            ]:
                j = s * (x0 - 0.55)
                pts = [
                    point(j, 0.968),
                    point(j + s * a, 0.968),
                    point(j + s * (a + 0.777), 2.72),
                    point(j + s * 0.777, 2.72),
                ]
                draw.polygon(pts, ink)
            for a in [-6.25, 6.78]:
                for k in range(10):
                    x0 = s * (a - 0.55)
                    lo = 0.452 + k * 0.113
                    draw.line(
                        [point(x0, lo), point(x0 + s * (0.14 if k % 2 == 0 else 0.07), lo)],
                        white,
                        max(1, size // 710),
                    )
        else:
            label(-1.265, 1.265, 1.214, 1.668, "SABLE")
            label(-0.915, 0.915, 1.024, 1.163, "OCEAN RESEARCH", white, 2)
    s = size

    def area(x, y, a, b):
        return (round(s * x), round(s * y), round(s * a), round(s * b))

    draw.rectangle(area(0, 0.751, 1, 0.999), "#122e3e")
    lettering(canvas, [0.02, 0.776, 0.60, 0.886], "SABLE", white, 4, 11)
    lettering(canvas, [0.028, 0.914, 0.601, 0.964], "OCEAN RESEARCH", white, 2, 12)
    draw.rectangle(area(0.62, 0.752, 0.992, 0.895), "#dd541c")
    lettering(canvas, [0.651, 0.769, 0.965, 0.879], "RV 07", white, 3)
    draw.rectangle(area(0.625, 0.915, 0.988, 0.988), "#ffb620")
    for x0 in np.arange(0.61, 0.95, 0.07):
        draw.polygon(
            [
                (round(s * a), round(s * h))
                for a, h in [(x0, 0.988), (x0 + 0.034, 0.988), (x0 + 0.075, 0.915), (x0 + 0.041, 0.915)]
            ],
            "#182934",
        )

    base = np.array(canvas, dtype=np.float32)
    coarse, spots, grain = noise(61, 56), noise(239, 322), noise(691, 676)
    water = 0.802 + 0.035 * spots + 0.025 * coarse + 0.012 * grain
    salt = np.exp(-abs(v - water) * 5.0)
    run = np.maximum(0, noise(24, 667) - 1.2) ** 2
    oxid = np.clip(0.042 * (coarse + spots) + 0.151 * run, 0, 0.54)
    # Rust follows drain slots and the lower edge of the rub rail. Narrow
    # horizontal scratches occupy the area where the boat rubs the quay.
    dz = np.where(y < 0.25, -u, u) + 0.55
    depth = SHEER(np.clip(dz, -6.84, 7.94)).astype(np.float32) - v
    rust = np.zeros_like(u)
    for z in [-5.48, -4.61, -2.87, -1.81, -0.25, 1.06, 2.07, 3.68, 7.12]:
        r = np.abs(dz - z + 0.007 * spots)
        rust += np.exp(-abs(r - 0.125) * 39) + np.exp(-r * 9) * 0.54
    rust *= np.clip((depth - 0.44) * 104, 0, 1) * np.exp(-abs(depth - 0.44) * 4.3) * (y < 0.5)
    rust += np.exp(-abs(depth - 0.31) * 11) * np.maximum(0, 0.3 * coarse + 0.44 * spots) * (y < 0.5)
    rust = np.clip(rust * (0.69 + 0.231 * grain), 0, 0.87)
    scrape = np.maximum(noise(667, 36) - 1.381, 0) * np.exp(-abs(depth - 0.62) * 2.3)
    oxid += rust * 0.492
    wear = np.clip(
        (coarse * 0.35 + spots * 0.72 + grain * 0.78 + salt * 1.52 - 2.37) * 1.26 + scrape, 0, 1
    )
    wear *= y < 0.75
    weld = np.exp(-np.abs((u + 0.3 + 1.54) % 3.08 - 1.54) * 76.0) * (y < 0.75)
    base += ((3.72 * coarse + 1.39 * spots - 2 * run) + salt * 14 + 4 * weld)[..., None]
    base *= 1.0 - 0.53 * oxid[..., None]
    base += (np.array([138, 82, 58], np.float32) - base) * (wear * 0.88)[..., None]
    base += np.array([-18, -27, -3], np.float32) * rust[..., None]
    roughness = 102 + 8 * coarse + 26 * oxid + salt * 43 + wear * 56
    relief = 0.49 * weld + 0.13 * coarse + 0.032 * spots - 0.177 * wear + 0.113 * rust
    return base, relief, 251 - oxid * 67 - salt * 14, roughness, 34 + wear * 51


def equipment_maps(size):
    x, y, noise = fields(size, 749)
    course, scuff = noise(62, 47), noise(245, 224)
    panel = np.maximum(
        np.exp(-abs((x - 0.2 + 0.038) % 0.076 - 0.038) * 1051),
        np.exp(-abs((y + 0.05) % 0.094 - 0.047) * 1051),
    )
    base = np.empty((size, size, 3), np.float32)
    base[:] = [79, 98, 101]
    base += (4 * course + 2 * scuff - 45 * panel)[..., None]
    canvas = Image.fromarray(np.uint8(np.clip(base, 0, 255)))
    light = Image.new("RGB", (size, size), "#000000")
    draw = ImageDraw.Draw(canvas)
    glow = ImageDraw.Draw(light)

    def rect(x, y, a, b):
        return tuple(round(t * size) for t in (x, y, a, b))

    for k, color in enumerate(["#ff7014", "#ff1610", "#16ff66", "#ffecca"]):
        u = 0.47 + 0.12 * k
        shape = rect(u - 0.048, 0.875, u + 0.048, 0.984)
        draw.rectangle(shape, color)
        glow.rectangle(shape, color)
    draw.rectangle(rect(0.9, 0.875, 0.986, 0.984), "#fff0c8")
    glow.rectangle(rect(0.9, 0.875, 0.986, 0.984), "#ffd199")
    draw.rectangle(rect(0.712, 0.22, 0.79, 0.28), "#edbf78")
    glow.rectangle(rect(0.712, 0.22, 0.79, 0.28), "#c49354")
    draw.rectangle(rect(0.813, 0.21, 0.97, 0.28), "#1b3853")
    lettering(canvas, [0.825, 0.226, 0.957, 0.265], "WATERTIGHT", (224, 231, 231), 2)
    # Navigation screens with graticules, range rings and chart contours.
    for k, color in enumerate(["#15404b", "#173045"]):
        x0 = 0.413 + 0.3 * k
        glow.rectangle(rect(x0, 0.021, x0 + 0.262, 0.195), "#08212a")
        draw.rectangle(rect(x0, 0.021, x0 + 0.262, 0.195), color)
        for i in range(13):
            xx = x0 + 0.02 * i
            glow.line(rect(xx, 0.021, xx, 0.194), "#163838", 1)
        for i in range(9):
            yy = 0.021 + 0.02 * i
            glow.line(rect(x0, yy, x0 + 0.262, yy), "#163838", 1)
        if not k:
            for r in [0.016, 0.032, 0.048, 0.064, 0.08]:
                glow.ellipse(
                    rect(x0 + 0.098 - r, 0.108 - r, x0 + 0.098 + r, 0.108 + r),
                    outline="#4a8f76",
                    width=1,
                )
            for i in range(13):
                a = i * 0.058
                glow.line(
                    rect(x0 + 0.098, 0.108, x0 + 0.098 + 0.08 * math.cos(a), 0.108 - 0.08 * math.sin(a)),
                    (25 + 4 * i, 101 + 6 * i, 63 + 5 * i),
                    1,
                )
            for u, v in [(0.05, 0.074), (0.081, 0.095), (0.116, 0.144), (0.149, 0.125)]:
                glow.ellipse(rect(x0 + u, v, x0 + u + 0.005, v + 0.005), fill="#8aff96")
        else:
            for i in range(8):
                points = [
                    (
                        round(size * (x0 + t * 0.005)),
                        round(size * (0.048 + 0.025 * math.sin(t * 0.21 + i * 0.44) + i * 0.016)),
                    )
                    for t in range(37)
                ]
                glow.line(points, fill="#226a89", width=2)
            glow.line(
                rect(x0 + 0.01, 0.169, x0 + 0.099, 0.132) + rect(x0 + 0.099, 0.132, x0 + 0.151, 0.046),
                fill="#ffb143",
                width=2,
            )
        for i in range(8):
            glow.rectangle(
                rect(
                    x0 + 0.202,
                    0.036 + i * 0.019,
                    x0 + 0.219 + 0.025 * math.sin(i) ** 2,
                    0.043 + i * 0.019,
                ),
                ["#218c9a", "#225c79", "#ce7453"][i % 3],
            )
    draw.rectangle(rect(0.41, 0.211, 0.68, 0.283), "#172328")
    for k in range(4):
        glow.rectangle(rect(0.42 + k * 0.064, 0.222, 0.461 + k * 0.064, 0.238), "#785e36")
        for i in range(3):
            glow.ellipse(
                rect(0.42 + k * 0.064 + i * 0.016, 0.248, 0.43 + k * 0.064 + i * 0.016, 0.259),
                ["#59b080", "#e3962f", "#657eb8"][i],
            )
    for j in [0.049, 0.056, 0.345, 0.352]:
        draw.rectangle(rect(j, 0.068, j + 0.003, 0.914), "#e4be54")
    draw.rectangle(rect(0.067, 0.706, 0.327, 0.709), "#d9b451")
    draw.rectangle(rect(0.067, 0.882, 0.327, 0.885), "#d9b451")
    lettering(canvas, [0.120, 0.886, 0.280, 0.907], "KEEP CLEAR", (220, 206, 137), 3)
    # Fresnel-darkened wet working deck, raised tread and electro-coated
    # cabin panels. A single packed surface carries the small fittings.
    relief = (-0.191 * panel + 0.055 * scuff) * (x < 0.4)
    occlusion = np.where(x < 0.4, 249 - panel * 90, 255)
    roughness = np.where(x < 0.4, 147 + course * 14, 87)
    base = np.array(canvas, dtype=np.float32)
    light = np.array(light, dtype=np.float32)
    vertical = noise(45, 628)
    worn = np.maximum(0, vertical - 1.024) * 17
    grit = noise(554, 542)
    for (a, b, c, d), body in [
        (IVORY, [226, 231, 222]),
        (LACQUER, [233, 84, 28]),
        (NONSKID, [67, 84, 88]),
    ]:
        u, v = (x - a) / (c - a), (y - b) / (d - b)
        area = (x > a - 0.006) & (y > b - 0.006) & (x < c + 0.006) & (y < d + 0.006)
        dist = np.minimum(np.minimum(u, 1 - u), np.minimum(v, 1 - v))
        edge = np.exp(-abs(dist) * 19)
        stain = worn * (0.7 + edge) + 16 * edge - 5 * course + grit
        base[area] = body - stain[area, None]
        occlusion[area] = 248 - 38 * edge[area]
        roughness[area] = 108 + 0.432 * stain[area]
        relief[area] = (0.053 * scuff + 0.018 * vertical - 0.096 * edge)[area]
        if a == NONSKID[0] and b == NONSKID[1]:
            tread = (np.sin((x + y) * 252) > 0.55) & (np.sin((x - y) * 391) > 0.22)
            relief[area] += tread[area] * 0.29
            base[area] += tread[area, None] * 27
    # Lower-deck portlights with a warm cabin glow behind dark laminated
    # glass. The larger bridge windows instead have full 3D interiors.
    for k, (a, b, c, d) in enumerate(PORTLIGHTS):
        area = (
            slice(round(size * (b - 0.005)), round(size * (d + 0.005))),
            slice(round(size * (a - 0.005)), round(size * (c + 0.005))),
        )
        u, v = (x[area] - a) / (c - a), (y[area] - b) / (d - b)
        rim = (abs(u - 0.5) > 0.476) | (abs(v - 0.5) > 0.464)
        blind = (v < (0.21 + 0.21 * k)) & (np.sin(v * 91) > 0.34)
        shade = np.exp(-np.abs(u - 0.43) * 0.91 - abs(v - 0.326) * 1.89)
        shade *= np.where(blind, 0.31, 1.0)
        shade *= np.where(
            ((v > 0.64 + 0.11 * k) & (u < 0.69)) | ((v > 0.53) & (abs(u - 0.36) < 0.118)), 0.33, 1.0
        )
        shade *= np.where(rim | (abs(u - 0.69) < 0.016), 0.1, 1.0)
        raw = shade[..., None] * np.array([94, 54, 24], np.float32) * (1.0 - 0.44 * k)
        raw[abs(v - 0.238) < 0.027] = [127, 87, 46]
        raw[(u < 0.25) | (u > 0.79)] *= 0.63
        glow = gaussian_filter(raw, sigma=(1.61, 1.61, 0))
        light[area] = glow
        base[area] = [17, 35, 48]
        roughness[area] = 36
    return base, relief, occlusion, roughness, 27, np.uint8(light)


def markings(b):
    for s in SIDES:
        n = s * X
        p = np.array([s * 1.803, 2.186, 2.014])
        b.panel(H, p, 2.31, 0.469, n, (0.009, 0.76, 0.612, 0.974))
    b.panel(H, [0.481, 2.621, -1.69], 0.778, 0.328, -Z, (0.626, 0.754, 0.984, 0.891))
    b.panel(H, [0, 4.603, -6.695], 1.814, 0.124, -Z, (0.644, 0.918, 0.964, 0.977))
    b.panel(H, [0, 4.609, -6.31], 1.72, 0.129, Z, (0.644, 0.918, 0.964, 0.977))


def build(size=1536):
    """Generate an importable binary glTF with two deterministic texture sets."""
    if size not in (1024, 1536):
        raise ValueError("SABLE map size must be 1024 or 1536")
    b = Vessel()
    hull(b)
    cabin(b)
    bridge(b)
    mast(b)
    equipment(b)
    forecastle(b)
    telegraph(b)
    towing(b)
    fittings(b)
    running_gear(b)
    markings(b)
    return glb(b.parts, {H: channels(*hull_maps(size)), F: channels(*equipment_maps(size))})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--size", type=int, choices=[1024, 1536], default=1536)
    args = parser.parse_args()
    args.output.write_bytes(build(args.size))
