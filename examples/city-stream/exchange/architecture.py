"""Buildings for the Exchange district. Bilateral street frontage, carved stone, infill and roofing."""

import numpy as np
from geometry import XX, Model, rect

W, D = 37.0, 40.0
LOBBY = 5.2


def elevations(model, w, d, draw):
    for i, angle in enumerate([0, 90, 180, 270]):
        face = Model()
        span = w if i % 2 == 0 else d
        draw(face, span, i)
        c = [
            (0.0, 0.0, d / 2),
            (w / 2, 0.0, 0.0),
            (0.0, 0.0, -d / 2),
            (-w / 2, 0.0, 0.0),
        ][i]
        model.transform(face, c, angle)


def arcade(model, mats, style, seed, prominent):
    masonry = mats.trims[(seed // 2) % len(mats.trims)]
    if style == 2:
        masonry = mats.steel

    def shop(m, w, i):
        n = max(3, round(w / 6.2))
        step = w / n
        frame = mats.brass if seed % 4 == 0 else mats.frame
        for j in range(n):
            x = -w / 2 + (j + 0.5) * step
            # Recessed doors, a plinth, bronze transom bars, lintel and sign band.
            g = step - 0.44
            m.front(
                x,
                2.4,
                -0.01,
                step,
                4.80,
                mats.glass[2],
                (j / 6, (i + 2) / 6, 1 / 6, 1 / 6),
            )
            m.box(x, 0.46, 0.15, g, 0.51, 0.36, masonry, back=False, bottom=False)
            m.box(x, 3.54, 0.22, g, 0.17, 0.55, mats.frame, back=False)
            m.box(x, 4.28, 0.14, step, 1.35, 0.42, mats.black, back=False)
            for k in (-1, 0, 1):
                m.box(x + k * g / 4, 2.07, 0.145, 0.072, 2.92, 0.17, frame, back=False)
            m.box(x, 2.9, 0.13, g, 0.07, 0.20, frame, back=False)
            m.box(
                x - step / 2 + 0.24, 2.56, 0.31, 0.52, 5.08, 0.72, masonry, back=False
            )
            m.box(
                x - step / 2 + 0.24,
                0.53,
                0.4,
                0.7,
                0.82,
                0.82,
                masonry,
                back=False,
                bottom=False,
            )
            if j == n - 1:
                m.box(w / 2 - 0.22, 2.58, 0.29, 0.45, 5.1, 0.65, masonry, back=False)
        if i == 2 and not prominent:
            return
        names = [
            "VITTORIA",
            "HART & SONS",
            "CORNER DELI",
            "MORNING STAR",
            "COFFEE",
            "PARK",
            "MERIDIAN",
            "EXCHANGE",
        ]
        for j in range(1, n, 2):
            x = -w / 2 + j * step
            label = names[(seed * 13 + i * 5 + j * 3) % len(names)]
            if (seed + i + j) % 3:
                m.box(x, 4.26, 0.809, step * 1.19, 1.06, 0.229, mats.frame, back=False)
                m.front(
                    x,
                    4.26,
                    0.932,
                    step * 1.16,
                    0.986,
                    mats.lit_sign,
                    rect(mats.labels[label]),
                )
            if (seed + i * 3 + j) % 5 < 3 and style != 2:
                cloth = mats.awning[(seed + i) % len(mats.awning)]
                length = 2 * step - 0.18
                m.panel([x, 3.36, 0.98], XX * length, [0, 0.64, -1.62], cloth)
                m.box(x, 2.91, 1.79, length, 0.27, 0.11, cloth)
                m.front(x, 2.8, 1.85, length, 0.038, mats.cream)
                for side in (-1, 1):
                    m.beam(
                        [x + side * (step - 0.31), 2.52, 0.32],
                        [x + side * (step - 0.31), 3.12, 1.75],
                        0.055,
                        mats.iron,
                    )
            elif (j + seed + i) % 3 == 0:
                m.box(x, 3.38, 1.34, step * 1.95, 0.31, 2.5, mats.iron)
                m.box(x, 3.31, 2.61, step * 1.95, 0.08, 0.08, mats.brass)
                m.box(x, 3.204, 1.93, step * 1.83, 0.07, 0.17, mats.daylamp)

    model.box(0, 2.57, 0, W - 0.35, 5.14, D - 0.35, mats.store, bottom=False)
    elevations(model, W, D, shop)
    for y, h, inc, mat in [
        (4.97, 0.23, 0.96, masonry),
        (5.15, 0.22, 1.44, masonry),
        (5.31, 0.1, 0.82, mats.iron),
    ]:
        model.box(0, y, 0, W + inc, h, D + inc, mat)


def tiers(model, mats, w, d, y, count, style, seed, last=False, hero=False):
    height = count * (3.52 if style != 1 else 3.27)
    pitch = height / count
    limestone = mats.trims[(seed // 2) % len(mats.trims)]
    wall = [
        limestone,
        mats.brick if seed % 3 else mats.umber,
        mats.frame,
        mats.trims[3],
    ][style]
    edge = [limestone, mats.trims[1], mats.steel, mats.trims[5]][style]
    base = mats.glass[style]
    deco = style == 3 or hero

    def elevation(m, span, k):
        n = round(span / [2.7, 3.65, 2.84, 2.91][style])
        step = span / n
        mat = base
        m.front(
            0,
            y + height / 2,
            0,
            span,
            height,
            mat,
            ((k + seed % 5) / 6, seed % 3 / 6, n / 6, count / 6),
        )
        for j in range(n + 1):
            x = (j - n / 2) * step
            wide = j in (0, n) or (j % 3 == 0 and deco)
            thickness = (
                [0.82, 0.53, 0.115, 0.5][style]
                if not wide
                else [0.91, 0.78, 0.28, 0.84][style]
            )
            if j == 0:
                x += thickness * 0.42
            if j == n:
                x -= thickness * 0.42
            extension = [
                (0.37 if not wide else 0.58),
                0.31,
                0.19,
                (0.88 if wide else 0.34),
            ][style]
            m.box(
                x,
                y + height / 2,
                extension * 0.47,
                thickness,
                height + 0.13,
                extension,
                wall,
                back=False,
            )
            if deco and wide:
                m.box(
                    x,
                    y + height * 0.48,
                    extension + 0.02,
                    thickness * 0.37,
                    height * 0.95,
                    0.11,
                    edge,
                    back=False,
                )
                m.box(
                    x,
                    y + height - 0.28,
                    extension * 0.53,
                    thickness + 0.14,
                    1.42,
                    extension + 0.16,
                    edge,
                    back=False,
                )
            if not wide and style not in (0, 3):
                continue
            if style != 2:
                m.box(
                    x,
                    y + 0.51,
                    extension / 2,
                    thickness + 0.18,
                    0.94,
                    extension + 0.17,
                    edge,
                    back=False,
                )
        for floor in range(1, count):
            level = y + floor * pitch
            m.box(
                0,
                level,
                0.116,
                span,
                [0.56, 0.46, 0.28, 0.37][style],
                0.276,
                wall,
                back=False,
            )
            if style != 2:
                m.box(0, level + 0.34, 0.166, span, 0.139, 0.41, edge, back=False)
            if style == 0 and floor in (2, count - 2):
                m.box(0, level, 0.37, span, 0.19, 0.95, edge, back=False)
        if style == 0:
            # Frieze and alternating cornice brackets.
            m.box(0, y + height - 0.69, 0.19, span, 0.76, 0.53, edge, back=False)
            for x in np.linspace(-span * 0.479, span * 0.479, n * 2):
                m.box(
                    x, y + height - 0.47, 0.51, 0.28, 0.5, 0.49, limestone, back=False
                )

    elevations(model, w, d, elevation)
    top = y + height
    model.box(0, top - 0.25, 0, w + 0.76, 0.36, d + 0.76, edge)
    model.box(0, top, 0, w + 1.5, 0.28, d + 1.5, edge)
    model.box(0, top + 0.137, 0, w + 0.92, 0.19, d + 0.92, mats.tar)
    model.box(0, top + 0.275, 0, w + 0.8, 0.11, d + 0.8, edge)
    model.ground(0, 0, w - 0.35, d - 0.35, top + 0.34, mats.drive)
    if last:
        for i in (-1, 1):
            model.box(
                (w / 2 - 0.11) * i, top + 0.61, 0, 0.3, 0.81, d, edge, bottom=False
            )
            model.box(
                0, top + 0.61, (d / 2 - 0.11) * i, w, 0.81, 0.31, edge, bottom=False
            )
    return top


def roof(model, mats, w, d, y, seed):
    """Trusses, skylights, vents, elevator overrun and parapet service pipes."""
    model.box(
        -0.09 * w,
        y + 2,
        0.13 * d,
        w * 0.43,
        3.73,
        d * 0.27,
        mats.trims[1],
        bottom=False,
    )
    model.box(
        -0.09 * w, y + 4, 0.13 * d, w * 0.43 + 0.61, 0.36, d * 0.27 + 0.61, mats.tar
    )
    model.box(-0.09 * w, y + 2.7, 0.27 * d, w * 0.32, 1.44, 0.15, mats.iron)
    for p in range(4):
        model.box(
            -0.09 * w,
            y + 2.2 + p * 0.31,
            0.27 * d + 0.1,
            w * 0.32,
            0.09,
            0.16,
            mats.steel,
        )
    for k in range(2 if w < 18 else 4):
        x, z = ((k - 1.6) * 3.1, -0.28 * d)
        model.box(x, y + 1.14, z, 2.51, 1.66, 3.71, mats.steel, bottom=False)
        model.box(x, y + 1.98, z, 2.63, 0.18, 3.79, mats.inox)
        for offset in (-0.81, 0.81):
            model.lathe(
                x, z + offset, [(y + 2.06, 0.73), (y + 2.145, 0.73)], mats.grille, 8
            )
    for i in range(2):
        model.box(
            0.29 * w + i * 0.76,
            y + 0.69,
            0,
            0.48,
            0.54,
            d * 0.72,
            mats.steel,
            bottom=False,
        )
    if seed % 4 == 1 and w > 19:
        x, z = -0.25 * w, -1.8
        for s in (-1, 1):
            for t in (-1, 1):
                model.box(
                    x + 1.54 * s, y + 1.9, z + 1.54 * t, 0.21, 3.1, 0.21, mats.iron
                )
        profile = [
            (y + 3.1, 2.55),
            (y + 3.48, 2.68),
            (y + 8.0, 2.68),
            (y + 8.23, 2.8),
            (y + 9.81, 0.16),
        ]
        model.lathe(x, z, profile, [mats.iron, mats.aged, mats.iron, mats.steel], 16)
        for band in [4.1, 5.8, 7.44]:
            model.lathe(
                x,
                z,
                [(y + band, 2.72), (y + band + 0.12, 2.72)],
                mats.iron,
                16,
                endcaps=False,
            )
    elif seed % 3 == 0:
        model.lathe(
            2, 2, [(y + 2, 0.21), (y + 13, 0.08), (y + 20, 0.049)], mats.steel, 6
        )
        model.box(2, y + 20, 2, 0.19, 0.22, 0.19, mats.stop)


def fire_escape(model, mats, levels, x=3.65):
    """Open-sided stairs with an alternating run on each floor."""
    for k in range(1, min(11, levels)):
        y = LOBBY + k * 3.27 + 0.19
        z = D * 0.5 + 1.14
        model.box(x, y, z, 5.4, 0.15, 1.61, mats.iron)
        model.box(x, y + 1.1, z + 0.8, 5.46, 0.079, 0.087, mats.iron)
        for dx in np.linspace(-2.66, 2.66, 12):
            model.box(x + dx, y + 0.58, z + 0.8, 0.044, 1.07, 0.056, mats.frame)
        if k == levels - 1:
            break
        s = 1 if k % 2 else -1
        for r in (-0.44, 0.44):
            model.beam(
                (x + s * 1.87, y + 0.12, z + r),
                (x - s * 1.87, y + 3.3, z + r),
                0.13,
                mats.iron,
            )
        for j in range(11):
            model.box(
                x + s * (1.71 - j * 0.343),
                y + 0.24 + j * 0.295,
                z,
                0.35,
                0.08,
                0.92,
                mats.iron,
            )


def tower(cook, mats, style, floors, seed, advert=None):
    building = Model()
    arcade(building, mats, style, seed, advert is not None)
    if style == 1:
        fire_escape(building, mats, floors, -3.65 if seed % 2 else 3.65)
    y = LOBBY
    w, d = W, D
    stack = [floors]
    if floors > 16 and style != 2:
        stack = [floors - 8, 5, 3]
    if floors > 27 and style == 2:
        stack = [floors - 5, 5]
    for k, count in enumerate(stack):
        if k:
            w -= 5.4
            d -= 6.9
        y = tiers(building, mats, w, d, y, count, style, seed, k == len(stack) - 1)
    roof(building, mats, w, d, y, seed)
    if advert:
        # A projecting sign on the corner, readable from the avenue.
        f = Model()
        label = "HOTEL" if advert == "HOTEL" else "CINEMA"
        f.box(0, 14.2, 0, 3.05, 15.7, 0.72, mats.iron)
        f.box(0, 14.2, 0.35, 2.85, 15.46, 0.16, mats.vertical)
        uv = mats.labels[label]
        x, v, _, sh = uv
        for i in range(len(label)):
            # Use the same letter spacing as the type atlas.
            cell = 14.1 / len(label)
            f.front(
                0,
                14.2 + 7.05 - (i + 0.5) * cell,
                0.46,
                2.24,
                cell,
                mats.word,
                (
                    x + 20 / 1024 + i * 464 / 1024 / len(label),
                    v + 0.912 * sh,
                    464 / 1024 / len(label),
                    -0.824 * sh,
                ),
            )
        for s in [-1, 1]:
            f.box(s * 1.38, 14.2, 0.525, 0.075, 15.56, 0.09, mats.light)
        for y in [6.8, 14.2, 21.4]:
            f.box(0, y, -0.55, 3.28, 0.31, 0.24, mats.steel)
        building.transform(f, (W * 0.5 - 5.0, 0, D * 0.5 + 2.35), -73)
    return building.bake(cook)


def exchange(cook, mats):
    """The district clock tower, limestone surrounds and a patinated copper lantern."""
    b = Model()
    stone, light = mats.trims[0], mats.trims[4]
    arcade(b, mats, 0, 8, True)
    y = tiers(b, mats, W, D, LOBBY, 5, 0, 8, hero=True)
    y = tiers(b, mats, 29.0, 30.0, y, 9, 3, 8, hero=True)
    y = tiers(b, mats, 21.0, 22.0, y, 6, 0, 8, True, True)
    b.box(0, y + 5.0, 0, 16.3, 10.0, 16.3, stone)

    def clock(m, w, i):
        for s in [-1, 1]:
            m.box(6.6 * s, y + 5, 0, 0.99, 10.8, 0.89, light)
            m.box(6.6 * s, y + 10.4, 0, 1.35, 1.1, 1.36, stone)
            m.box(6.6 * s, y + 11.7, 0, 0.24, 2.1, 0.28, mats.brass)
        # A projecting bronze case keeps the hands clear of the masonry even
        # on a 24-bit WebGL depth buffer at the far end of the avenue.
        m.box(0, y + 5.25, 0.179, 7.99, 7.99, 0.401, mats.aged, back=False)
        m.front(0, y + 5.25, 0.57, 7.8, 7.8, mats.clock, rect((0.0, 0.0, 1.0, 1.0)))
        m.box(0, y + 0.87, 0.55, 13.0, 0.37, 1.55, light)
        m.box(0, y + 9.43, 0.42, 12.41, 0.4, 1.33, light)

    elevations(b, 16.3, 16.3, clock)
    b.box(0, y + 10.22, 0, 18.0, 0.64, 18.0, stone)
    y += 10.5
    b.lathe(
        0,
        0,
        [
            (y, 9.3),
            (y + 1.5, 9.0),
            (y + 5.7, 6.35),
            (y + 6.6, 6.65),
            (y + 7.1, 6.45),
            (y + 12.6, 5.4),
            (y + 13.2, 6.3),
            (y + 14.2, 6.0),
            (y + 20.4, 2.0),
            (y + 20.8, 2.3),
            (y + 23.8, 0.9),
        ],
        [
            mats.iron,
            mats.copper,
            mats.copper,
            mats.brass,
            mats.glazing,
            light,
            stone,
            mats.copper,
            mats.brass,
            mats.copper,
        ],
        12,
    )
    for a in range(12):
        f = Model()
        f.box(0, y + 10, 5.99, 0.5, 6.3, 0.55, light)
        f.beam((0, y + 14, 6.0), (0, y + 20.6, 2.0), 0.19, mats.brass)
        b.transform(f, angle=a * 30)
    b.lathe(
        0,
        0,
        [(y + 23, 0.66), (y + 26, 0.48), (y + 29, 0.12), (y + 35, 0.052)],
        mats.brass,
        8,
    )
    b.box(0, y + 35, 0, 0.216, 0.39, 0.24, mats.stop)
    return b.bake(cook)


def silhouettes(cook, mats):
    skyline = {}
    for style in range(4):
        for high in [False, True]:
            b = Model()
            glass = mats.glass[style]
            edge = [mats.cream, mats.aged, mats.steel, mats.steel][style]

            def face(m, w, i, glass=glass, high=high, style=style, edge=edge):
                m.front(
                    0, -0.099, 0, 1.0, 0.802, glass, (0, 0, 2.0, 4.7 if high else 1.53)
                )
                if style == 3:
                    for x in [-0.48, -0.25, 0, 0.25, 0.48]:
                        m.box(x, -0.099, 0.003, 0.026, 0.81, 0.019, edge)

            elevations(b, 1.0, 1.0, face)
            w = 0.78 if high else 0.98

            def upper(m, w, i, glass=glass):
                m.front(0, 0.37, 0, w, 0.14, glass, (0.12, 0, 1.67, 1.0))

            elevations(b, w, w, upper)
            b.box(0, 0.303, 0, 1.0, 0.019, 1.0, edge)
            b.box(0, 0.443, 0, w, 0.015, w, mats.tar)
            b.box(-0.1, 0.471, 0.1, 0.38, 0.057, 0.43, edge)
            skyline[style, high] = b.proxy(cook)
    return skyline
