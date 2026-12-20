"""Indexed architectural meshes. Metres, Y up. Facades look down local +Z."""

import math
from itertools import pairwise

import numpy as np

from tools.surface_cook import normalize, vertices

XX = np.array([1.0, 0.0, 0.0])
YY = np.array([0.0, 1.0, 0.0])
ZZ = np.array([0.0, 0.0, 1.0])
FACE = np.array([[0, 1, 2], [0, 2, 3]], dtype=np.uint32)
UV = np.array([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
QUAD = np.array([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]])


def yaw(degrees):
    r = math.radians(degrees)
    s, c = math.sin(r), math.cos(r)
    return np.array([[c, 0, s], [0.0, 1.0, 0.0], [-s, 0, c]])


def place(cook, models, x, y, z, turn=0, scale=(1.0, 1.0, 1.0), tint=1.0, ao=1.0):
    r = math.radians(turn) / 2
    cook.place(models, [x, y, z], [0, math.sin(r), 0, math.cos(r)], scale, tint, ao)


def unit(x):
    return x / max(float(np.linalg.norm(x)), 1.0e-10)


def rect(tile):
    """Image atlas coordinates measured from the top left. A quad starts bottom left."""
    u, v, w, h = tile
    return (u, v + h, w, -h)


class Model:
    def __init__(self):
        self.items = []

    def transform(self, model, origin=(0.0, 0.0, 0.0), angle=0, scale=(1.0, 1.0, 1.0)):
        matrix = yaw(angle) * scale
        for p, uv, m in model.items:
            self.items.append((np.asarray(p) @ matrix.T + origin, uv, m))

    def polygon(self, pts, mat, uv=(0.0, 0.0, 1.0, 1.0)):
        self.items.append((pts, uv, mat))

    def panel(self, center, width, height, mat, uv=(0.0, 0.0, 1.0, 1.0)):
        self.polygon(np.asarray(center) + QUAD @ np.asarray([width, height]), mat, uv)

    def front(self, x, y, z, w, h, mat, uv=(0.0, 0.0, 1.0, 1.0)):
        self.polygon(
            (
                (x - w * 0.5, y - h * 0.5, z),
                (x + w * 0.5, y - h * 0.5, z),
                (x + w * 0.5, y + h * 0.5, z),
                (x - w * 0.5, y + h * 0.5, z),
            ),
            mat,
            uv,
        )

    def ground(self, x, z, w, d, y, mat, uv=None):
        self.polygon(
            (
                (x - w * 0.5, y, z + d * 0.5),
                (x + w * 0.5, y, z + d * 0.5),
                (x + w * 0.5, y, z - d * 0.5),
                (x - w * 0.5, y, z - d * 0.5),
            ),
            mat,
            uv if uv is not None else (x - w * 0.5, -z - d * 0.5, w, d),
        )

    def box(self, x, y, z, w, h, d, mat, *, back=True, bottom=True, unit_uv=False):
        a, b = x - w * 0.5, x + w * 0.5
        c, e = y - h * 0.5, y + h * 0.5
        f, g = z - d * 0.5, z + d * 0.5
        uv = (0.0, 0.0, 1.0, 1.0) if unit_uv else None
        self.polygon(
            ((a, c, g), (b, c, g), (b, e, g), (a, e, g)), mat, uv or (a, c, w, h)
        )
        self.polygon(
            ((b, c, g), (b, c, f), (b, e, f), (b, e, g)), mat, uv or (-g, c, d, h)
        )
        if back:
            self.polygon(
                ((b, c, f), (a, c, f), (a, e, f), (b, e, f)), mat, uv or (-b, c, w, h)
            )
        self.polygon(
            ((a, c, f), (a, c, g), (a, e, g), (a, e, f)), mat, uv or (f, c, d, h)
        )
        self.ground(x, z, w, d, e, mat, uv)
        if bottom:
            self.polygon(
                ((a, c, f), (b, c, f), (b, c, g), (a, c, g)), mat, uv or (a, f, w, d)
            )

    def beam(self, a, b, thickness, mat, depth=None):
        a, b = np.asarray(a), np.asarray(b)
        along = b - a
        t = unit(
            np.cross(along, ZZ if abs(along[2]) < 0.91 * np.linalg.norm(along) else XX)
        )
        u = unit(np.cross(t, along)) * (depth or thickness)
        t *= thickness
        for direction in [-1, 1]:
            self.panel((a + b + direction * u) * 0.5, t * direction, along, mat)
            self.panel((a + b + direction * t) * 0.5, -u * direction, along, mat)
            self.panel((a + b + direction * along) * 0.5, u * direction, t, mat)

    def lathe(self, x, z, profile, mat, n=10, *, axis=1, phase=0, endcaps=True):
        """Generate a turned form from (height, radius) rings."""
        theta = np.arange(n + 1) * (math.tau / n) + phase
        rings = [
            np.column_stack(
                (x + r * np.cos(theta), np.full(n + 1, y), z - r * np.sin(theta))
            )
            for y, r in profile
        ]
        if axis != 1:
            for ring in rings:
                ring[:, [1, axis]] = ring[:, [axis, 1]]
                ring[:, axis] *= -1
        for k, (lower, upper) in enumerate(pairwise(rings)):
            material = mat[k] if isinstance(mat, (list, tuple)) else mat
            for i in range(n):
                self.polygon(
                    (lower[i], lower[i + 1], upper[i + 1], upper[i]),
                    material,
                    (i / n, 0, 1 / n, 1.0),
                )
        if endcaps:
            for ring, rev in [(rings[0], True), (rings[-1], False)]:
                if rev:
                    ring = ring[::-1]
                for i in range(1, n - 1, 2):
                    self.polygon(
                        (ring[0], ring[i], ring[i + 1], ring[min(n - 1, i + 2)]),
                        mat[0 if rev else -1]
                        if isinstance(mat, (list, tuple))
                        else mat,
                    )

    def arrays(self):
        points, transforms, materials = zip(*self.items)
        points = np.asarray(points, np.float64)
        mapping = np.asarray(transforms, np.float64)
        uv = mapping[:, None, :2] + UV[None, :, :] * mapping[:, None, 2:]
        tangent = normalize(points[:, 1] - points[:, 0])
        normal = normalize(np.cross(tangent, points[:, 2] - points[:, 0]))
        if np.any(np.linalg.norm(normal, axis=1) < 0.9):
            i = np.where(np.linalg.norm(normal, axis=1) < 0.9)[0][0]
            raise ValueError(f"Collapsed face {i} at {points[i]}")
        tangent = np.column_stack(
            (
                tangent * np.sign(mapping[:, 2:3]),
                -np.sign(mapping[:, 2] * mapping[:, 3]),
            )
        )
        # Convert once per mesh. Compute a signed tangent angle for all faces in one pass.
        raw = {
            "POSITION": points.reshape(-1, 3),
            "NORMAL": normal.repeat(4, axis=0),
            "TANGENT": tangent.repeat(4, axis=0),
            "TEXCOORD_0": uv.reshape(-1, 2),
        }
        ix = (4 * np.arange(len(points))[:, None, None] + FACE).reshape(-1, 3)
        v, ix = vertices(raw, ix, 0)
        ids, local = np.unique(materials, return_inverse=True)
        v[:, 11] = 32 + local.repeat(4)
        return v, ix, ids.tolist()

    def bake(self, cook):
        return cook.model(*self.arrays())

    def proxy(self, cook):
        v, ix, real = self.arrays()
        for i, m in enumerate(real):
            which = v[:, 11] == 32 + i
            color = cook.materials[m]
            if color[3] < 0:
                v[which, 8:11] = color[:3]
                v[which, 11] = 0
            else:
                # Translate local indices only after collecting them all.
                v[which, 11] = -32 - m
        v[:, 11] = np.abs(v[:, 11])
        return cook.silhouette(v, ix)
