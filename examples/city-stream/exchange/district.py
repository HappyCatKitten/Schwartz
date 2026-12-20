"""Generate the Exchange district for the Schwartz flight viewer."""

import argparse
import json
import sys
import tempfile
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT))

from architecture import exchange, silhouettes, tower
from arts import hall
from finishes import Finishes
from geometry import place
from rail import transit
from street import STEP, advertising, block, street_life, street_objects
from traffic import populate

from tools.agent.city_cook import Cook
from tools.surface_cook import camera

# Small elevation keeps warm reflected light on the avenue.
LIGHT = {
    2: -11.2,
    3: 18.8,
    4: 7.6,
    5: 0.0,
    6: 0.67,
    7: 0.00188,
    8: 159.0,
    12: -0.60,
    13: 1.105,
    14: 0.84,
    15: 0.12,
    16: 0.205,
    17: 1.13,
    18: 0.56,
    19: 0.12,
    28: 0.695,
    29: 0.66,
    30: 0.84,
    31: 0.35,
}
VIEWS = [
    ("King Avenue", (-7.25, 8.37, 92.0), (19.67, 17.74, -141.0), 54.0),
    ("Crossing", (1.6, 2.32, 14.4), (-4.0, 11.4, -73.0), 56.0),
    ("Clocktower", (7.3, 25.0, -28.0), (-34.0, 52.0, -154.0), 57.0),
    ("Skyline", (51.8, 146.0, -256.0), (-43.0, 58.0, -91.0), 51.0),
    ("Arts plaza", (12.35, 5.63, 56.9), (33.79, 9.94, 43.04), 58.4),
    ("Uptown", (-8.0, 7.6, -194.0), (2.0, 11.0, -12.0), 52.0),
]


def district(cook, m, extent):
    rng = np.random.default_rng(772139)
    distant = silhouettes(cook, m)
    specs = [
        (0, 5),
        (0, 9),
        (0, 14),
        (0, 20),
        (0, 27),
        (0, 11),
        (1, 4),
        (1, 6),
        (1, 8),
        (1, 11),
        (2, 4),
        (2, 8),
        (2, 17),
        (2, 24),
        (2, 35),
        (2, 46),
        (3, 7),
        (3, 12),
        (3, 17),
        (3, 25),
        (3, 33),
        (0, 10),
        (1, 5),
    ]
    models = []
    for i, (style, count) in enumerate(specs):
        tag = {21: "HOTEL", 22: "CINEMA"}.get(i)
        ids = tower(cook, m, style, count, i + 401, tag)
        cook.use_silhouette(ids, distant[style, count >= 16])
        models.append(ids)
    gallery = hall(cook, m)
    ad = advertising(cook, m)
    crown = exchange(cook, m)
    cook.use_silhouette(crown, distant[0, True])
    road = block(cook, m, False)
    main = block(cook, m, True)
    # Pairs of street-facing lots on either side of the main thoroughfare.
    fronts = {
        (-1, 1): [9, 17],
        (-1, 0): [22, 4],
        (-1, -1): [10, 0],
        (-1, -2): [2, -1],
        (-1, -3): [13, 10],
        (0, 1): [12, 17],
        (0, 0): [19, 8],
        (0, -1): [7, 3],
        (0, -2): [21, 13],
        (0, -3): [1, 18],
    }
    for i in range(-extent, extent):
        for j in range(-extent, extent):
            is_main = i in (-1, 0)
            a, b = (i + 0.5) * STEP, (j + 0.5) * STEP
            place(cook, main if is_main else road, a, 0, b, turn=180 if i == -1 else 0)
            for xsign in (-1, 1):
                for k, zsign in enumerate([-1, 1]):
                    facing = (i == -1 and xsign > 0) or (i == 0 and xsign < 0)
                    chosen = int(rng.integers(21))
                    if facing and (i, j) in fronts:
                        chosen = fronts[i, j][k]
                    mid = 44.6 if facing else 34.8
                    x = a + xsign * (60 - mid)
                    z = b + zsign * 21.35
                    scale_x = rng.uniform(0.98, 1.072)
                    width = float(rng.uniform(0.952, 1.00))
                    if is_main and not facing:
                        x -= xsign * 0.88
                    height = rng.uniform(0.91, 1.13)
                    if facing or abs(i) + abs(j) > extent:
                        height *= 0.93
                    if facing and (i, j, k) in [(-1, -1, 1), (-1, -3, 1)]:
                        # Keep the sign on the actual roof after applying the lot scale.
                        roof = 5.2 + specs[chosen][1] * (
                            3.27 if specs[chosen][0] == 1 else 3.52
                        )
                        place(
                            cook,
                            ad,
                            x + 10 * xsign,
                            0.205 + (roof + 0.36) * height,
                            z + 13 * xsign,
                            10 if i < 0 else 190,
                        )
                    if facing and (i, j, k) == (0, 0, 0):
                        # Consume the same random tint as a normal lot so other
                        # blocks keep their existing scale and orientation.
                        rng.uniform(0.78, 1.15)
                        place(cook, gallery, x, 0.205, z, -90)
                    elif chosen == -1:
                        place(
                            cook, crown, x + 1.23, 0.2, z, 0, scale=(0.97, 1.0, 0.945)
                        )
                    else:
                        place(
                            cook,
                            models[chosen],
                            x,
                            0.205,
                            z,
                            xsign * 90,
                            scale=(scale_x, height, width),
                            tint=rng.uniform(0.78, 1.15),
                        )
    street_objects(cook, m, range(-extent, extent))
    street_life(cook, m, range(-extent, extent))
    cars = populate(cook, m, range(-extent, extent))
    railway = transit(cook, m, range(-extent, extent))
    views = [
        [name, camera(pos, np.subtract(target, pos), fov)]
        for name, pos, target, fov in VIEWS
    ]
    report = cook.finish(views[0][1], settings=LIGHT)
    report.update(
        project="Exchange",
        fixture="exchange",
        views=views,
        blocks=extent * 2,
        fleet=cars,
        rail=railway,
        scope="An original financial district in Schwartz.",
    )
    return report


def build(dest, scan, side=512, extent=10):
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest) as scratch:
        tmp = Path(scratch)
        with (tmp / "city.sccity").open("xb") as file:
            c = Cook(file, tmp / "lots.db", size=side, pitch=120)
            try:
                m = Finishes(c, scan)
                result = district(c, m, extent)
            finally:
                c.close()
        (tmp / "city.sccity").replace(dest / "city.sccity")
        (dest / "report.json").write_text(json.dumps(result, indent=2) + "\n")
    print({k: v for k, v in result.items() if isinstance(v, (int, float))})


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--scan", type=Path, required=True)
    p.add_argument("--size", type=int, default=512)
    p.add_argument("--extent", type=int, default=10)
    args = p.parse_args()
    build(args.out, args.scan, args.size, args.extent)
