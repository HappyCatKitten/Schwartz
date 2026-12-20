"""Cross streets, storefront pavement and the paired carriageways of King Avenue."""

import math

import numpy as np
from geometry import Model, place, rect

STEP = 120.0
ROAD = 10.5
CENTRAL = 20.5


def island(m, mat, x0, x1, z0, z1, y, corner, curb):
    """Raised pavement with bevelled corners, inset curb and dark reveals."""
    r = corner
    points = np.array(
        [
            (x0 + r, z0),
            (x1 - r, z0),
            (x1, z0 + r),
            (x1, z1 - r),
            (x1 - r, z1),
            (x0 + r, z1),
            (x0, z1 - r),
            (x0, z0 + r),
        ],
        float,
    )
    mid = np.mean(points, axis=0)

    def ring(inset, top):
        out = points + np.sign(mid - points) * inset
        return np.column_stack((out[:, 0], np.full(8, top), out[:, 1]))

    a, b, c = ring(0, -0.045), ring(0.028, y - 0.025), ring(0.26, y)
    for i in range(8):
        j = (i + 1) % 8
        length = np.linalg.norm(points[j] - points[i])
        m.polygon((a[j], a[i], b[i], b[j]), curb, (0.0, 0.0, length, 0.24))
        m.polygon((b[j], b[i], c[i], c[j]), curb, (0.0, 0.0, length, 0.25))
    m.ground(mid[0], mid[1], x1 - x0 - 2 * r - 0.52, z1 - z0 - 0.52, y, mat)
    for s in (-1, 1):
        x = x0 if s < 0 else x1
        p = x - s * (r + 0.26)
        q = x - s * 0.26
        deep = (z1 - z0) - 2 * r - 0.52
        m.polygon(
            (
                (p, y, z1 - 0.26),
                (p, y, z0 + 0.26),
                (q, y, mid[1] - deep / 2),
                (q, y, mid[1] + deep / 2),
            )
            if s < 0
            else (
                (p, y, z0 + 0.26),
                (p, y, z1 - 0.26),
                (q, y, mid[1] + deep / 2),
                (q, y, mid[1] - deep / 2),
            ),
            mat,
            (0.0, 0.0, z1 - z0, r),
        )


def block(cook, mats, main):
    m = Model()
    m.ground(0, 0, STEP, STEP, 0, mats.asphalt, (-60, -60, 120, 120))
    edge = CENTRAL if main else ROAD
    x0 = edge - 60
    island(m, mats.paver, x0, 49.5, -49.5, 49.5, 0.205, 2.1, mats.curb)
    if main:
        island(m, mats.wetstone, -60.0, -56.9, -45.0, 45.0, 0.224, 0.85, mats.curb)
    half = Model()
    # Streets perpendicular to King Avenue. The paint ends at the zebra crossings.
    inner = edge + 7.6
    extent = 120 - ROAD - 7.6 - inner
    x = (inner + extent * 0.5) - 60
    for s in (-1, 1):
        half.ground(x, s * 59.76, extent, 0.117, 0.009, mats.gold)
        half.ground(x, s * 52.58, extent, 0.13, 0.01, mats.stripe)
        for k in range(8):
            half.ground(x + (k - 3.5) * 9, s * 56.1, 3.8, 0.14, 0.012, mats.stripe)
        for k in range(9):
            half.ground(
                x0 + 2.56, s * (50.72 + k * 1.065), 3.7, 0.52, 0.011, mats.stripe
            )
            half.ground(46.91, s * (50.72 + k * 1.065), 3.7, 0.52, 0.011, mats.stripe)
        half.ground(x0 + 5.44, s * 55.01, 0.31, 8.7, 0.012, mats.stripe)
        half.ground(44.24, s * 55.01, 0.31, 8.7, 0.012, mats.stripe)
    for s in (-1, 1):
        big = main and s < 0
        outer = CENTRAL if big else ROAD
        for offset in [3.48, 17.33] if big else [0.26, 7.44]:
            half.ground(
                s * (60 - offset),
                0,
                0.155,
                83,
                0.011,
                mats.gold if offset < 4 else mats.stripe,
            )
        for offset in [6.98, 10.43, 13.89] if big else [3.9]:
            for k in range(9):
                half.ground(
                    s * (60 - offset), -36 + k * 9, 0.132, 3.8, 0.01, mats.stripe
                )
        for end in (-1, 1):
            for k in range(18 if big else 9):
                half.ground(
                    s * (60 - outer + 1.02 + k * 1.074),
                    end * 46.34,
                    0.57,
                    3.85,
                    0.012,
                    mats.stripe,
                )
        lane = 17.36 - 3.48 if big else 7.33
        half.ground(
            s * (60 - outer + 3.16 + lane / 2),
            -s * 43.11,
            lane,
            0.47,
            0.014,
            mats.stripe,
        )
        for j in range(7):
            half.ground(
                s * (60 - outer + 2.03), j * 12 - 36, 2.05, 0.129, 0.012, mats.stripe
            )
        for along in (-31.0, 34.0):
            a = s * (60 - outer + 1.18)
            half.ground(a, along, 0.49, 0.79, 0.01, mats.drain)
            for k in range(6):
                half.ground(a, along + (k - 2.5) * 0.11, 0.48, 0.034, 0.014, mats.steel)
    if main:
        for i in range(4):
            arrow = Model()
            arrow.ground(0, 0, 0.26, 3.2, 0.013, mats.stripe)
            arrow.polygon(
                (
                    (-0.76, 0.013, -1.03),
                    (0.76, 0.013, -1.03),
                    (0.02, 0.013, -2.61),
                    (-0.02, 0.013, -2.61),
                ),
                mats.stripe,
            )
            half.transform(arrow, (-54.79 + 3.45 * i, 0, -34.7))
        for i in (-1, 1):
            half.ground(-58.38, i * 37, 2.18, 13, 0.236, mats.wetstone)
    m.transform(half)
    ids = m.bake(cook)
    p = Model()
    p.ground(0, 0, 1.0, 1.0, -0.328, mats.asphalt, (-60, -60, 120, 120))
    p.box(
        (edge - 10.5) / 240,
        0.01,
        0,
        (120 - ROAD - edge) / 120,
        0.86,
        0.825,
        mats.trims[1],
    )
    cook.use_silhouette(ids, p.proxy(cook))
    return ids


def ironwork(cook, mats):
    m = Model()
    m.lathe(
        0,
        0,
        [
            (0, 0.33),
            (0.21, 0.33),
            (0.26, 0.26),
            (1.2, 0.22),
            (1.48, 0.167),
            (1.62, 0.178),
            (1.72, 0.119),
            (6.09, 0.096),
            (6.19, 0.17),
            (6.35, 0.105),
            (6.64, 0.049),
        ],
        mats.iron,
        8,
    )
    for s in (-1, 1):
        m.beam((0, 6.12, 0), (s * 1.51, 6.12, 0), 0.087, mats.iron)
        m.beam((0, 5.63, 0), (s * 0.88, 6.12, 0), 0.094, mats.iron)
        m.lathe(
            s * 1.42,
            0,
            [
                (5.19, 0.095),
                (5.27, 0.219),
                (5.64, 0.266),
                (5.69, 0.314),
                (5.75, 0.302),
                (5.97, 0.086),
                (6.12, 0.064),
            ],
            [mats.iron, mats.light, mats.brass, mats.iron, mats.iron, mats.iron],
            10,
        )
    return m.bake(cook)


def signal(cook, mats, green=True):
    m = Model()
    m.lathe(
        0,
        0,
        [(0, 0.26), (0.3, 0.27), (0.45, 0.17), (6.93, 0.11), (7.13, 0.14)],
        mats.steel,
        10,
    )
    for y in [6.11, 6.65]:
        m.box(-4.22, y, 0, 8.73, 0.112, 0.159, mats.steel)
    m.beam((0, 7.11, 0), (-6.48, 6.62, 0), 0.051, mats.steel)
    for x in (-7.92, -3.08):
        for s in (-1, 1):
            m.box(x, 5.63, s * 0.15, 0.54, 1.42, 0.27, mats.yellow)
            m.box(x, 5.63, s * 0.31, 0.443, 1.36, 0.11, mats.black)
            for k in range(3):
                y = 6.01 - k * 0.4
                lit = (
                    mats.go
                    if green and k == 2
                    else mats.stop
                    if not green and k == 0
                    else mats.iron
                )
                m.box(x, y + 0.164, s * 0.48, 0.346, 0.068, 0.25, mats.black)
                m.box(x, y, s * 0.39, 0.242, 0.236, 0.062, lit)
    m.box(-1.32, 4.76, 0.02, 2.78, 0.63, 0.156, mats.iron)
    m.front(
        -1.32,
        4.76,
        0.12,
        2.72,
        0.596,
        mats.sign,
        rect(mats.labels["WILLOW ST" if green else "CANAL ST"]),
    )
    m.box(0, 2.66, 0, 0.59, 0.63, 0.56, mats.black)
    m.front(0, 2.68, 0.301, 0.28, 0.16, mats.stop)
    return m.bake(cook)


def gantry(cook, mats):
    g = Model()
    g.lathe(0, 0, [(0, 0.57), (0.72, 0.58), (0.9, 0.226), (7.82, 0.18)], mats.steel, 12)
    for z in (-0.39, 0.39):
        for y in (6.09, 7.5):
            g.box(-8.9, y, z, 18.3, 0.135, 0.13, mats.steel)
        for i in range(18):
            y1, y2 = (6.1, 7.5) if i % 2 else (7.5, 6.1)
            g.beam((-i, y1, z), (-i - 1, y2, z), 0.075, mats.steel)
    g.lathe(
        -18, 0, [(0, 0.46), (0.5, 0.46), (0.84, 0.24), (7.84, 0.175)], mats.steel, 10
    )
    for x, label in [(-5.41, "EXCHANGE"), (-12.72, "HARBOUR")]:
        g.box(x, 6.93, 0.48, 6.53, 2.5, 0.19, mats.frame)
        g.front(x, 6.93, 0.60, 6.42, 2.41, mats.sign, rect(mats.labels[label]))
        g.box(x, 5.76, 0.91, 6.51, 0.07, 1.11, mats.iron)
        for t in (-1.8, 1.8):
            g.box(x + t, 5.88, 1.35, 0.86, 0.19, 0.28, mats.steel)
            g.box(x + t, 6.0, 1.35, 0.76, 0.038, 0.24, mats.daylamp)
    return g.bake(cook)


def plant(cook, mats, seed):
    r = np.random.default_rng(seed * 1442 + 37)
    m = Model()
    m.lathe(
        0,
        0,
        [(0, 0.224), (0.58, 0.186), (2.68, 0.146), (4.13, 0.078), (6.34, 0.034)],
        mats.bark,
        7,
    )
    for k in range(11):
        a = k * 2.39
        y = r.uniform(2.42, 4.49)
        pt = [
            math.cos(a) * r.uniform(1.05, 2.1),
            y + r.uniform(1.62, 2.65),
            math.sin(a) * r.uniform(1.0, 2.0),
        ]
        m.beam([0, y, 0], pt, 0.074, mats.bark)
        for j in range(6):
            pos = np.array(pt) + r.uniform(-0.88, 0.88, 3)
            d = a + r.uniform(-1.6, 1.6)
            width = np.array([math.cos(d), 0.0, math.sin(d)]) * r.uniform(1.4, 2.9)
            height = np.array(
                [
                    -math.sin(d) * r.uniform(-0.75, 0.75),
                    r.uniform(0.7, 1.65),
                    math.cos(d) * r.uniform(-0.8, 0.8),
                ]
            )
            leaf = mats.leaves[seed % 3]
            m.panel(pos, width, height, leaf)
            m.panel(pos, -width, height, leaf)
    return m.bake(cook)


def street_objects(cook, mats, rows):
    lamp = ironwork(cook, mats)
    trees = [plant(cook, mats, i) for i in range(3)]
    lights = [signal(cook, mats, flag) for flag in [False, True]]
    signs = gantry(cook, mats)
    rng = np.random.default_rng(832)
    slim = Model()
    slim.box(0, 0, 0, 0.044, 0.98, 0.08, mats.iron)
    pole = slim.proxy(cook)
    for ids in [lamp, signs, *lights, *trees]:
        cook.use_silhouette(ids, pole)
    for j in rows:
        center = (j + 0.5) * STEP
        for z in (-38.0, -12.5, 12.5, 38.0):
            place(cook, lamp, 0, 0.22, center + z)
        for s in (-1, 1):
            angle = 0 if s > 0 else 180
            place(cook, lights[1], s * 21.62, 0.2, center - s * 46.28, angle)
            place(cook, lights[0], s * 24.0, 0.2, center + s * 48.0, angle + 90)
            for k in [-36, -11, 13, 35]:
                place(
                    cook,
                    lamp,
                    21.36 * s,
                    0.2,
                    center + k,
                    angle + 90,
                    scale=(0.88, 0.88, 0.88),
                )
            for k in [-38, -20, -4, 19, 37]:
                if rng.random() < 0.14:
                    continue
                scale = rng.uniform(0.68, 1.14)
                z = k + rng.uniform(-3.0, 3.0)
                if abs(z - 5.25 * s) < 4.0:
                    z -= 6.0
                place(
                    cook,
                    trees[int(rng.integers(3))],
                    22.61 * s,
                    0.21,
                    center + z,
                    rng.uniform(0.0, 360.0),
                    scale=(scale, scale, scale),
                    tint=rng.uniform(0.88, 1.34),
                )
    for i in [-2, 0, 2]:
        if i in rows:
            place(cook, signs, 21.01, 0.21, STEP * (i + 0.22))


def advertising(cook, m):
    b = Model()
    b.box(0, 6.65, 0, 15.0, 7.53, 0.39, m.frame)
    b.front(0, 6.65, 0.21, 14.73, 7.29, m.printed, rect((0.012, 0.013, 0.976, 0.474)))
    for i in range(-2, 3):
        x = i * 3.25
        b.box(x, 5.25, -0.28, 0.29, 10.48, 0.33, m.iron)
        b.beam((x, 9.76, -0.28), (x, 0.08, -4.41), 0.227, m.iron)
        b.beam((x, 4.1, -0.28), (x, 0.08, -4.41), 0.109, m.steel)
        b.box(x, 2.88, 1.26, 0.24, 0.17, 3.37, m.steel)
        b.box(x, 3.19, 2.71, 1.51, 0.39, 0.61, m.frame)
        b.box(x, 3.415, 2.7, 1.37, 0.094, 0.515, m.daylamp)
    b.box(0, 2.921, 0.94, 15.08, 0.129, 1.62, m.iron)
    return b.bake(cook)


def shelter(cook, m, variant):
    b = Model()
    for x in (-2.43, 0.0, 2.43):
        b.box(x, 1.53, -0.69, 0.097, 3.06, 0.112, m.steel)
        b.box(x, 2.87, 0, 0.108, 0.11, 1.98, m.frame)
    b.box(0, 3.036, 0, 5.69, 0.249, 2.15, m.iron)
    b.box(0, 3.125, 0, 5.71, 0.085, 2.18, m.steel)
    b.box(0, 2.935, 1.064, 5.68, 0.083, 0.073, m.orange)
    b.box(0, 2.855, 0.354, 4.03, 0.099, 0.141, m.daylamp)
    b.box(0, 1.483, -0.732, 4.87, 2.58, 0.056, m.glazing)
    b.box(0, 0.558, -0.32, 3.86, 0.089, 0.51, m.aged)
    for x in [-1.52, 1.52]:
        b.box(x, 0.262, -0.32, 0.104, 0.534, 0.43, m.frame)
    case = Model()
    case.box(0, 1.421, 0, 1.347, 2.642, 0.204, m.black)
    for s in (-1, 1):
        poster = Model()
        idx = (variant + int(s < 0)) % 4
        poster.front(
            0,
            1.436,
            0.115,
            1.187,
            2.38,
            m.printed,
            rect((0.25 * idx + 0.008, 0.509, 0.234, 0.482)),
        )
        case.transform(poster, angle=0 if s == 1 else 180)
    b.transform(case, (2.409, 0, 0.063), 90)
    return b.bake(cook)


def street_life(cook, m, rows):
    stops = [shelter(cook, m, i) for i in (0, 2)]
    for j in rows:
        center = (j + 0.5) * STEP
        for sign in (-1, 1):
            place(
                cook,
                stops[(j + int(sign > 0)) % 2],
                22.085 * sign,
                0.205,
                center + 5.25 * sign,
                -90 * sign,
            )
            if j % 2 == 0:
                place(
                    cook,
                    stops[(j + int(sign < 0)) % 2],
                    22.085 * sign,
                    0.205,
                    center - 30.65 * sign,
                    -90 * sign,
                )
