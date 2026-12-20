"""An original arts hall, stepped plaza and three-piece bronze sculpture."""

import math
from itertools import pairwise

import numpy as np
from geometry import Model, place, rect


def halo(m, center, radius, tube, tilt, turn, metal):
    """Elliptical sculpture tube in an inclined vertical plane."""
    a, b = math.radians(tilt), math.radians(turn)
    u = np.array([math.cos(b), 0.0, -math.sin(b)])
    n = np.array([math.sin(b), 0.0, math.cos(b)])
    v = np.array([0.0, math.cos(a), 0.0]) + n * math.sin(a)
    k = np.cross(u, v)
    angles = np.linspace(0, math.tau, 53)
    span = np.cos(angles)[:, None] * u + np.sin(angles)[:, None] * v
    rings = []
    for t in np.linspace(0, math.tau, 11):
        rings.append(
            center
            + span * (radius + tube * math.cos(t))
            + k * (0.76 * tube * math.sin(t))
        )
    for r, s in pairwise(rings):
        for i in range(len(r) - 1):
            m.polygon((r[i], r[i + 1], s[i + 1], s[i]), metal)


def letters(m, x, y, z, scale, mat):
    """Individual metal strokes for the hall's short name."""
    letter = Model()
    for a, b in [
        ((0.0, 0.0), (0.64, 1.65)),
        ((0.64, 1.65), (1.28, 0.0)),
        ((0.23, 0.54), (1.05, 0.54)),
        ((1.73, 0.0), (1.73, 1.63)),
        ((1.73, 1.63), (2.47, 1.63)),
        ((2.47, 1.63), (2.8, 1.39)),
        ((2.8, 1.39), (2.8, 1.0)),
        ((2.8, 1.0), (2.46, 0.75)),
        ((2.46, 0.75), (1.73, 0.75)),
        ((2.3, 0.73), (2.92, 0.0)),
        ((4.65, 0.18), (4.36, 0.0)),
        ((4.36, 0.0), (3.84, 0.0)),
        ((3.84, 0.0), (3.49, 0.33)),
        ((3.49, 0.33), (3.49, 1.28)),
        ((3.49, 1.28), (3.84, 1.64)),
        ((3.84, 1.64), (4.37, 1.64)),
        ((4.37, 1.64), (4.65, 1.46)),
    ]:
        letter.beam((*a, 0), (*b, 0), 0.122, mat, 0.163)
    m.transform(letter, (x, y, z), scale=(scale, scale, scale))


def hall(cook, m):
    b = Model()
    copper = m.solid("ce632f", 0.32, 0.68)
    gold = m.solid("d5ab61", 0.23, 0.69)
    oak = m.solid("ab6443", 0.48, 0.21)
    slate = m.solid("273a3d", 0.152, 0.49)
    strip = m.solid("ffcd82", 0.35, 0.2, 2.1)

    # The forecourt descends to the avenue via seven broad stone steps.
    b.box(0, 0.054, 0, 37.78, 0.108, 40.5, m.trims[4], bottom=False)
    for i in range(7):
        height = 0.165 * (i + 1)
        depth = 35.9 - 0.423 * i
        b.box(
            0,
            0.096 + height / 2,
            -19.95 + depth / 2,
            36.98,
            height,
            depth,
            m.trims[1],
            bottom=False,
        )
        b.box(
            0,
            0.068 + height,
            -19.96 + depth,
            37.06,
            0.08,
            0.096,
            m.trims[4],
            bottom=False,
        )
    b.ground(0, -3.3, 36.91, 33, 1.272, m.wetstone)
    for x in [-17.2, -4.0, 4.0, 17.2]:
        b.beam((x, 0.97, 16.01), (x, 2.21, 12.79), 0.075, m.brass)
        for y, z in [(0.22, 16.0), (1.23, 12.81)]:
            b.box(x, y + 0.45, z, 0.057, 0.98, 0.061, m.iron)
    for s in [-1, 1]:
        for i in range(4):
            x = s * (6.55 + i * 2.7)
            b.box(x, 0.57, 17.92, 0.293, 0.94, 0.303, m.iron)
            b.box(x, 0.984, 17.92, 0.321, 0.176, 0.328, strip)
            b.box(x, 1.105, 17.92, 0.34, 0.087, 0.34, m.frame)

    # Glass foyer and a separate, faceted curtain wall. The mullions stand
    # off the glazing to pick up grazing highlights and cast narrow shadows.
    b.box(0, 7.53, -9.41, 33.64, 12.54, 20.56, m.store)
    b.box(0, 4.59, 0.897, 34.12, 6.51, 0.546, m.glazing)
    for i in range(-10, 11):
        x = i * 1.67
        b.box(x, 4.44, 1.217, 0.092, 6.34, 0.235, m.inox)
        if i % 2 == 0:
            b.box(x + 0.135, 4.43, 1.27, 0.043, 6.08, 0.044, strip)
    for y in [4.19, 6.46]:
        b.box(0, y, 1.298, 33.63, 0.127, 0.148, m.steel)
    for x in [-3.6, 0.0, 3.6]:
        b.box(x, 2.977, 1.57, 3.38, 3.48, 0.69, m.iron)
        b.box(x, 2.743, 1.944, 3.18, 2.92, 0.174, m.store)
        for sign in (-1, 1):
            b.box(x + 0.144 * sign, 2.66, 2.057, 0.042, 1.31, 0.086, m.brass)
    b.box(0, 5.067, 3.02, 13.16, 0.43, 4.45, m.copper)
    b.box(0, 5.011, 5.267, 13.12, 0.071, 0.122, m.brass)
    letters(b, -2.0, 5.36, 4.862, 0.844, strip)
    for s in [-1, 1]:
        for i in range(3):
            x = s * (8.61 + 2.86 * i)
            b.box(x, 3.666, 1.335, 2.335, 4.432, 0.158, m.frame)
            art = rect((0.25 * ((i + int(s < 0)) % 4) + 0.007, 0.511, 0.236, 0.48))
            b.front(x, 3.677, 1.48, 2.186, 4.266, m.printed, art)
        for z in np.arange(-18.5, 2.0, 1.5):
            b.box(s * 17.32, 10.36, z, 1.426, 18.3, 0.273, m.aged)
            b.box(s * 18.064, 10.5, z, 0.084, 17.76, 0.17, m.brass)
            if int(z) % 4 == 0:
                b.box(s * 18.067, 5.37, z + 0.316, 0.079, 7.43, 0.074, strip)

    # The balcony and roof follow the same elliptical curve. Each bay has
    # its own orientation, including its sunbreaks and the brass drip edge.
    angles = np.linspace(-math.pi / 2, math.pi / 2, 45)

    def pt(i):
        return np.array(
            [17.94 * math.sin(angles[i]), 0, 1.06 + 5.88 * math.cos(angles[i])]
        )

    b.box(0, 13.26, -9.034, 35.87, 11.38, 20.52, m.copper)
    b.box(0, 18.924, -9.242, 36.92, 1.137, 21.3, m.trims[1])
    b.box(0, 19.624, -9.214, 37.16, 0.257, 21.51, m.aged)
    for k in range(len(angles) - 1):
        a, c = pt(k), pt(k + 1)
        span = c - a
        width = np.linalg.norm(span)
        center = (a + c) * 0.5
        angle = math.degrees(math.atan2(-span[2], span[0]))
        f = Model()
        f.front(
            0,
            12.965,
            0,
            width + 0.046,
            11.87,
            m.glass[2],
            (k / 12, 0.05, 0.08334, 0.512),
        )
        for y in [7.28, 18.98]:
            f.box(0, y, -0.15, width + 0.083, 1.024, 2.06, slate)
            f.box(0, y - 0.311, 0.936, width + 0.08, 0.143, 0.151, m.brass)
            f.box(0, y - 0.425, 0.784, width + 0.03, 0.062, 0.197, strip)
        f.box(0, 19.629, 0.061, width + 0.081, 0.259, 1.997, m.aged)
        f.box(0, 12.963, 0.317, 0.147, 10.84, 0.821, oak)
        f.box(0, 12.963, 0.748, 0.149, 10.796, 0.069, copper)
        if k % 4 == 0:
            f.box(0, 12.79, 0.786, 0.064, 10.46, 0.057, strip)
        b.transform(f, center, angle=angle)
        for y, material in [(19.785, m.tar), (6.722, m.aged)]:
            start, end = (c, a) if y < 10 else (a, c)
            # A narrow fourth edge at the fan root avoids a degenerate tangent.
            b.ground(center[0], 0.557, width, 0.62, y, material)
            b.polygon(
                (
                    start + [0, y, 0],
                    end + [0, y, 0],
                    end * [1, 0, 0] + [0, y, -0.62],
                    start * [1, 0, 0] + [0, y, -0.62],
                ),
                material,
            )
    for s in (-1, 1):
        for x in [6.82, 16.28]:
            b.box(x * s, 4.01, 4.33, 0.397, 5.54, 0.421, m.brass)
            b.beam((x * s, 5.4, 4.33), (x * s, 6.97, 6.0), 0.19, m.brass)
    # Bronze kinetic sculpture on a raised pool.
    b.lathe(10.27, 9.46, [(1.28, 3.34), (1.852, 3.34), (1.92, 3.42)], m.trims[3], 28)
    b.lathe(10.27, 9.46, [(1.93, 3.18), (1.97, 3.18)], slate, 28)
    b.lathe(10.27, 9.46, [(1.96, 1.4), (2.43, 0.97), (2.64, 0.72)], m.iron, 16)
    halo(b, [10.27, 5.79, 9.46], 3.48, 0.295, -15, -28, copper)
    halo(b, [10.27, 5.79, 9.46], 2.958, 0.254, 28, 21, gold)
    halo(b, [10.27, 5.79, 9.46], 2.424, 0.253, 8, 56, copper)
    for x in [-15.5, -11.0, -6.5]:
        b.box(x, 1.536, 9.2, 3.39, 0.559, 0.907, m.trims[3])
        for z in [8.91, 9.2, 9.49]:
            b.box(x, 1.895, z, 3.69, 0.176, 0.238, oak)
    ids = b.bake(cook)
    p = Model()
    p.box(0, -0.458, 0, 0.98, 0.081, 0.978, m.trims[4])
    p.box(0, -0.019, -0.133, 0.94, 0.941, 0.646, m.copper)
    cook.use_silhouette(ids, p.proxy(cook))
    return ids


def gathering(cook, people):
    """Groups on the raised terrace and plaza, facing one another."""
    for i, (x, z) in enumerate(
        [(7.2, -9.0), (12.0, -8.74), (10.2, -1.0), (16.76, -4.2), (9.1, 14.4)]
    ):
        for j in range(2 + i % 2):
            a = math.tau * j / (2 + i % 2) + i * 1.59
            y = 0.108 if x > 16.5 else 1.277
            place(
                cook,
                people[(i * 3 + j) % len(people)],
                44.6 - x - 0.688 * math.sin(a),
                0.205 + y,
                38.65 + z + 0.688 * math.cos(a),
                -math.degrees(a),
            )
