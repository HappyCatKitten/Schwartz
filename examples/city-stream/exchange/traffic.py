"""Independently modelled vehicles and pavement objects. Local heading is negative Z."""

import math

import numpy as np
from arts import gathering
from geometry import Model, place
from street import STEP


def shell(w, a, b, y, roundness=1.0):
    """Horizontal body section with continuously receding front and rear corners."""
    s = roundness
    return np.array(
        [
            (w, y, a + 0.35 * s),
            (0.932 * w, y, a + 0.09 * s),
            (0.72 * w, y, a + 0.016 * s),
            (0, y, a),
            (-0.72 * w, y, a + 0.016 * s),
            (-0.932 * w, y, a + 0.09 * s),
            (-w, y, a + 0.35 * s),
            (-w, y, b - 0.36 * s),
            (-0.92 * w, y, b - 0.09 * s),
            (-0.70 * w, y, b - 0.02 * s),
            (0, y, b),
            (0.70 * w, y, b - 0.02 * s),
            (0.92 * w, y, b - 0.09 * s),
            (w, y, b - 0.36 * s),
        ]
    )


def skin(m, rings, materials):
    for lower, upper, mat in zip(rings, rings[1:], materials):
        for i in range(len(lower)):
            j = (i + 1) % len(lower)
            m.polygon(
                (lower[i], lower[j], upper[j], upper[i]),
                mat[i] if isinstance(mat, list) else mat,
            )
    for k in range(7):
        a, b = rings[-1], len(rings[-1])
        mid = np.mean(a, axis=0)
        m.polygon(
            (mid, a[k * 2], a[(k * 2 + 1) % b], a[(k * 2 + 2) % b]), materials[-1]
        )


def wheel(m, mat, s, z, x, r):
    cx = s * x
    # Steering axis in X. Rounded treads and a recessed five-spoke rim.
    m.lathe(
        r,
        z,
        [
            (-cx - 0.123, r * 0.81),
            (-cx - 0.092, r),
            (-cx + 0.092, r),
            (-cx + 0.123, r * 0.81),
        ],
        mat.black,
        14,
        axis=0,
    )
    hub = cx + s * 0.131
    m.lathe(
        r,
        z,
        [(-hub - 0.014, r * 0.66), (-hub + 0.014, r * 0.66)],
        mat.steel,
        14,
        axis=0,
    )
    hub += s * 0.019
    m.lathe(
        r, z, [(-hub - 0.01, r * 0.51), (-hub + 0.01, r * 0.51)], mat.iron, 12, axis=0
    )
    for i in range(5):
        a = i * math.tau / 5
        u = r * np.array([0, math.cos(a), math.sin(a)])
        c = np.array([hub + 0.015 * s, r, z])
        m.panel(
            c + u * 0.285,
            u * 0.66,
            [0, -s * 0.039 * math.sin(a), s * 0.039 * math.cos(a)],
            mat.inox,
        )


def arch(m, mat, s, z, w, r, paint):
    # Recessed liner and folded painted lip around the upper tyre.
    def point(a, radius, depth):
        return (s * (w + depth), r + math.cos(a) * radius, z + math.sin(a) * radius)

    for k in range(-5, 5):
        a, b = k * 0.34, (k + 1) * 0.34
        for inside, outside, d1, d2, tint in [
            (0.89, 1.116, 0.013, 0.024, mat.black),
            (1.116, 1.177, 0.024, -0.009, paint),
        ]:
            p = [
                point(a, inside * r, d1),
                point(a, outside * r, d2),
                point(b, outside * r, d2),
                point(b, inside * r, d1),
            ]
            m.polygon(p if s > 0 else p[::-1], tint)


def vehicle(cook, mat, color, kind):
    # A saloon, a long roof, a tall delivery van and a cab share the rolling gear.
    m = Model()
    taxi = kind == "cab"
    wagon = kind == "estate"
    van = kind == "van"
    paint = mat.solid(color, 0.218 if not van else 0.34, 0.49 if not van else 0.24)
    w = 1.028 if van else 0.931
    a, b = (-2.64, 2.7) if van else (-2.28, 2.285 if not wagon else 2.4)
    h = 1.13 if van else 0.948 if wagon else 0.862
    r = 0.359 if van else 0.315
    skin(
        m,
        [
            shell(w * 0.94, a + 0.04, b - 0.08, 0.215),
            shell(w, a, b, 0.37),
            shell(w * 1.01, a - 0.025, b + 0.013, 0.51),
            shell(w * 0.995, a + 0.022, b - 0.02, h - 0.21),
            shell(w * 0.956, a + 0.18, b - 0.125, h - 0.047),
            shell(w * 0.93, a + 0.29, b - 0.21, h),
        ],
        [mat.black, paint, paint, paint, paint],
    )
    m.box(0, 0.27, 0, w * 1.73, 0.19, (b - a) * 0.79, mat.black)
    glass = mat.solid("202f3b", 0.103, 0.67)
    if van:
        # Bevelled box, raised roof seam, folding doors and rear lock.
        skin(
            m,
            [
                shell(0.99, -0.92, 2.669, 0.74, 0.34),
                shell(0.997, -0.92, 2.669, 1.07, 0.42),
                shell(0.97, -0.92, 2.65, 2.334, 0.48),
                shell(0.91, -0.869, 2.62, 2.409, 0.42),
                shell(0.84, -0.836, 2.59, 2.438, 0.38),
            ],
            [mat.frame, paint, paint, paint],
        )
        m.box(0, 1.492, b - 0.03, 1.927, 1.756, 0.047, mat.frame)
        m.box(0, 1.04, b + 0.045, 0.416, 0.116, 0.108, mat.black)
        m.box(0, 2.263, b + 0.031, 0.47, 0.057, 0.032, mat.red)
        m.box(0, 0.438, b + 0.048, 1.87, 0.166, 0.246, mat.black)
        m.box(0, 0.384, b + 0.171, 1.88, 0.059, 0.052, mat.steel)
        for t in [-1, 1]:
            m.box(t * 0.478, 1.49, b + 0.003, 0.915, 1.693, 0.063, paint)
            m.box(t * 0.48, 1.846, b + 0.041, 0.735, 0.604, 0.04, mat.black)
            m.box(t * 0.48, 1.838, b + 0.065, 0.69, 0.553, 0.025, glass)
            for level in [1.046, 1.96]:
                m.box(t * 0.926, level, b + 0.042, 0.128, 0.088, 0.08, mat.iron)
            m.box(t * 0.964, 1.047, b - 0.043, 0.101, 0.592, 0.113, mat.red)
            m.box(t * 0.965, 1.167, b + 0.025, 0.082, 0.117, 0.037, mat.stop)
            m.box(t * 0.998, 1.461, -1.37, 0.078, 0.405, 0.202, mat.iron)
            m.box(t * 1.087, 1.598, -1.454, 0.139, 0.287, 0.182, mat.black)
            m.box(t * 0.994, 0.945, 0.63, 0.033, 0.071, 3.82, mat.iron)
            m.box(t * 0.996, 1.48, 0.94, 0.037, 0.24, 2.39, mat.red)
            m.box(t * 0.996, 1.27, 0.94, 0.037, 0.11, 2.39, mat.iron)
    low = (-1.89, -0.84) if van else (-1.36, 2.02 if wagon else 1.65)
    high = (-1.23, -0.81) if van else (-0.57, 1.78 if wagon else 0.88)
    if van:
        m.box(0, 1.47, -1.03, 1.96, 1.14, 0.32, paint)
    roof = 2.19 if van else (1.66 if wagon else 1.45)
    skin(
        m,
        [
            shell(w * 0.945, *low, h - 0.01, 0.25 if van else 0.43),
            shell(
                w * 0.927,
                low[0] + 0.038,
                low[1] - 0.016,
                h + 0.069,
                0.26 if van else 0.42,
            ),
            shell(w * 0.79, *high, roof - 0.086, 0.22 if van else 0.41),
            shell(w * 0.76, high[0] + 0.1, high[1] - 0.1, roof - 0.02, 0.27),
            shell(w * 0.57, high[0] + 0.26, high[1] - 0.17, roof + 0.01, 0.21),
        ],
        [mat.frame, glass, paint, paint],
    )
    for s in (-1, 1):
        for z in [a + 0.851, b - 0.81]:
            wheel(m, mat, s, z, w * 0.922, r)
            arch(m, mat, s, z, w, r, paint)
        # Pillars, chrome surrounds, door pulls and mirror housings.
        if not van:
            m.beam(
                (s * w * 0.942, h, -1.25),
                (s * w * 0.794, roof - 0.061, -0.51),
                0.056,
                paint,
            )
            m.beam(
                (s * w * 0.942, h, low[1] - 0.14),
                (s * w * 0.794, roof - 0.069, high[1] - 0.08),
                0.135,
                paint,
            )
            m.beam(
                (s * w * 0.942, h, 0.184),
                (s * w * 0.794, roof - 0.055, 0.175),
                0.078,
                mat.frame,
            )
            m.box(s * w * 0.95, h + 0.021, 0.16, 0.03, 0.041, 2.62, mat.inox)
            for z in [0.07, 1.14]:
                m.box(s * w * 0.997, h - 0.123, z, 0.034, 0.056, 0.195, mat.steel)
            m.box(s * w * 0.873, 1.012, -0.824, 0.414, 0.157, 0.171, paint)
            if wagon:
                m.box(s * 0.65, roof + 0.043, 0.46, 0.046, 0.09, 1.88, mat.iron)
        if not van:
            m.box(s * w * 1.009, 0.489, 0.028, 0.034, 0.027, 2.36, mat.steel)
            m.box(s * w * 0.985, 0.296, 0.028, 0.055, 0.121, 2.123, mat.frame)
            m.box(s * w * 1.009, 0.661, 0.174, 0.017, 0.399, 0.018, mat.iron)
            m.box(s * w * 0.94, 0.413, b - 0.091, 0.085, 0.054, 0.116, mat.red)
        # Wraparound rear lenses, white reversing strip, dipped headlamps.
        m.box(s * (w - 0.315), 0.707, b - 0.029, 0.474, 0.161, 0.155, mat.red)
        m.box(s * (w - 0.316), 0.76, b + 0.052, 0.411, 0.052, 0.025, mat.stop)
        m.box(s * (w - 0.185), 0.663, b + 0.052, 0.158, 0.037, 0.033, mat.light)
        m.box(s * (w - 0.32), 0.652, a + 0.021, 0.474, 0.182, 0.123, mat.iron)
        m.box(s * (w - 0.302), 0.669, a - 0.046, 0.415, 0.081, 0.034, mat.daylamp)
        m.box(s * 0.59, 0.238, b - 0.068, 0.167, 0.112, 0.14, mat.steel)
    m.box(0, 0.548, a - 0.034, 0.775, 0.189, 0.048, mat.black)
    m.box(0, 0.415, a - 0.042, 1.20, 0.045, 0.052, mat.inox)
    for y in [0.482, 0.54, 0.598]:
        m.box(0, y, a - 0.062, 0.681, 0.019, 0.027, mat.steel)
    m.box(0, 0.635, b + 0.016, 0.418, 0.213, 0.025, mat.cream)
    m.box(0, 0.631, b + 0.033, 0.29, 0.082, 0.018, mat.iron)
    if taxi:
        m.box(0, 1.51, 0.19, 0.726, 0.129, 0.444, mat.iron)
        m.box(0, 1.61, 0.19, 0.605, 0.155, 0.31, mat.light)
        for s in [-1, 1]:
            m.box(s * w * 1.007, 0.581, -0.31, 0.04, 0.204, 0.41, mat.iron)
    return m.bake(cook)


def pedestrian(cook, mat, coat, skin_color, step):
    m = Model()
    cloth = mat.solid(coat, 0.85)
    denim = mat.solid("253040", 0.81)
    face = mat.solid(skin_color, 0.72)
    m.lathe(
        0, 0, [(0.77, 0.172), (1.2, 0.158), (1.42, 0.216), (1.485, 0.112)], cloth, 7
    )
    m.lathe(
        0,
        -0.021,
        [
            (1.465, 0.074),
            (1.524, 0.083),
            (1.586, 0.117),
            (1.703, 0.121),
            (1.766, 0.069),
        ],
        [face, face, face, mat.frame],
        8,
    )
    for s in [-1, 1]:
        m.beam(
            (s * 0.092, 0.817, 0.0),
            (s * 0.117, 0.44, -s * step * 0.66 - 0.059),
            0.148,
            denim,
        )
        m.beam(
            (s * 0.117, 0.44, -s * step * 0.66 - 0.059),
            (s * 0.126, 0.073, -s * step),
            0.122,
            denim,
        )
        m.box(s * 0.126, 0.073, -s * step - 0.048, 0.134, 0.117, 0.244, mat.black)
        m.beam(
            (s * 0.181, 1.386, 0.0),
            (s * 0.227, 1.14, 0.061 + s * step * 0.39),
            0.104,
            cloth,
        )
        m.beam(
            (s * 0.227, 1.14, 0.061 + s * step * 0.39),
            (s * 0.242, 0.891, -0.033 + s * step * 0.78),
            0.106,
            cloth,
        )
        m.box(s * 0.243, 0.844, -0.032 + s * step * 0.78, 0.081, 0.134, 0.119, face)
    return m.bake(cook)


def populate(cook, mat, rows):
    variants = [
        ("1c2831", "sedan"),
        ("bbb7ac", "sedan"),
        ("b12a1d", "sedan"),
        ("262931", "estate"),
        ("8493a3", "estate"),
        ("f6ae22", "cab"),
        ("e4dbcb", "van"),
        ("3c5669", "sedan"),
        ("635852", "estate"),
        ("e3e3da", "estate"),
        ("781f1a", "estate"),
        ("354440", "sedan"),
    ]
    cars = [vehicle(cook, mat, col, kind) for col, kind in variants]
    people = [
        pedestrian(cook, mat, coat, tone, stride)
        for coat, tone, stride in [
            ("283444", "c7815d", 0.17),
            ("714536", "975238", 0.13),
            ("353331", "dca67e", 0.05),
            ("845135", "88584a", 0.23),
            ("38403e", "f3be91", 0.21),
            ("a2a3a1", "a06d4d", 0.14),
        ]
    ]
    gathering(cook, people)
    rng = np.random.default_rng(413)
    for j in rows:
        center = (j + 0.5) * STEP
        for sign in (-1, 1):
            # Parked vehicles also keep this district's moving fleet resident.
            for k in range(14):
                if rng.random() < 0.25:
                    continue
                z = center + (k - 6.5) * 5.856 + rng.uniform(-0.23, 0.23)
                idx = (k + j * 3 + sign * 7) % len(cars)
                place(
                    cook,
                    cars[idx],
                    (19.05 + rng.uniform(-0.21, 0.2)) * sign,
                    0.0,
                    z,
                    (180 if sign < 0 else 0) + rng.uniform(-1.3, 1.3),
                    tint=rng.uniform(0.66, 1.13),
                )
            for k in range(19):
                z = center + rng.uniform(-45.0, 45.0)
                x = sign * rng.uniform(23.62, 24.27)
                size = rng.uniform(0.87, 1.11)
                place(
                    cook,
                    people[int(rng.integers(len(people)))],
                    x,
                    0.207,
                    z,
                    rng.choice([0, 180]) + rng.uniform(-19.0, 19.0),
                    scale=(size,) * 3,
                    tint=rng.uniform(0.68, 1.1),
                )
            for x in [32.0, 44.0, 52.0, 64.0, 72.0, 83.0, 95.0]:
                if rng.random() < 0.68:
                    place(
                        cook,
                        cars[int(rng.integers(len(cars)))],
                        x * sign,
                        0.0,
                        j * STEP - 8.94 * sign,
                        90 * sign + rng.uniform(-3.0, 3.0),
                    )
    if any(len(ids) != 1 for ids in cars):
        raise ValueError("A vehicle must fit in one page")
    return [int(ids[0]) for ids in cars]
