"""King Avenue elevated railway. Track beds, riveted piers and a commuter car."""

from geometry import Model, place, rect

TRACK_Y = 9.18
RAIL_Z = -120.0


def viaduct(cook, m):
    b = Model()
    b.box(0, 8.35, 0, 60, 0.62, 8.86, m.trims[3])
    for s in (-1, 1):
        for k in (-1, 1):
            b.box(0, 8.945, s * 2.08 + k * 0.754, 60, 0.27, 0.15, m.iron)
            b.box(0, 9.12, s * 2.08 + k * 0.754, 60, 0.117, 0.093, m.inox)
        b.box(0, 7.53, s * 2.07, 60, 1.31, 0.45, m.iron)
        b.box(0, 7.02, s * 2.07, 60, 0.14, 0.79, m.aged)
        for y in (7.07, 8.93, 9.58, 9.94):
            b.box(0, y, s * 4.52, 60, 0.081, 0.087, m.steel)
        b.box(0, 8.01, s * 4.5, 60, 1.62, 0.22, m.aged)
        for y in (7.24, 8.76):
            b.box(0, y, s * 4.52, 60, 0.195, 0.57, m.frame)
        for i in range(-10, 10):
            x = i * 3.0
            b.box(x, 8.51, s * 4.62, 0.11, 3.01, 0.167, m.frame)
            near, far = (7.29, 8.7) if i % 2 else (8.7, 7.29)
            b.beam((x, near, s * 4.634), (x + 3.0, far, s * 4.634), 0.12, m.iron, 0.15)
        b.box(0, 8.86, s * 3.47, 60, 0.18, 0.25, m.bark)
    for i in range(60):
        b.box(i - 29.5, 8.736, 0, 0.256, 0.172, 7.1, m.bark)
    for i in range(-6, 6):
        x = i * 5.0 + 2.5
        b.box(x, 7.59, 0, 0.342, 0.73, 8.9, m.frame)
        b.box(x, 7.16, 0, 0.499, 0.13, 9.14, m.iron)
        b.box(x, 7.0, 0, 1.43, 0.17, 0.48, m.black)
        b.box(x, 6.89, 0, 1.29, 0.08, 0.381, m.light)
    ids = b.bake(cook)
    p = Model()
    p.box(0, -0.183, 0, 1.0, 0.62, 0.98, m.aged)
    cook.use_silhouette(ids, p.proxy(cook))
    return ids


def pier(cook, m):
    p = Model()
    for y, h, w, d, mat in [
        (0.28, 0.56, 2.0, 1.43, m.trims[3]),
        (0.62, 0.19, 2.1, 1.56, m.trims[1]),
        (3.53, 5.74, 1.19, 0.96, m.trims[1]),
        (6.31, 0.56, 1.65, 7.88, m.trims[3]),
        (6.75, 0.41, 2.0, 9.67, m.trims[1]),
    ]:
        p.box(0, y, 0, w, h, d, mat)
    for s in (-1, 1):
        p.beam((0, 3.96, s * 0.1), (0, 6.34, s * 3.58), 0.68, m.trims[1], 1.29)
        p.box(0, 0.84, s * 0.76, 1.27, 0.41, 0.13, m.yellow)
    return p.bake(cook)


def carriage(cook, m):
    c = Model()
    c.box(0, 0.86, 0, 16.98, 0.49, 2.7, m.iron)
    c.box(0, 2.22, 0, 17.4, 2.47, 2.84, m.cream)
    c.box(0, 3.53, 0, 17.34, 0.26, 2.65, m.steel)
    for s in (-1, 1):
        c.box(s * 5.13, 3.76, 0, 3.07, 0.27, 1.94, m.iron)
        c.box(s * 5.13, 3.924, 0, 2.96, 0.104, 1.89, m.inox)
        c.box(s * 5.72, 0.45, 0, 3.7, 0.45, 2.12, m.black)
        c.box(s * 8.83, 1.72, 0, 0.29, 2.16, 1.18, m.black)
        for k in (-1, 1):
            c.box(s * 8.73, 2.35, k * 0.884, 0.116, 1.018, 0.788, m.glazing)
            c.box(s * 8.73, 1.58, k * 1.082, 0.159, 0.147, 0.207, m.daylamp)
            for x in (4.72, 6.82):
                # Vertical turned rings rotated to the wheel axle.
                c.lathe(
                    s * x,
                    0.364,
                    [(-k * 0.59, 0.31), (-k * 0.92, 0.31)],
                    m.iron,
                    8,
                    axis=2,
                )
        c.box(0, 1.439, s * 1.442, 17.36, 0.652, 0.096, m.orange)
        c.box(0, 1.118, s * 1.473, 17.39, 0.123, 0.064, m.brass)
        c.box(0, 2.36, s * 1.443, 17.42, 1.162, 0.11, m.iron)
        c.box(0, 3.219, s * 1.445, 17.32, 0.161, 0.122, m.red)
        for k in range(-4, 5):
            x = k * 1.91
            if abs(k) == 3:
                for j in (-1, 1):
                    dx = x + j * 0.419
                    c.box(dx, 2.051, s * 1.525, 0.82, 2.277, 0.093, m.steel)
                    c.box(dx, 2.318, s * 1.588, 0.598, 0.871, 0.056, m.glazing)
            else:
                c.box(x, 2.375, s * 1.504, 1.69, 0.998, 0.068, m.store)
                c.box(x - 0.071, 2.375, s * 1.543, 0.048, 1.05, 0.061, m.iron)
                c.box(x, 2.789, s * 1.546, 1.58, 0.075, 0.05, m.light)
    ids = c.bake(cook)
    if len(ids) != 1:
        raise ValueError("A carriage must fit in one city page")
    return ids


def platform(cook, m):
    p = Model()
    p.box(0, 9.55, 0, 55, 1.27, 2.8, m.trims[1])
    p.box(0, 10.201, 1.25, 55, 0.06, 0.22, m.yellow)
    p.box(0, 13.61, 0, 46, 0.31, 3.75, m.iron)
    for i in range(-3, 4):
        p.box(7 * i, 11.86, -0.82, 0.21, 3.8, 0.26, m.steel)
        p.box(7 * i, 13.36, 0.1, 0.23, 0.27, 3.42, m.frame)
        p.box(7 * i, 13.17, 0.13, 3.92, 0.133, 0.154, m.light)
        if i % 2 == 0:
            p.box(7 * i, 12.66, 1.25, 3.09, 0.84, 0.18, m.frame)
            p.front(
                7 * i, 12.66, 1.36, 3.01, 0.78, m.lit_sign, rect(m.labels["STATION"])
            )
    return p.bake(cook)


def transit(cook, m, rows):
    deck, post, train, stop = (
        viaduct(cook, m),
        pier(cook, m),
        carriage(cook, m),
        platform(cook, m),
    )
    for i in rows:
        center = (i + 0.5) * 120.0
        for delta in (-30.0, 30.0):
            place(cook, deck, center + delta, 0, RAIL_Z)
        for x in [-35, 0, 35]:
            place(cook, post, center + x, 0, RAIL_Z)
        if i % 3 == 1:
            # At the stations a short siding holds a standing train. This also keeps
            # the shared carriage mesh streamed in while passing along the line.
            place(cook, deck, center, 0, RAIL_Z - 8.98, scale=(1.0, 1.0, 0.955))
            for x in [-18.0, 0.0, 18.0]:
                place(cook, train, center + x, TRACK_Y, RAIL_Z - 6.91)
                place(cook, post, center + x, 0, RAIL_Z - 10.83, scale=(1.0, 1.0, 0.55))
            place(cook, stop, center, 0, RAIL_Z - 9.83)
    return {"id": int(train[0]), "y": TRACK_Y, "z": RAIL_Z, "offset": 2.08}
