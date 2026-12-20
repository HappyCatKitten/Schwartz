"""Crosswind Exchange materials. Material tints are linear, pigment textures are sRGB."""

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import gaussian_filter, map_coordinates


def byte(a):
    return np.clip(np.rint(a), 0, 255).astype(np.uint8)


def rgb(code):
    value = np.array(list(bytes.fromhex(code)), dtype=float) / 255
    return np.where(
        value < 0.04045, value / 12.92, ((value + 0.055) / 1.055) ** 2.4
    ).tolist()


def mask(x):
    return np.clip(x, 0.0, 1.0)


def glyph(image, box, label, color, face="DejaVuSans-Bold.ttf"):
    """Typeset a rectangular region of a texture atlas at the requested aspect ratio."""
    font = ImageFont.truetype(face, 74)
    x, y, r, b = font.getbbox(label)
    cut = Image.new("L", (r - x + 4, b - y + 4))
    ImageDraw.Draw(cut).text((2 - x, 2 - y), label, font=font, fill=255)
    left, top, w, h = box
    image.paste(
        color,
        (left, top, left + w, top + h),
        cut.resize((w, h), Image.Resampling.LANCZOS),
    )


class Finishes:
    def __init__(self, cook, sources: Path):
        self.cook = cook
        self.s = cook.side
        self.rng = np.random.default_rng(8551)
        self.v, self.u = (np.indices((self.s, self.s), dtype=np.float32) + 0.5) / self.s
        self.sources = sources
        self.glass = [self.window(i) for i in range(4)]
        self.paving()
        self.masonry()
        self.signage()
        self.posters()
        self.greenery()
        self.black = self.solid("15191c", 0.62, 0.18)
        self.iron = self.solid("34383a", 0.42, 0.65)
        self.frame = self.solid("292a29", 0.44, 0.55)
        self.inox = self.solid("a7a5a0", 0.33, 0.75)
        self.steel = self.solid("697077", 0.39, 0.65)
        self.brass = self.solid("af834c", 0.33, 0.54)
        self.copper = self.solid("445858", 0.55, 0.46)
        self.aged = self.solid("64554b", 0.48, 0.42)
        self.grille = self.solid("171817", 0.8)
        self.tar = self.solid("4b4945", 0.81)
        self.bark = self.solid("493631", 0.86)
        self.cream = self.solid("e0d1b3", 0.57)
        self.red = self.solid("a32719", 0.43, 0.22)
        self.light = self.solid("ffcb73", 0.27, 0.1, 5.2)
        self.daylamp = self.solid("fff3db", 0.27, 0.1, 2.1)
        self.stop = self.solid("ff270b", 0.32, 0.08, 4.7)
        self.go = self.solid("0ef1a3", 0.33, 0.12, 3.8)
        self.yellow = self.solid("e69e27", 0.55, 0.17)
        self.glazing = self.solid("26353f", 0.12, 0.62)
        self.store = self.solid("17232c", 0.22, 0.46)
        self.orange = self.solid("bd351c", 0.48)
        self.vertical = self.solid("7d201a", 0.45, 0.27)
        self.awning = [
            self.solid(col, 0.76)
            for col in ["802e1e", "344d4a", "34333a", "aa7742", "ad8a5e"]
        ]

    def solid(self, color, rough=0.61, metal=0.0, glow=0.0):
        return self.cook.material(
            [
                *(rgb(color) if isinstance(color, str) else color),
                -1,
                1.0,
                rough,
                metal,
                glow,
                0,
                0,
                1.0,
                1.0,
            ]
        )

    def noise(self, nx, ny=None):
        ny = ny or nx
        lattice = self.rng.standard_normal((ny, nx), dtype=np.float32)
        return map_coordinates(
            lattice, [self.v * ny, self.u * nx], order=2, mode="grid-wrap"
        )

    def layer(self, base, rough=160, metal=0, ao=255, normal=None, glow=0, alpha=255):
        m = np.empty((self.s, self.s, 3, 4), np.uint8)
        m[:, :, 0, :3] = byte(base)
        m[:, :, 0, 3] = byte(ao)
        m[:, :, 1, :2] = 128 if normal is None else byte(normal)
        m[:, :, 1, 2] = byte(rough)
        m[:, :, 1, 3] = byte(metal)
        m[:, :, 2, :3] = byte(glow)
        m[:, :, 2, 3] = byte(alpha)
        return self.cook.layer([np.ascontiguousarray(m[:, :, i, :]) for i in range(3)])

    def surface(
        self,
        page,
        color=(1.0, 1.0, 1.0),
        repeat=(1.0, 1.0),
        normal=1.0,
        rough=1.0,
        metal=1.0,
        glow=0.0,
        cut=0,
    ):
        return self.cook.material(
            [
                *(rgb(color) if isinstance(color, str) else color),
                page,
                normal,
                rough,
                metal,
                glow,
                int(cut > 0),
                cut,
                *repeat,
            ]
        )

    def relief(self, h, scale):
        return (
            128
            + np.stack(
                [
                    np.roll(h, 1, 1) - np.roll(h, -1, 1),
                    np.roll(h, 1, 0) - np.roll(h, -1, 0),
                ],
                axis=-1,
            )
            * scale
        )

    def scan(self, name):
        def read(kind):
            with Image.open(self.sources / f"{name}_{kind}.jpg") as image:
                return np.asarray(
                    image.convert("RGB").resize(
                        (self.s, self.s), Image.Resampling.LANCZOS
                    ),
                    np.float32,
                )

        return read("Diffuse"), read("arm"), read("nor_gl")[:, :, :2]

    def paving(self):
        road, arm, n = self.scan("worn_asphalt")
        u, v = self.u, self.v
        patch = self.noise(4, 3) + self.noise(8, 10) * 0.47 + self.noise(32, 23) * 0.19
        treads = np.sin(u * math.tau * 4 + np.sin(v * math.tau) * 0.12) ** 6
        rain = mask(0.09 + patch * 0.84 + (arm[:, :, 0] - 184) / 90 + treads * 0.22)
        streak = self.noise(98, 3) * 0.65 + self.noise(43, 4)
        luma = (
            (road.mean(axis=2) - 57) * 1.13 + 61 + streak * 3 - treads * 7 - rain * 12
        )
        shift = self.noise(65) * 0.4 + self.noise(23)
        n = (n - 128) * (0.38 - 0.35 * rain[:, :, None]) + self.relief(shift, 0.36)
        grit = self.rng.normal(0, 6, (self.s, self.s))
        page = self.layer(
            luma[:, :, None] * [1.04, 1.0, 0.98],
            (167 + grit + streak * 3) * (1 - rain) + 51 * rain,
            11 + rain * 14,
            160 + arm[:, :, 0] * 0.37,
            n,
        )
        self.asphalt = self.surface(page, repeat=(1 / 7.2, 1 / 10.8), normal=0.69)
        self.drive = self.surface(
            page, [0.71, 0.66, 0.61], repeat=(0.19, 0.18), normal=0.67
        )
        flecks = self.rng.random((self.s, self.s)) + 0.16 * self.noise(16)
        page = self.layer(
            (185 + grit * 3 - treads * 37)[:, :, None] * np.ones(3),
            129 + grit,
            8,
            232,
            n,
            alpha=mask(flecks * 1.6 + 0.25) * 255,
        )
        self.stripe = self.surface(page, "fff6d8", (0.64, 0.27), cut=0.4)
        self.gold = self.surface(page, "ffbb31", (0.75, 0.35), cut=0.4)
        self.drain = self.solid("302f2c", 0.52, 0.46)

    def masonry(self):
        pigment, arm, normal = self.scan("concrete_wall_009")
        u, v = self.u, self.v
        grain = self.rng.standard_normal((self.s, self.s))
        dust = self.noise(6) * 7 + self.noise(64) * 4 + grain * 5
        streaks = (
            self.noise(57, 3) * 0.35
            + self.noise(123, 6) * 0.27
            + self.noise(12, 2) * 0.48
        )
        edge = np.minimum(abs((u * 4 + 0.5) % 1 - 0.5), abs((v * 4 + 0.5) % 1 - 0.5))
        seam = mask((0.014 - edge) * 95)
        grime = mask(1 - edge * 9) * 0.39
        base = pigment + (dust + streaks * 8 - seam * 25 - grime * 32)[:, :, None]
        n = (normal - 128) + self.relief(1 - gaussian_filter(seam, 0.8), 40)
        ao = arm[:, :, 0] - seam * 92 - grime * 36
        page = self.layer(base, arm[:, :, 1] * 0.77 + grain * 6, 7, ao, n)
        self.trims = [
            self.surface(page, shade, (1 / 6.4, 1 / 3.6), normal=0.82)
            for shade in [
                [1.14, 1.08, 1.05],
                [0.79, 0.76, 0.75],
                [0.69, 0.59, 0.56],
                [0.49, 0.5, 0.53],
                [1.35, 1.29, 1.22],
                [0.82, 0.9, 1.02],
            ]
        ]
        self.paver = self.surface(
            page, [0.71, 0.74, 0.79], (1 / 5.0, 1 / 5.0), normal=1.6, rough=0.84
        )
        self.wetstone = self.surface(
            page, [0.45, 0.46, 0.49], (1 / 8, 1 / 5), normal=1.05, rough=0.94
        )
        self.curb = self.surface(page, [1.0, 1.0, 0.98], (0.24, 0.25))
        k = np.floor(v * 30)
        x = u * 10 + np.mod(k, 2) * 0.5
        brick = np.minimum(abs((x + 0.5) % 1 - 0.5) * 3, abs((v * 30 + 0.5) % 1 - 0.5))
        mortar = mask((0.092 - brick) * 15)
        shade = self.rng.normal(0, 12, (30, 10))[
            k.astype(int), np.floor(x).astype(int) % 10
        ]
        clay = (
            np.array([131, 75, 54])
            + shade[:, :, None]
            + (grain * 8 + dust + streaks * 17)[:, :, None]
        )
        base = (
            clay * (1 - mortar[:, :, None])
            + np.array([148, 130, 113]) * mortar[:, :, None]
        )
        page = self.layer(
            base,
            178 + grain * 7,
            4,
            247 - mortar * 73,
            self.relief(1 - gaussian_filter(mortar, 0.7), 39),
        )
        self.brick = self.surface(page, [0.95, 1.0, 1.0], (0.23, 0.23), normal=0.76)
        self.umber = self.surface(page, [0.51, 0.7, 0.82], (0.22, 0.24), normal=0.79)

    def window(self, style):
        """Six bays, with separate transoms, sills, dark rooms and lit blinds."""
        u, v = self.u * 6, self.v * 6
        col, row = u.astype(int), v.astype(int)
        x, y = u % 1, v % 1

        def vary():
            return self.rng.random((6, 6))[row, col]

        is_loft = style == 1
        is_glass = style == 2
        w = [0.175, 0.075, 0.016, 0.105][style]
        h = [0.123, 0.132, 0.029, 0.08][style]
        bay = np.minimum((0.5 - w - abs(x - 0.5)) * 0.89, 0.5 - h - abs(y - 0.5))
        bevel = mask(0.5 + bay * 100)
        mullion = (abs(y - (0.5 if style == 0 else 0.704)) < 0.015) | (
            abs(x - 0.5) < 0.013
        )
        if is_loft:
            mullion |= (
                (abs(y - 0.322) < 0.009)
                | (abs(x - 0.269) < 0.009)
                | (abs(x - 0.731) < 0.009)
            )
        if is_glass:
            mullion = (abs(y - 0.782) < 0.014) | (abs(x - 0.5) < 0.006)
        pane = (bay > 0.024) & (~mullion)
        wallcolor = [[190, 178, 157], [126, 78, 56], [45, 55, 59], [136, 136, 132]][
            style
        ]
        stain = (
            self.noise(55, 3) * 9
            + self.noise(168, 4) * 4
            + self.rng.normal(0, 4, x.shape)
        )
        tile = (
            1.0
            - 0.13 * (abs((v * 4 + 0.5) % 1 - 0.5) < 0.02)
            - 0.1 * (abs((u * 2 + 0.5) % 1 - 0.5) < 0.01)
        )
        if is_loft:
            tile = 1.0 + 0.21 * (abs((v * 23 + 0.5) % 1 - 0.5) < 0.06)
        base = (np.array(wallcolor) * tile[:, :, None] + stain[:, :, None]) * (
            0.9 + 0.15 * vary()[:, :, None]
        )
        occlusion = 243 - 74 * mask(1 - abs(bay) * 20)
        base *= (1 - 0.32 * mask(1 - abs(bay) * 20))[:, :, None]
        base[bay > 0] = [37, 38, 38]
        blinds = (y > 0.95 - vary() * 0.78) & (vary() < 0.47)
        slats = np.sin(y * math.tau * 21) * 0.11 + 0.87
        shine = (0.53 + 0.62 * vary()) * (0.63 + 0.48 * y)
        glass = np.array([43, 55, 63] if is_glass else [29, 37, 43]) * shine[:, :, None]
        glass[blinds] = (np.array([82, 85, 83]) * slats[:, :, None])[blinds]
        glass *= (1 - 0.25 * mask(1 - bay * 7))[:, :, None]
        led = (
            (abs(y - (0.69 + 0.07 * vary())) < 0.012)
            & (abs(x - 0.5) < 0.19)
            & (~blinds)
        )
        base[pane] = glass[pane]
        ao = np.where(pane, 176 + 50 * mask(bay * 6), occlusion)
        rough = np.where(pane, 29 + vary() * 34, 167 + stain)
        metal = np.where(pane, 125 + vary() * 104, 12)
        tilt = self.relief(1 - gaussian_filter(bevel, 0.7), 56)
        shift = self.noise(6, 5)
        tilt[:, :, 0][pane] = 128 + ((vary() - 0.5) * 4 + shift * 1.1)[pane]
        tilt[:, :, 1][pane] = 128 + ((vary() - 0.5) * 3 + shift * 0.9)[pane]
        lights = (vary() < [0.11, 0.16, 0.19, 0.09][style]) & pane
        warm = np.where(vary()[..., None] < 0.64, [254, 180, 102], [198, 211, 213])
        glow = np.where(
            lights[:, :, None], warm * (0.34 + 0.42 * vary() + led * 0.5)[:, :, None], 0
        )
        glow *= (0.28 + mask(bay * 8) * 0.72)[:, :, None] * (
            0.58 + 0.42 * (y < 0.56) + 0.07 * np.cos(y * math.tau * 19)
        )[:, :, None]
        page = self.layer(base, rough, metal, ao, tilt, glow)
        return self.surface(page, normal=0.76, glow=0.94)

    def signage(self):
        # Original lettering shares one atlas. Reserve a margin around each sign
        # so the first few mip levels cannot bleed into adjacent shop windows.
        art = Image.new("RGB", (1024, 1024), (25, 28, 29))
        ink = ImageDraw.Draw(art)
        self.labels = {}
        names = [
            "EXCHANGE",
            "HARBOUR",
            "MERIDIAN",
            "VITTORIA",
            "HART & SONS",
            "CORNER DELI",
            "ORPHEUM",
            "MORNING STAR",
            "WILLOW ST",
            "CANAL ST",
            "EAST BANK",
            "COFFEE",
            "PARK",
            "STATION",
            "HOTEL",
            "CINEMA",
        ]
        for i, name in enumerate(names):
            x, y = i % 2 * 512, i // 2 * 128
            bg = [
                "#194d3d",
                "#194d3d",
                "#292723",
                "#67231b",
                "#303437",
                "#284240",
                "#8a2417",
                "#252e37",
                "#165340",
                "#15513d",
                "#194d3d",
                "#433427",
                "#163857",
                "#232323",
                "#781a12",
                "#461412",
            ][i]
            ink.rectangle((x, y, x + 511, y + 127), fill=bg)
            ink.rounded_rectangle(
                (x + 10, y + 10, x + 501, y + 117),
                radius=10,
                outline="#e6d9ba",
                width=4 if i < 2 or i in (8, 9, 10) else 2,
            )
            if i >= 14:
                for j, letter in enumerate(name):
                    x0 = x + 24 + round((j + 0.1) * 464 / len(name))
                    glyph(
                        art,
                        (x0, y + 23, round(0.8 * 464 / len(name)), 82),
                        letter,
                        (252, 231, 192),
                    )
            else:
                glyph(
                    art,
                    (x + 33, y + 32, 446, 64),
                    name,
                    (245, 231, 201),
                    "DejaVuSerif-Bold.ttf"
                    if i in (2, 3, 4, 7, 11)
                    else "DejaVuSans-Bold.ttf",
                )
            self.labels[name] = ((x + 4) / 1024, (y + 4) / 1024, 504 / 1024, 120 / 1024)
        atlas = np.asarray(art.resize((self.s, self.s), Image.Resampling.LANCZOS))
        page = self.layer(atlas, 135, 20, glow=atlas)
        self.sign = self.surface(page, glow=0.11)
        self.lit_sign = self.surface(page, glow=0.87)
        self.word = self.surface(page, glow=1.7)
        self.clock = self.dial()

    def posters(self):
        # House advertisements use the same material path as the shop lettering.
        art = Image.new("RGB", (1024, 1024), (25, 56, 69))
        pen = ImageDraw.Draw(art)
        paper = (250, 221, 167)
        red = (214, 57, 24)
        navy = (18, 39, 55)
        # Horizontal travel poster with a stepped skyline against a sunset.
        for k in range(16):
            pen.rectangle(
                (0, 21 * k, 1024, 21 * k + 20),
                fill=(34 + 5 * k, 78 + 4 * k, 99 + 3 * k),
            )
        for r, color in [(202, paper), (196, red), (161, paper), (157, red)]:
            pen.ellipse((775 - r, 246 - r, 775 + r, 246 + r), fill=color)
        for k in range(12):
            pen.rectangle((552, 200 + 14 * k, 981, 203 + 14 * k), fill=paper)
        for k in range(23):
            x = k * 47 - 6
            top = 217 + (k * 71 + 13) % 94
            if k in [12, 16, 19]:
                top -= 146 - k
                pen.rectangle((x + 15, top - 25, x + 35, top + 9), fill=navy)
                pen.rectangle((x + 23, top - 66, x + 27, top), fill=navy)
            pen.rectangle((x, top, x + 48, 374), fill=navy)
            for i in range(4):
                for j in range((335 - top) // 17):
                    if (k + 19 * i + 5 * j) % 7 > 3:
                        pen.rectangle(
                            (
                                x + 7 + i * 10,
                                top + 8 + j * 17,
                                x + 11 + i * 10,
                                top + 14 + j * 17,
                            ),
                            fill=paper,
                        )
        pen.rectangle((0, 340, 1024, 511), fill=navy)
        glyph(art, (46, 36, 462, 124), "COAST", paper, "DejaVuSerif-Bold.ttf")
        glyph(art, (47, 178, 457, 34), "P A C I F I C   R A I L", paper)
        glyph(art, (44, 388, 930, 63), "EXPRESS  /  THE NIGHT LIMITED", paper)
        pen.rectangle((46, 474, 975, 480), fill=red)
        # A pair of narrow posters for the covered bus stops.
        for i, col in enumerate([red, (22, 99, 104), (234, 160, 40), (23, 34, 53)]):
            x = 256 * i
            pen.rectangle((x, 512, x + 255, 1024), fill=col)
            tone = navy if i == 2 else paper
            for k in range(9):
                r = 103 - k * 9
                pen.ellipse(
                    (x + 127 - r, 752 - r, x + 127 + r, 752 + r), outline=tone, width=3
                )
            glyph(art, (x + 22, 540, 213, 74), ["JAZZ", "ART", "FILM", "LATE"][i], tone)
            glyph(
                art, (x + 23, 893, 212, 42), ["NIGHTS", "EXPO", "FEST", "SHOW"][i], tone
            )
            glyph(art, (x + 25, 962, 204, 21), "EAST   •   07", tone)
        sheet = np.asarray(art.resize((self.s, self.s), Image.Resampling.LANCZOS))
        self.printed = self.surface(self.layer(sheet, 128, 27, glow=sheet), glow=0.52)

    def dial(self):
        image = Image.new("RGB", (512, 512), (45, 42, 37))
        pen = ImageDraw.Draw(image)
        for radius, color in [
            (248, "#9f865f"),
            (237, "#322d29"),
            (224, "#e1cfa2"),
            (181, "#765f46"),
            (177, "#e1cfa2"),
        ]:
            pen.ellipse(
                (256 - radius, 256 - radius, 256 + radius, 256 + radius), fill=color
            )
        for i in range(60):
            a = math.tau * i / 60

            def pos(r, a=a):
                return (256 + r * math.sin(a), 256 - r * math.cos(a))

            pen.line(
                (pos(185 if i % 5 == 0 else 207), pos(216)),
                fill="#312c27",
                width=11 if i % 5 == 0 else 3,
            )
        pen.line((256, 256, 141, 177), fill="#241f19", width=17)
        pen.line((256, 256, 328, 90), fill="#241f19", width=11)
        pen.ellipse((232, 232, 280, 280), fill="#2c251d")
        array = np.asarray(image.resize((self.s, self.s), Image.Resampling.LANCZOS))
        return self.surface(self.layer(array, 96, 55, glow=array), glow=0.53)

    def greenery(self):
        # A cutout cluster represents a single branch, with depth and light variation per leaf.
        image = Image.new("RGBA", (512, 512), (80, 88, 36, 0))
        pen = ImageDraw.Draw(image)
        for i in range(560):
            a = self.rng.random() * math.tau
            r = min(224, self.rng.rayleigh(97))
            center = np.array([256 + r * math.cos(a), 234 + r * math.sin(a)])
            k = self.rng.uniform(0.49, 1.55)
            color = tuple((np.array([93, 112, 49]) * k).astype(int)) + (255,)
            b = self.rng.uniform(0.0, math.pi)
            vec = np.array([math.cos(b), math.sin(b)]) * self.rng.uniform(5, 16)
            side = vec[::-1] * [0.46, -0.46]
            pen.polygon(
                [
                    tuple(p)
                    for p in (center - vec, center + side, center + vec, center - side)
                ],
                fill=color,
            )
        data = np.asarray(image.resize((self.s, self.s), Image.Resampling.LANCZOS))
        page = self.layer(data[:, :, :3], 181, 7, 210, alpha=data[:, :, 3])
        self.leaves = [
            self.surface(page, shade, cut=0.33)
            for shade in [[0.84, 0.85, 0.66], [1.15, 0.85, 0.55], [1.5, 0.65, 0.3]]
        ]
