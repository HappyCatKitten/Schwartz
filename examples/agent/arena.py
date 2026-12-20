"""Build the Relay Arena variant of the six-check starter using only Schwartz primitives.

Run python examples/agent/arena.py PATH with a fresh project directory.
"""

import argparse
import json
from math import cos, radians, sin
from pathlib import Path
import shutil
import subprocess
import sys

NIGHT = [0.023, 0.035, 0.063]
STEEL = [0.125, 0.173, 0.23]
ALLOY = [0.32, 0.405, 0.5]
PAINT = [0.91, 0.27, 0.025]
CYAN = [0.025, 0.83, 1]
ICE = [0.64, 0.925, 1]
BLUE = [0.04, 0.45, 1]
AMBER = [1, 0.36, 0.045]
HOT = [1, 0.68, 0.22]


def arena(scene):
    actors = scene["actors"]
    floor, start, core, goal, _ = actors
    actors[:] = [floor, start, core, goal]
    floor.update(at=[0, -0.116, 0], color=NIGHT, metallic=0.82, roughness=0.19)
    core.update(
        asset="sphere",
        at=[0, 1.46, 0],
        scale=[1.29] * 3,
        color=AMBER,
        glow=0.34,
        roughness=0.17,
        metallic=0.72,
        amplitude=0.12,
    )
    goal.update(at=[0, 0.078, -3.7], scale=[1.82, 0.018, 1.82], color=CYAN, glow=1.55)
    scene["camera"] = dict(position=[4.08, 2.23, 3.28], target=[0, 1.52, -1.72], fov=48.5)
    scene["lighting"].update(ambient=0.35, power=2.3, elevation=56, exposure=-0.15, bloom=0.2)

    def shape(
        name,
        position,
        size,
        color,
        glow=0,
        rotation=(0, 0, 0),
        kind="box",
        metal=0.65,
        rough=0.29,
        fixed=False,
    ):
        item = dict(
            name=name,
            asset=kind,
            at=position,
            scale=size,
            rotation=rotation,
            color=color,
            roughness=rough,
            metallic=metal,
            background=True,
        )
        if glow:
            item["glow"] = glow
        if fixed:
            item["body"] = "fixed"
        actors.append(item)

    def light(name, at, color, power, reach):
        actors.append(dict(name=name, asset="light", at=at, color=color, glow=power, range=reach))

    # Polished track, joint gaps, runway inlays and a repeated arrow motif.
    for i in range(-5, 6):
        for j in range(-4, 5):
            shape(
                f"deck-{i}-{j}",
                (j * 1.56, 0.011, i * 1.8),
                (1.545, 0.014, 1.783),
                STEEL if abs(j) < 2 else NIGHT,
                metal=0.8,
                rough=0.16,
            )
    for side in (-1, 1):
        for x, y, width, tint, power in [
            (1.59, 0.025, 0.21, NIGHT, 0),
            (1.52, 0.035, 0.041, CYAN, 1.65),
            (1.66, 0.035, 0.019, ICE, 0.73),
            (3.15, 0.024, 0.045, BLUE, 1.55),
        ]:
            shape(f"lane-{side}-{x}", (side * x, y, 0), (width, 0.009, 18), tint, power)
        for i in range(14):
            z = 7.8 - i * 1.13
            tint = AMBER if z > 0 else CYAN
            shape(
                f"flash-{side}-{i}",
                (side * 1.92, 0.028, z),
                (0.088, 0.01, 0.37),
                tint,
                1.8,
                (0, side * 33, 0),
            )
        for i in range(6):
            shape(
                f"arrow-{side}-{i}",
                (side * 0.152, 0.026, i * 0.71 + 1.8),
                (0.36, 0.01, 0.062),
                AMBER,
                1.7,
                (0, -side * 33, 0),
            )

    # Two mechanically distinct stations, both clear of the player's path.
    def disk(key, z, diameter, bottom, height, color, glow=0):
        shape(
            key,
            (0, bottom + height / 2, z),
            (diameter, height, diameter),
            color,
            glow,
            kind="cylinder",
            rough=0.23,
        )

    disk("collector-base", 0, 2.59, 0.02, 0.06, NIGHT)
    disk("collector-band", 0, 2.48, 0.08, 0.044, AMBER, 3.2)
    disk("collector-rim", 0, 2.51, 0.124, 0.04, STEEL)
    disk("collector-inlay", 0, 2.19, 0.164, 0.017, HOT, 2.4)
    disk("collector-face", 0, 2.12, 0.182, 0.025, NIGHT)
    disk("collector-glass", 0, 1.55, 0.207, 0.014, PAINT, 1.4)
    disk("collector-plate", 0, 1.48, 0.221, 0.015, NIGHT)
    disk("collector-iris", 0, 0.76, 0.236, 0.015, HOT, 3.6)
    disk("receiver-ring", -3.7, 2.52, 0.02, 0.024, CYAN, 2.8)
    disk("receiver-metal", -3.7, 2.41, 0.044, 0.018, STEEL)
    # Short amber filaments over the emitter stay on after the pickup.
    for i in range(23):
        a = i * 2.4
        h = 0.31 + (i * 13 % 23) * 0.019
        r = 0.4 * (0.4 + (i % 7) * 0.11)
        shape(
            f"spark-{i}",
            (sin(a) * r, h, cos(a) * r),
            (0.012, 0.024 + i % 4 * 0.012, 0.012),
            HOT if i % 3 else AMBER,
            2.6,
        )
        actors[-1].update(action="hover", amplitude=0.034, speed=1.6 + i % 7)
    for i in range(48):
        angle = i * 7.5
        a = radians(angle)
        major = i % 4 == 0
        for key, z, radius, y, color in [
            ("hot", 0, 0.936, 0.213, AMBER),
            ("cold", -3.7, 1.065, 0.067, ICE),
        ]:
            shape(
                f"{key}-mark-{i}",
                (radius * sin(a), y, z + radius * cos(a)),
                (0.042 if major else 0.023, 0.008, 0.18 if major else 0.085),
                color,
                1.8 if major else 0.62,
                (0, angle, 0),
            )

    # Tangential rectangular segments leave the middle open for the player.
    def arc(name, z, radius, width, depth, color, glow=0, segments=48, fraction=1):
        for i in range(segments):
            angle = 360 * i / segments
            a = radians(angle)
            y = 1.91 + radius * cos(a)
            if y < -0.38:
                continue
            shape(
                f"{name}-{i}",
                (radius * sin(a), y, z),
                (2 * radius * sin(radians(180 / segments)) * fraction, width, depth),
                color,
                glow,
                (0, 0, -angle),
            )

    arc("arch", -4.95, 2.51, 0.79, 0.75, NIGHT, segments=32, fraction=1.18)
    arc("shield", -4.49, 2.58, 0.49, 0.25, STEEL, segments=24, fraction=0.94)
    arc("rim", -4.364, 2.79, 0.048, 0.025, BLUE, 1.4, segments=24, fraction=0.7)
    arc("dial", -4.35, 2.57, 0.21, 0.045, ALLOY, segments=64, fraction=0.15)
    arc("lock", -4.32, 2.57, 0.29, 0.074, ICE, 2.6, segments=16, fraction=0.115)
    arc("gate", -4.47, 2.267, 0.13, 0.26, CYAN, 4.1)
    arc("glint", -4.65, 2.117, 0.034, 0.022, ICE, 2.6)
    for i in range(4):
        z = -5.8 - i * 1.7
        arc(f"tunnel-{i}", z, 2.52, 0.78, 0.48, NIGHT, segments=20, fraction=1.21)
        arc(f"halo-{i}", z + 0.2, 2.11, 0.052, 0.052, BLUE, 2.4, segments=36, fraction=0.92)
    shape("back", (0, 3.3, -13.1), (15, 7, 0.21), NIGHT, fixed=True)
    shape("start-wall", (0, 3.3, 9.1), (15, 7, 0.21), NIGHT, fixed=True)
    shape("ceiling", (0, 6.62, -2), (15, 0.25, 23), NIGHT)
    for side in (-1, 1):
        shape(f"gate-wall-{side}", (side * 4.92, 3.1, -6.16), (5.4, 6.2, 0.36), STEEL)
        shape(f"rail-{side}", (side * 6.95, 3.2, -2), (0.24, 6.55, 23), NIGHT, fixed=True)
        for x in (3.3, 3.65, 4.85, 5.2):
            shape(f"column-{side}-{x}", (side * x, 3.14, -5.56), (0.29, 6.28, 0.9), NIGHT)
            shape(
                f"slash-{side}-{x}",
                (side * x, 2.37, -5.08),
                (0.062, 3.61, 0.044),
                CYAN if x < 4 else AMBER,
                3,
            )
        for i in range(9):
            z = -8.7 + 2.12 * i
            key = f"wall-{side}-{i}"
            shape(key, (side * 6.68, 3.1, z), (0.23, 6.4, 2.04), STEEL)
            shape(key + "-trim", (side * 6.51, 2.92, z), (0.16, 5, 1.84), NIGHT)
            shape(key + "-plate", (side * 6.39, 2.1, z), (0.12, 3.1, 1.52), STEEL)
            shape(key + "-mark", (side * 6.28, 3.72, z), (0.12, 0.126, 1.52), PAINT)
            shape(key + "-cap", (side * 6.25, 0.31, z), (0.5, 0.62, 1.94), NIGHT)
            shape(key + "-strip", (side * 5.98, 0.58, z), (0.05, 0.045, 1.85), BLUE, 1.95)
            shape(
                key + "-brace",
                (side * 5.95, 2.75, z + 1),
                (0.5, 5.7, 0.37),
                NIGHT,
                rotation=(0, 0, -side * 12),
            )
            shape(
                key + "-lit",
                (side * 5.674, 2.69, z + 1),
                (0.066, 4.61, 0.069),
                AMBER if i % 3 else ICE,
                3.1,
                (0, 0, -side * 12),
            )
            shape(
                key + "-arch",
                (side * 4.8, 5.66, z + 1),
                (2.91, 0.41, 0.42),
                ALLOY,
                rotation=(0, 0, -side * 33),
            )
            shape(key + "-over", (side * 2.25, 6.3, z), (0.32, 0.25, 1.79), ICE, 1.56)
            shape(key + "-beam", (side * 2.57, 6.14, z + 1), (5.15, 0.38, 0.42), NIGHT)
            for j in range(4):
                shape(
                    f"{key}-vent-{j}",
                    (side * 6.24, 0.94 + 0.145 * j, z),
                    (0.21, 0.064, 1.36),
                    NIGHT,
                )
        for z in (-4.2, -0.2, 3.8, 7.8):
            light(f"bay-{side}-{z}", [side * 5.39, 2.04, z], AMBER, 18, 4.1)
        light(f"portal-{side}", [side * 1.95, 1.75, -4.11], CYAN, 47, 6)
        light(f"runway-{side}", [side * 1.89, 0.43, 3.2], BLUE, 16, 4.3)
    light("cold", [0, 0.87, -3.7], CYAN, 17, 4.2)
    light("arc", [0, 4, -4.3], CYAN, 49, 5.5)
    light("core-light", [0, 0.75, 0], AMBER, 8, 3.2)
    light("top", [-1.6, 3.45, 1.2], ICE, 19, 5.9)
    light("fill", [2.4, 2.23, 1.3], HOT, 22, 4.9)
    light("rim", [-1.2, 1.53, -0.83], AMBER, 12, 3.2)


def create(folder, cli):
    def run(*args):
        subprocess.run([sys.executable, str(cli), "--project", str(folder), *args], check=True)

    subprocess.run(
        [sys.executable, str(cli), "new", str(folder), "--title", "Relay Arena"], check=True
    )
    source = folder / "schwartz.json"
    scene = json.loads(source.read_text())
    arena(scene)
    source.write_text(json.dumps(scene, indent=2) + "\n")
    run("build", "--web")
    run("inspect", "--camera", "scene", "--width", "1440", "--height", "810")
    shutil.copyfile(folder / ".schwartz/inspect/angle-01.png", folder / "hero.png")
    run("playtest", "--width", "480", "--height", "270")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--cli", type=Path, default=Path(__file__).resolve().parents[2] / "schwartz"
    )
    args = parser.parse_args()
    create(args.folder.resolve(), args.cli.resolve())
