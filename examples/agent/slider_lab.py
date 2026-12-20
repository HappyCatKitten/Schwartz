"""Build the SliderLab release using only numerical data from a UE slider export.

    python examples/agent/slider_lab.py examples/agent/slider_lab_settings.json SliderLab
    ./schwartz --project SliderLab playtest --steps examples/agent/slider_lab_playtest.json

Open SliderLab/dist/index.html, click Play, and press E to launch the carriage.
The bundled settings contain only the two body poses and physics, gravity,
and the slider constraint from our Unreal 5.9 fixture export.

The input should contain a 72 cm vertical slider between two box bodies.
The model, materials and keyboard rule are authored here in Schwartz.
"""

import argparse
import sys
from collections import Counter, defaultdict
from functools import lru_cache
from math import cos, radians, sin
from pathlib import Path

import numpy as np
from scipy.spatial.transform import Rotation

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.agent import chaos
from tools.agent.assets import _Writer
from tools.agent.packager import build
from tools.agent.project import NAME, digest, new_project, project, read, write
from tools.agent.scene import primitive
from tools.agent.unreal import transform
from tools.surface_cook import vertices

# Linear reflectance, roughness, metallic, emission.
SURFACES = {
    "carbon": ((0.012, 0.018, 0.03), 0.41, 0.48, 0),
    "black": ((0.004, 0.008, 0.014), 0.28, 0.36, 0),
    "steel": ((0.08, 0.121, 0.18), 0.28, 0.72, 0),
    "chrome": ((0.54, 0.66, 0.72), 0.21, 0.82, 0),
    "porcelain": ((0.65, 0.78, 0.85), 0.29, 0.31, 0),
    "paint": ((1, 0.17, 0.009), 0.26, 0.41, 0),
    "copper": ((0.51, 0.13, 0.028), 0.26, 0.82, 0),
    "cyan": ((0.012, 0.69, 1), 0.19, 0.28, 3.8),
    "ice": ((0.39, 0.9, 1), 0.24, 0.38, 4),
    "amber": ((1, 0.26, 0.012), 0.25, 0.18, 4.4),
}
unit = lru_cache(maxsize=3)(primitive)


class Assembly:
    """Group procedural parts by surface so the carriage moves as one rigid body."""

    def __init__(self):
        self.parts = defaultdict(list)

    def add(self, material, at, size, angle=(0, 0, 0), kind="box"):
        attr, faces = unit(kind)
        matrix = Rotation.from_euler("xyz", angle, degrees=True).as_matrix().T
        data = {
            **attr,
            "POSITION": (attr["POSITION"] * size) @ matrix + at,
            "NORMAL": attr["NORMAL"] @ matrix,
            "TANGENT": np.column_stack(
                (attr["TANGENT"][:, :3] @ matrix, attr["TANGENT"][:, 3])
            ),
        }
        self.parts[material].append((data, faces))

    def export(self, folder, origin, scale):
        folder.mkdir(parents=True)
        materials = []
        info = {
            "version": 1,
            "source": "slider_lab.py",
            "texture_size": 64,
            "nodes": [],
            "layers": [],
            "material_names": list(self.parts),
            "materials": materials,
            "warnings": [],
        }
        writer = _Writer(folder, info)
        for slot, (name, parts) in enumerate(self.parts.items()):
            color, rough, metal, glow = SURFACES[name]
            materials.append([*color, -1, 1, rough, metal, glow, 0, 0, 1, 1])
            verts, faces = [], []
            offset = 0
            for data, triangles in parts:
                v, ix = vertices(data, triangles, slot)
                v[:, :3] = (v[:, :3] - origin) / scale
                verts.append(v)
                faces.append(ix + offset)
                offset += len(v)
            writer.mesh(np.vstack(verts), np.vstack(faces), name, 0, slot)
        writer.finish()


def carriage():
    model = Assembly()
    add = model.add
    add("black", (0, 0, 0), (1.43, 0.57, 0.53))
    add("paint", (0, 0, 0.03), (1.29, 0.70, 0.54))
    for sign in (-1, 1):
        add("steel", (0.66 * sign, 0, 0.03), (0.13, 0.74, 0.58))
        add("chrome", (0.69 * sign, 0, 0.05), (0.054, 0.66, 0.58))
        add("carbon", (0.50 * sign, 0, 0.32), (0.26, 0.41, 0.057))
        for i in range(-2, 3):
            add("amber", (0.50 * sign, i * 0.065, 0.354), (0.15, 0.024, 0.016))
        for y in (-0.265, 0.265):
            add("porcelain", (0.50 * sign, y, 0.318), (0.215, 0.082, 0.036))
            add(
                "black",
                (0.57 * sign, y, 0.345),
                (0.039, 0.015, 0.039),
                (90, 0, 0),
                "cylinder",
            )
    for d, z, material in (
        (0.73, 0.315, "black"),
        (0.66, 0.34, "chrome"),
        (0.605, 0.365, "steel"),
        (0.55, 0.388, "cyan"),
        (0.48, 0.405, "black"),
        (0.39, 0.425, "paint"),
        (0.32, 0.44, "carbon"),
    ):
        add(material, (0, 0, z), (d, 0.04, d), (90, 0, 0), "cylinder")
    for i in range(12):
        a = radians(i * 30)
        add(
            "chrome",
            (0.305 * cos(a), 0.305 * sin(a), 0.384),
            (0.025, 0.025, 0.025),
            (90, 0, 0),
            "cylinder",
        )
    for sign in (-1, 1):
        add(
            "ice",
            (0.042 * sign, 0.005, 0.471),
            (0.138, 0.033, 0.016),
            (0, 0, -sign * 46),
        )
    return model


def station():
    model = Assembly()
    add = model.add

    def disc(mat, d, y, h):
        add(mat, (0, y, 0), (d, h, d), kind="cylinder")

    # Brushed steel plinth and concentric induction rings.
    add("black", (0, -0.08, 0), (36, 0.1, 36))
    for i in range(-5, 6):
        for j in range(-4, 6):
            add("carbon", (i * 1.35, -0.015, j * 1.35), (1.335, 0.03, 1.335))
    for args in (
        ("steel", 5.2, 0.05, 0.1),
        ("cyan", 4.92, 0.109, 0.024),
        ("black", 4.83, 0.16, 0.09),
        ("steel", 4.55, 0.215, 0.035),
        ("carbon", 4.46, 0.24, 0.026),
        ("black", 3.42, 0.265, 0.035),
        ("amber", 3.27, 0.291, 0.02),
        ("steel", 3.22, 0.33, 0.06),
        ("carbon", 3.1, 0.37, 0.025),
    ):
        disc(*args)
    for i in range(72):
        t = radians(5 * i)
        add(
            "paint" if i % 6 == 0 else "chrome",
            (1.96 * sin(t), 0.262, 1.96 * cos(t)),
            (0.094 if i % 6 == 0 else 0.024, 0.015, 0.17 if i % 6 == 0 else 0.094),
            (0, 5 * i, 0),
        )

    # Gantry, polished guides, end stops and an illuminated travel scale.
    add("black", (0, 2.01, -0.48), (1.9, 2.95, 0.25))
    for i in range(25):
        add("steel", (0, 0.88 + i * 0.095, -0.34), (1.5, 0.047, 0.03))
    for s in (-1, 1):
        for y in (0.63, 3.38):
            add("steel", (0.61 * s, y, -0.04), (1.33, 0.38, 0.99))
            add("black", (0.61 * s, y, 0.46), (1.2, 0.2, 0.04))
            for i in range(9):
                add(
                    "paint",
                    (s * (0.12 + i * 0.116), y, 0.493),
                    (0.059, 0.157, 0.021),
                    (0, 0, -s * 28),
                )
        add("chrome", (0.77 * s, 2, -0.01), (0.12, 2.43, 0.12), kind="cylinder")
        add("carbon", (0.98 * s, 2, -0.06), (0.29, 2.48, 0.61))
        add("steel", (1.08 * s, 2, 0.19), (0.17, 2.43, 0.14))
        add("cyan", (1.08 * s, 2, 0.27), (0.025, 2.35, 0.03))
        for i in range(19):
            y = 1.30 + 0.08 * i
            add(
                "amber" if i in (0, 18) else "porcelain",
                (0.945 * s, y, 0.26),
                (0.145 if i % 3 == 0 else 0.068, 0.018, 0.016),
            )
        for y in (0.95, 3.09):
            add("paint", (1.02 * s, y, 0.01), (0.42, 0.27, 0.68))
            add("black", (1.02 * s, y, 0.361), (0.30, 0.138, 0.025))
            add("ice", (1.02 * s, y, 0.38), (0.21, 0.036, 0.014))
        add("steel", (1.5 * s, 1.04, -0.16), (0.23, 1.52, 0.38), (0, 0, s * 32))
    # Segmented halo against an industrial back wall.
    for i in range(-22, 23):
        theta = radians(i * 5)
        for radius, depth, thick, mat in (
            (1.85, -0.91, 0.24, "steel"),
            (1.79, -0.755, 0.042, "cyan"),
            (1.98, -0.92, 0.033, "chrome"),
        ):
            add(
                mat,
                (radius * sin(theta), 1.92 + radius * cos(theta), depth),
                (radius * 0.082, thick, 0.22 if mat == "steel" else 0.042),
                (0, 0, -5 * i),
            )
        if i % 3 == 0:
            add(
                "carbon",
                (1.91 * sin(theta), 1.92 + 1.91 * cos(theta), -0.75),
                (0.056, 0.32, 0.115),
                (0, 0, -5 * i),
            )
    add("black", (0, 4, -4.25), (30, 12, 0.28))
    for i in range(-10, 11):
        x = i * 1.1
        add("carbon", (x, 3.4, -3.9), (1.06, 7, 0.34))
        for s in (-1, 1):
            add("steel", (x + s * 0.43, 3.3, -3.68), (0.07, 7, 0.12))
        if i % 3:
            add("cyan", (x, 2.6, -3.705), (0.024, 3.6, 0.035))
    return model


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    source = read(args.scene)
    (raw,) = [j for j in source["constraints"] if j["kind"] == "slider"]
    names = {raw["a"]: "Gantry", raw["b"]: "Carriage"}
    parts = {a["name"]: a for a in source["actors"] if a["name"] in names}
    bodies = {
        names[key]: chaos.import_body(a["physics"], names[key], [], Counter())
        for key, a in parts.items()
    }
    joint = chaos.import_joint(raw, names, bodies)
    if (
        joint["axis"] != [0, 1, 0]
        or joint["travel"] != 0.72
        or bodies["Carriage"]["mass"] != 3
    ):
        raise ValueError("Use the 3 kg, 72 cm vertical slider fixture")
    root = args.out.resolve()
    new_project(root, "SliderLab", True)
    doc = project(root)
    doc.update(
        terrain="void",
        actors=[],
        chaos={"gravity": -source["gravity_z"] * 0.01, "joints": [joint]},
    )
    center = np.array(joint["anchor"])
    for key, name in names.items():
        pose = transform(parts[key])
        folder = root / "assets" / name
        model = station() if name == "Gantry" else carriage()
        origin = (
            np.asarray(pose["at"]) - center * [1, 0, 1]
            if name == "Gantry"
            else np.zeros(3)
        )
        model.export(folder, origin, pose["scale"])
        doc["assets"][name] = {
            "source": "slider_lab.py",
            "sha256": digest(folder / "asset.json"),
        }
        doc["actors"].append(
            {"name": name, "asset": name, **pose, "physics": bodies[name]}
        )
    for i, (p, c, w, r) in enumerate(
        (
            ((-1.6, 2.6, 1.7), (0.03, 0.55, 1), 11, 3.8),
            ((1.3, 1.85, 1.4), (1, 0.23, 0.04), 6, 2.7),
            ((0, 3.65, 4.3), (0.45, 0.79, 1), 8, 3.8),
            ((0, 2, 0.9), (0.02, 0.66, 1), 10, 3.1),
        )
    ):
        doc["actors"].append(
            {
                "name": f"Light{i}",
                "asset": "light",
                "at": p,
                "color": c,
                "range": r,
                "glow": w,
            }
        )
    doc["camera"] = {"position": [2.3, 2.85, 8.35], "target": [0, 1.9, 2.30], "fov": 40}
    doc["lighting"].update(
        ambient=0.44, power=2.8, elevation=48, azimuth=142, exposure=-0.25, bloom=0.22
    )
    doc["gameplay"] = [
        {
            "event": "key_pressed",
            "code": "KeyE",
            "actions": [
                {"kind": "add_impulse", "target": "Carriage", "impulse": [0, 24, 0]}
            ],
        }
    ]
    write(root / NAME, doc)
    print(build(root))


if __name__ == "__main__":
    main()
