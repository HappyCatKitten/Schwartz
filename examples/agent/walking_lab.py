"""Generate WalkLab, an original rooftop obstacle course for the import pipeline.

Run from the Schwartz checkout, using fresh directories:
    python3 examples/agent/walking_lab.py ../WalkBundle
    ./schwartz unreal convert ../WalkBundle/scene.json --out ../WalkLab --json
    ./schwartz --project ../WalkLab playtest --steps "$PWD/examples/agent/walking_lab_playtest.json" --json

This is a hand-authored scene.json in the Unreal converter's interchange format.
No editor export or template assets are used. This script constructs each mesh,
material, event and collision box. The scalar movement settings match the
standing character verified separately with character_fixture.py. The project
and /Game names are logical identifiers in the interchange file.
"""

import argparse
import json
import math
import random
import struct
from collections import defaultdict
from pathlib import Path

import numpy as np

# Linear RGB, roughness, metallic, emissive intensity.
PALETTE = {
    "Carbon": ((0.012, 0.024, 0.044), 0.32, 0.56, 0),
    "Hull": ((0.040, 0.085, 0.136), 0.32, 0.65, 0),
    "Deck": ((0.114, 0.176, 0.236), 0.29, 0.40, 0),
    "Steel": ((0.32, 0.42, 0.49), 0.25, 0.78, 0),
    "Ceramic": ((0.68, 0.78, 0.85), 0.31, 0.21, 0),
    "Paint": ((1, 0.167, 0.018), 0.31, 0.25, 0),
    "Aqua": ((0.018, 0.80, 1), 0.3, 0, 3),
    "Lamp": ((0.67, 0.9, 1), 0.3, 0, 4),
    "Amber": ((1, 0.19, 0.012), 0.3, 0, 3.8),
    "Window": ((0.23, 0.54, 0.75), 0.36, 0.1, 1.3),
    "Office": ((1, 0.56, 0.18), 0.35, 0.2, 1.6),
}


def cubes(path, color, boxes):
    """Batch decorative boxes by coating. Duplicate vertices for flat normals."""
    corners = []
    indices = []
    for axis in range(3):
        n, u, v = np.roll(np.eye(3), -axis, axis=0)
        for side in (-1, 1):
            start = len(corners)
            corners.extend(
                (side * n + a * u + b * side * v) * 0.5
                for a, b in [(-1, -1), (1, -1), (1, 1), (-1, 1)]
            )
            indices.extend(start + i for i in [0, 1, 2, 0, 2, 3])
    geometry = []
    for (x, y, d), size, roll, yaw in boxes:
        c, s = math.cos(roll), math.sin(roll)
        cn, sn = math.cos(yaw), math.sin(yaw)
        rot = np.array([[cn, 0, sn], [0, 1, 0], [-sn, 0, cn]]) @ np.array(
            [[c, -s, 0], [s, c, 0], [0, 0, 1]]
        )
        geometry.append((corners * np.asarray(size)) @ rot.T + [x, y, -d])
    points = np.vstack(geometry).astype("<f4")
    faces = (np.arange(len(boxes))[:, None] * 24 + indices).astype("<u4")
    bin_data = points.tobytes() + faces.tobytes()
    rgb, rough, metal, glow = PALETTE[color]
    mat = dict(
        name=color,
        pbrMetallicRoughness=dict(
            baseColorFactor=[*rgb, 1], roughnessFactor=rough, metallicFactor=metal
        ),
    )
    if glow:
        mat.update(
            emissiveFactor=rgb,
            extensions={"KHR_materials_emissive_strength": {"emissiveStrength": glow}},
        )
    doc = dict(
        asset={"version": "2.0", "generator": "Schwartz WalkLab"},
        scene=0,
        scenes=[dict(nodes=[0])],
        nodes=[dict(mesh=0, name=path.stem)],
        meshes=[
            dict(primitives=[dict(attributes={"POSITION": 0}, indices=1, material=0)])
        ],
        materials=[mat],
        buffers=[dict(byteLength=len(bin_data))],
        bufferViews=[
            dict(buffer=0, byteLength=points.nbytes),
            dict(buffer=0, byteOffset=points.nbytes, byteLength=faces.nbytes),
        ],
        accessors=[
            dict(
                bufferView=0,
                componentType=5126,
                count=len(points),
                type="VEC3",
                min=points.min(axis=0).tolist(),
                max=points.max(axis=0).tolist(),
            ),
            dict(bufferView=1, componentType=5125, count=faces.size, type="SCALAR"),
        ],
    )
    if glow:
        doc["extensionsUsed"] = ["KHR_materials_emissive_strength"]
    meta = json.dumps(doc, separators=(",", ":")).encode()
    meta += b" " * (-len(meta) % 4)
    path.write_bytes(
        struct.pack(
            "<4sIIII", b"glTF", 2, 28 + len(meta) + len(bin_data), len(meta), 0x4E4F534A
        )
        + meta
        + struct.pack("<II", len(bin_data), 0x004E4942)
        + bin_data
    )


def ue(x, y, d):
    return [100 * x, -100 * d, 100 * y]


def create(folder):
    folder.mkdir(parents=True, exist_ok=False)
    actors, meshes, detail = [], {}, defaultdict(list)
    triggers, rules = [], []

    def register(key, material, boxes):
        path = folder / (key + ".glb")
        cubes(path, material, boxes)
        meshes[key] = dict(name=key, file=path.name)

    def actor(name, cls, pos, **kwargs):
        actors.append(dict(name=name, actor=name, cls=cls, p=ue(*pos), **kwargs))

    def solid(name, color, pos, size):
        if color not in meshes:
            register(color, color, [((0, 0, 0), (1, 1, 1), 0, 0)])
        w, h, l = size
        physics = dict(
            shape="box",
            half=[50, 50, 50],
            simulate=False,
            channels=dict(
                object=0,
                query=True,
                simulation=True,
                events=False,
                block=[0, 1, 2, 5, 6],
                overlap=[],
            ),
        )
        actor(name, "StaticMeshActor", pos, mesh=color, s=[w, l, h], physics=physics)

    def box(color, x, y, d, w, h, l, roll=0, yaw=0):
        detail[color].append(((x, y, d), (w, h, l), roll, yaw))

    def light(x, y, d, rgb):
        actor(
            "Beacon" + str(len(actors)),
            "PointLight",
            (x, y, d),
            settings=dict(intensity=0.75, light_color=rgb, attenuation_radius=370),
        )

    def gate(name, d, y, message):
        triggers.append(
            dict(
                name=name,
                shape="box",
                half=[320, 22, 150],
                p=ue(0, y, d),
                channels=dict(
                    object=1,
                    query=True,
                    simulation=False,
                    events=True,
                    block=[],
                    overlap=[2],
                ),
            )
        )
        rules.append(
            dict(
                event="begin_overlap",
                actor=name,
                actions=[dict(kind="print_string", text=message)],
            )
        )

    def ring(y, d, r, width, depth, material, n=96):
        for i in range(n):
            angle = math.tau * i / n
            box(
                material,
                r * math.cos(angle),
                y + r * math.sin(angle),
                d,
                width,
                2 * r * math.tan(math.pi / n) + 0.012,
                depth,
                angle,
            )

    actor("PlayerStart", "PlayerStart", (0, 0.98, 0), forward=[0, -1, 0])
    actor(
        "Sun",
        "DirectionalLight",
        (0, 14, 0),
        forward=[-0.74, -0.55, -0.28],
        settings=dict(intensity=0.77),
    )
    gate("WalkGate", 2.3, 1, "01    /    Ascend the steps and jump the orange barrier.")
    gate("FinishGate", 18.6, 2, "02    /    Course complete     ·     R to restart")
    solid("Runway", "Carbon", (0, -0.32, 9), (7.2, 0.64, 26))
    solid("UpperDeck", "Hull", (0, 0.50, 14.4), (7.2, 1, 15.2))
    for j in range(4):
        h = 0.25 * (j + 1)
        d = 4.35 + j * 0.70
        solid("Step" + str(j + 1), "Deck", (0, h / 2, d), (7.2, h, 0.70))
        box("Steel", 0, h - 0.065, d - 0.357, 6.96, 0.052, 0.025)
        for side in [-1, 1]:
            box("Aqua", side * 2.37, h - 0.065, d - 0.377, 0.9, 0.026, 0.015)
    # Hurdle is taller than MaxStepHeight but lower than the jump apex.
    solid("Hurdle", "Paint", (0, 1.34, 11.2), (6.6, 0.68, 0.33))
    box("Carbon", 0, 1.32, 11.022, 6.48, 0.33, 0.03)
    for i in range(-9, 10):
        box("Amber", i * 0.32, 1.32, 10.997, 0.113, 0.304, 0.019, -0.45)
    solid("EndWall", "Hull", (0, 1.68, 21.8), (7.2, 1.36, 0.32))
    for row, text in enumerate(("1110111", "1010001", "1010111", "1010100", "1110111")):
        for col, pixel in enumerate(text):
            if pixel == "1":
                box(
                    "Lamp",
                    (col - 3) * 0.153,
                    2.035 - row * 0.153,
                    21.615,
                    0.142,
                    0.142,
                    0.024,
                )
    for side in (-1, 1):
        box("Amber", side * 1.98, 1.73, 21.615, 2.32, 0.055, 0.024)
    solid("BackWall", "Hull", (0, 0.67, -3.85), (7.2, 1.34, 0.3))

    # Ribbed deck plates, paired guide rails, luminous inlaid arrows.
    for i in list(range(-4, 4)) + list(range(7, 22)):
        h = float(i >= 7)
        for j in range(-2, 3):
            box(
                "Deck" if abs(j) < 2 else "Hull",
                j * 1.39,
                h + 0.006,
                i + 0.50,
                1.373,
                0.012,
                0.983,
            )
        for side in [-1, 1]:
            box("Paint", side * 2.15, h + 0.016, i + 0.5, 0.14, 0.012, 0.99)
            box("Lamp", side * 2.33, h + 0.018, i + 0.5, 0.025, 0.013, 0.93)
            if i % 2 == 0:
                box(
                    "Aqua",
                    side * 0.23,
                    h + 0.018,
                    i + 0.54,
                    0.57,
                    0.018,
                    0.095,
                    yaw=-0.48 * side,
                )
    for side in (-1, 1):
        for i in range(13):
            d = i * 2 - 3
            h = 0 if d < 5 else 1
            x = side * 3.48
            solid(f"Rail{side}_{i}", "Carbon", (x, h + 0.39, d), (0.22, 0.80, 1.99))
            box("Steel", x, h + 0.83, d, 0.27, 0.078, 2)
            box("Aqua", x - 0.13 * side, h + 0.69, d, 0.025, 0.047, 1.88)
            box("Paint", x - 0.14 * side, h + 0.32, d - 0.89, 0.073, 0.64, 0.093)
            box("Hull", x + side * 0.19, h - 0.9, d, 0.58, 2.4, 0.28)
        # Repeated gantries frame a clear path to the end of the course.
        for d in (2.3, 8.5, 15.1):
            base = 0 if d < 5 else 1
            x = side * 3.24
            solid(f"Post{side}_{d}", "Hull", (x, base + 1.79, d), (0.42, 3.58, 0.48))
            box("Ceramic", x, base + 2, d - 0.29, 0.38, 2.9, 0.12)
            box("Paint", x, base + 1.1, d - 0.36, 0.4, 0.55, 0.09)
            box("Aqua", side * 3.003, base + 1.88, d - 0.26, 0.05, 3.22, 0.10)
            box("Carbon", side * 2.72, base + 4.0, d, 0.48, 1.84, 0.49, 0.695 * side)
            box(
                "Lamp",
                side * 2.59,
                base + 3.89,
                d - 0.258,
                0.061,
                1.47,
                0.045,
                0.695 * side,
            )
            box("Hull", side * 1.62, base + 4.65, d, 1.26, 0.42, 0.54)
            box("Amber", side * 1.66, base + 4.60, d - 0.28, 1.11, 0.072, 0.036)
            for k in range(6):
                box("Carbon", x, base + 2.38 + 0.104 * k, d - 0.36, 0.28, 0.046, 0.023)
            light(side * 2.76, base + 1.65, d, (27, 170, 255))
        # Service towers, split radiator fins and antenna arrays.
        for i in range(3):
            x = side * (8 + i % 2 * 2)
            d = 6.5 + i * 8.15
            high = 7 + i * 0.82
            box("Carbon", x, high / 2 - 7, d, 3.9, high + 14, 4.7)
            for j in range(-2, 3):
                box("Hull", x + j * 0.7, high / 2, d - 2.64, 0.58, high, 0.57)
                box("Steel", x + j * 0.7, high + 0.11, d - 2.64, 0.59, 0.22, 0.59)
                for k in range(4):
                    box(
                        "Aqua",
                        x + j * 0.70,
                        high - 0.61 - 0.29 * k,
                        d - 2.94,
                        0.39,
                        0.066,
                        0.07,
                    )
            box("Paint", x, high - 2.5, d - 2.99, 3.66, 0.35, 0.15)
            for j in range(5):
                box(
                    "Hull",
                    x - 2.03 * side,
                    high / 2 - 2,
                    d + j * 0.87 - 1.74,
                    0.22,
                    high + 4,
                    0.72,
                )
                box(
                    "Steel",
                    x - 2.15 * side,
                    high / 2 - 2,
                    d + j * 0.87 - 1.74,
                    0.055,
                    high + 4,
                    0.061,
                )
            for j in range(3):
                box(
                    "Window",
                    x - 2.19 * side,
                    high - 2.75 - j * 0.31,
                    d,
                    0.06,
                    0.10,
                    4.48,
                )
            box("Steel", x, high + 0.7, d, 0.09, 2.3, 0.09)
            box("Amber", x, high + 1.91, d, 0.13, 0.2, 0.13)
    # Instrumented approach ring and illuminated timing marks.
    for r, w, l, offset, color in [
        (3.49, 0.54, 0.7, 0, "Carbon"),
        (3.81, 0.16, 0.51, 0.08, "Steel"),
        (3.17, 0.09, 0.43, 0.01, "Lamp"),
        (3.37, 0.144, 0.1, -0.38, "Amber"),
        (3.65, 0.042, 0.08, -0.38, "Paint"),
    ]:
        ring(3.56, 18.6 + offset, r, w, l, color)
    for j in range(48):
        angle = math.tau * j / 48
        box(
            "Lamp" if j % 4 else "Amber",
            3.9 * math.cos(angle),
            3.56 + 3.9 * math.sin(angle),
            18.3,
            0.46 if j % 4 == 0 else 0.19,
            0.064,
            0.11,
            angle,
        )
    light(0, 2.1, 10.62, (255, 100, 26))
    light(0, 2.1, 17.92, (255, 116, 40))

    # Buildings and windows use a seeded layout, with an open central skyline.
    for x, top, d in ((-10, 15, 85), (-3.8, 11, 89), (4, 7, 92), (8, 9, 94)):
        box("Hull", x, top / 2 - 7, d, 5, top + 14, 6)
        box("Deck", x, top + 0.4, d, 3.2, 1.4, 4)
        box("Steel", x, top + 2, d, 0.17, 4, 0.17)
        box("Amber", x, top + 4.1, d, 0.3, 0.38, 0.3)
        for j in range(8):
            box("Window", x, top - 0.9 - j * 1.15, d - 3.1, 4.2, 0.24, 0.14)
    rng = random.Random(926)
    for i in range(90):
        x = rng.choice((-1, 1)) * rng.uniform(14, 86)
        d = rng.uniform(-25, 103)
        w = rng.uniform(3, 8)
        top = rng.uniform(0, 33) * min(1, abs(x) / 23)
        box("Hull" if i % 4 == 0 else "Carbon", x, top / 2 - 15, d, w, top + 30, w)
        box("Steel", x, top + 0.18, d, w * 0.91, 0.38, w * 0.91)
        if i % 3 == 0:
            box("Aqua", x, top - 0.9, d, w + 0.05, 0.139, w + 0.05)
        for j in range(11):
            if rng.random() < 0.30:
                continue
            box(
                "Window" if i % 5 else "Office",
                x,
                top - 2 - j * 1.8,
                d,
                w + 0.018,
                0.25,
                w + 0.018,
            )
    for color, boxes in detail.items():
        key = color + "Detail"
        register(key, color, boxes)
        actor(key, "StaticMeshActor", (0, 0, 0), mesh=key)
    character = dict(
        p=ue(0, 0.98, 0),
        yaw=-90,
        radius=34,
        half_height=96,
        base_eye_height=64,
        max_walk_speed=600,
        jump_z_velocity=420,
        gravity_scale=1,
        max_step_height=45,
        walkable_floor_z=0.71,
    )
    manifest = dict(
        version=1,
        source=dict(
            project="WalkLab",
            map="/Game/WalkLab/Rooftop",
            engine="Schwartz procedural fixture",
            units="cm",
            up="Z",
        ),
        actors=actors,
        meshes=meshes,
        startup=dict(
            status="spawned_character",
            source="map",
            player_start="PlayerStart",
            start_count=1,
            character=character,
        ),
        trigger_volumes=triggers,
        gameplay=rules,
        gravity_z=-980,
    )
    (folder / "scene.json").write_text(json.dumps(manifest, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    create(parser.parse_args().folder.resolve())
