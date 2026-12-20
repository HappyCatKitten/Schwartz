"""Create the Orbiter inspection project using the CLI and the editable scene format."""

import argparse
import json
import math
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def hangar(scene):
    actors = scene["actors"]
    actors[0].update(at=[0, -0.114, 0], color=[0.04, 0.055, 0.074], metallic=0.72, roughness=0.27)
    actors[1]["at"] = [0, 0.05, 5]
    scene["lighting"].update(ambient=0.56, elevation=56, power=5, exposure=0.02, bloom=0.15)
    steel = [0.105, 0.14, 0.18]
    graphite = [0.045, 0.063, 0.095]
    black = [0.02, 0.029, 0.042]
    ice = [0.21, 0.71, 1]
    amber = [1, 0.27, 0.036]

    def shape(key, at, size, tint, yaw=0, glow=0, kind="box", rough=0.32, metal=0.58):
        actors.append(
            dict(
                name=key,
                asset=kind,
                at=at,
                scale=size,
                rotation=[0, yaw, 0],
                color=tint,
                roughness=rough,
                metallic=metal,
                glow=glow,
                background=True,
            )
        )

    def radial(key, angle, radius, height, size, tint, **kwargs):
        a = math.radians(angle)
        shape(
            key, [radius * math.sin(a), height, radius * math.cos(a)], size, tint, angle, **kwargs
        )

    # Reuse the same wall and light meshes in each bay. Leave the roof open to the sun.
    for i in range(16):
        degrees = i * 22.5
        w = 3.58
        radial(f"bay-{i}", degrees, 8.82, 4, [w, 8, 0.26], graphite)
        radial(f"panel-{i}", degrees, 8.55, 2.8, [w - 0.22, 4.65, 0.25], steel)
        radial(f"door-{i}", degrees, 8.39, 2.7, [w - 0.32, 4.26, 0.12], graphite)
        radial(f"rib-{i}", degrees + 11.25, 8.49, 3.81, [0.29, 7.62, 0.55], black)
        radial(
            f"lamp-{i}",
            degrees + 11.25,
            8.19,
            3.4,
            [0.075, 4.4, 0.04],
            ice if i % 4 else amber,
            glow=2.2,
        )
        radial(f"rail-{i}", degrees, 8, 0.42, [w, 0.072, 0.07], ice, glow=1.6)
        radial(f"base-{i}", degrees, 8, 0.21, [w, 0.35, 0.19], black)
        for j in range(3):
            radial(f"vent-{i}-{j}", degrees, 8.27, 0.85 + j * 0.115, [w - 0.68, 0.047, 0.09], black)
        radial(f"floor-{i}", degrees, 5.26, 0.012, [0.03, 0.012, 5.46], black)
        radial(f"guide-{i}", degrees, 4.1, 0.022, [0.036, 0.01, 1.16], ice, glow=0.32)

    for i, (d, y, h, tint, glow) in enumerate(
        [
            (4.72, 0.055, 0.11, black, 0),
            (4.55, 0.119, 0.024, ice, 2),
            (4.51, 0.155, 0.05, graphite, 0),
            (4.17, 0.184, 0.015, steel, 0),
            (3.4, 0.202, 0.03, black, 0),
            (3.2, 0.222, 0.016, ice, 0.65),
            (3.16, 0.239, 0.018, graphite, 0),
        ]
    ):
        shape(f"pad-{i}", [0, y, 0], [d, h, d], tint, glow=glow, kind="cylinder", rough=0.27)
    for i in range(64):
        major = i % 8 == 0
        radial(
            f"tick-{i}",
            i * 360 / 64,
            1.91,
            0.195,
            [0.042, 0.006, 0.25 if major else 0.085],
            amber if major else ice,
            glow=1.35 if major else 0.38,
        )
    for key, pos, color, power, reach in [
        ("key", [-2.35, 1.95, -0.8], amber, 27, 6),
        ("edge", [2.5, 2.1, -0.82], [0.05, 0.65, 1], 48, 7),
        ("lens", [0, 1.38, 0.98], [0.06, 0.76, 1], 3.2, 2.3),
        ("fill", [-1.25, 3, 3.8], [0.72, 0.88, 1], 18, 5),
        ("wall", [-4, 1, -6], [0.08, 0.44, 1], 23, 5),
    ]:
        actors.append(dict(name=key, asset="light", at=pos, color=color, glow=power, range=reach))


def create(folder):
    def run(*args):
        subprocess.run([sys.executable, str(HERE.parents[1] / "schwartz"), *args], check=True)

    run("new", str(folder), "--empty", "--title", "Orbiter")
    run("--project", str(folder), "import", str(HERE / "orbiter.glb"))
    run("--project", str(folder), "place", "orbiter")
    run(
        "--project",
        str(folder),
        "camera",
        "--position",
        "2.45,2.52,5.25",
        "--target",
        "0,1.32,0",
        "--fov",
        "31",
    )
    source = folder / "schwartz.json"
    scene = json.loads(source.read_text())
    hangar(scene)
    source.write_text(json.dumps(scene, indent=2) + "\n")
    shots = [
        (0, [-3.6, 1.86, 3.8], [0, 1.43, 0], 38),
        (1.7, [-1.38, 1.52, 3.55], [0, 1.43, 0], 32),
        (3.3, [0.93, 1.73, 3.35], [0, 1.4, 0], 33),
        (5, [2.45, 2.52, 5.25], [0, 1.32, 0], 31),
    ]
    path = [dict(time=t, position=p, target=a, fov=f) for t, p, a, f in shots]
    (folder / "flight.json").write_text(json.dumps(path, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    create(parser.parse_args().folder.resolve())
