"""Restage the converted FlowLab Level Blueprint in a procedural Schwartz lab.

    python3 examples/agent/flow_lab.py ../FlowLab ../FlowShowcase

Only the two event trees and their variables come from the converted map.
The terminal sculptures illustrate the two branches. The live inspector
shows which branch is active when K is pressed.
"""

import argparse
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.agent.packager import build
from tools.agent.project import NAME, read, write

INK = (0.014, 0.023, 0.043)
CARBON = (0.042, 0.064, 0.097)
STEEL = (0.16, 0.22, 0.32)
SILVER = (0.57, 0.71, 0.86)
ICE = (0.52, 0.86, 1)
CYAN = (0.005, 0.72, 1)
PINK = (1, 0.025, 0.29)


def stage(source, out):
    if out.exists():
        raise ValueError("Choose a fresh output directory")
    data = read(source / NAME)
    if {v["name"] for v in data.get("gameplay_variables", [])} != {
        "PressCount",
        "bArmed",
    } or not any(r.get("code") == "KeyK" for r in data.get("gameplay", [])):
        raise ValueError("Expected the converted blueprint_flow_fixture.py map")
    actors = []

    def part(at, scale, color, glow=0, angle=0, asset="box", rough=0.28):
        actors.append(
            {
                "name": f"Part{len(actors)}",
                "asset": asset,
                "at": at,
                "scale": scale,
                "rotation": [0, 0, angle],
                "color": color,
                "roughness": rough,
                "metallic": 0.58,
                "glow": glow,
            }
        )

    def lamp(at, color, power, radius):
        actors.append(
            {
                "name": f"Lamp{len(actors)}",
                "asset": "light",
                "at": at,
                "color": color,
                "glow": power,
                "range": radius,
            }
        )

    def halo(x, y, z, radius, width, depth, color, glow=0, segments=48, gap=0):
        for i in range(segments):
            if gap and i % gap == 0:
                continue
            t = math.tau * i / segments
            part(
                (x + radius * math.cos(t), y + radius * math.sin(t), z),
                (width, math.tau * radius / segments * 1.01, depth),
                color,
                glow,
                math.degrees(t),
            )

    # Polished black deck with a split power bus and recessed toe lighting.
    for i in range(-6, 7):
        for j in range(-4, 6):
            part((i * 1.3, -0.07, j * 1.3), (1.289, 0.14, 1.289), CARBON, rough=0.15)
    part((0, 0.006, 2.8), (0.04, 0.008, 4), ICE, 1.9)
    for sign, color in ((-1, CYAN), (1, PINK)):
        x = sign * 2.13
        part((sign * 1.06, 0.007, 0.84), (2.18, 0.009, 0.042), color, 3.2)
        part((sign * 3.89, 0.008, -0.6), (0.034, 0.014, 9.6), color, 2.5)
        for i in range(16):
            part((sign * 4.12, 0.006, 3.8 - i * 0.4), (0.22, 0.01, 0.039), STEEL)

        # Stacked electrode plinth and the field around its suspended core.
        for y, diameter, height, surface, glow in (
            (0.11, 2.76, 0.22, INK, 0),
            (0.23, 2.65, 0.045, color, 2.8),
            (0.33, 2.53, 0.16, STEEL, 0),
            (0.42, 2.22, 0.07, INK, 0),
            (0.49, 1.51, 0.075, color, 1.8),
            (0.59, 1.41, 0.16, CARBON, 0),
            (0.69, 1.18, 0.04, SILVER, 0),
            (0.72, 0.85, 0.03, color, 4),
        ):
            part(
                (x, y, 0), (diameter, height, diameter), surface, glow, asset="cylinder"
            )
        y = 2.08
        halo(x, y, -0.35, 1.42, 0.26, 0.36, INK)
        halo(x, y, -0.14, 1.49, 0.082, 0.16, STEEL, gap=8)
        halo(x, y, -0.15, 1.34, 0.045, 0.075, color, 3.8, gap=12)
        halo(x, y, -0.04, 1.17, 0.032, 0.03, color, 2.4, segments=64, gap=8)
        for i in range(12):
            t = math.tau * i / 12
            at = (x + 1.42 * math.cos(t), y + 1.42 * math.sin(t))
            part((*at, -0.06), (0.36, 0.20, 0.34), STEEL, angle=30 * i)
            part((*at, 0.125), (0.15, 0.046, 0.018), color, 2.8, 30 * i)
        part((x, y, 0), (1.51, 1.51, 1.51), color, 0.45, asset="sphere", rough=0.19)
        for dy in (-0.17, 0, 0.17):
            d = 2 * math.sqrt(0.76**2 - dy**2)
            part((x, y + dy, 0), (d, 0.038, d), color, 3.4, asset="cylinder")
        for i in range(3):
            part(
                (x, y - 1.22 + i * 0.15, 0),
                (0.66 - i * 0.14, 0.02, 0.66 - i * 0.14),
                color,
                2.1,
                asset="cylinder",
            )
        lamp((x, 1.16, 0.76), color, 3.5, 2.5)
        lamp((x * 1.12, 2.65, -1.3), color, 30, 5.2)
        lamp((x * 0.81, 3.64, 1.42), ICE, 6, 3.5)

        # A branching conductor feeds the two outer terminals.
        part((sign * 0.57, 1.46, 0), (0.17, 1.49, 0.18), STEEL, angle=-sign * 45)
        part((sign * 0.57, 1.46, 0.107), (0.044, 1.49, 0.03), color, 3, -sign * 45)
    part((0, 0.55, 0), (0.29, 1.1, 0.32), CARBON)
    part((0, 0.55, 0.17), (0.05, 1.1, 0.032), ICE, 2)
    for size, z, color, glow in (
        (0.79, 0.16, STEEL, 0),
        (0.68, 0.23, INK, 0),
        (0.52, 0.28, ICE, 2.4),
        (0.41, 0.31, INK, 0),
    ):
        part((0, 0.98, z), (size, size, 0.08), color, glow, 45)

    # Ribbed containment chamber behind the fork.
    part((0, 8, -4.42), (32, 22, 0.4), INK)
    for i in range(-14, 15):
        x = i * 0.76
        part((x, 3, -4.1), (0.72, 7.2, 0.31), CARBON)
        part((x, 3, -3.93), (0.52, 7, 0.06), INK)
        if abs(i) % 5 == 2:
            part((x, 2.42, -3.87), (0.022, 4.4, 0.03), CYAN if i < 0 else PINK, 2.1)
    for sign in (-1, 1):
        for i in range(13):
            part((sign * 5.67, 0.63 + i * 0.276, -3.49), (2.12, 0.124, 0.29), STEEL)
        part((sign * 6.14, 2.27, -3.24), (0.54, 4.5, 0.34), INK)
        part((sign * 6.14, 2.24, -3.04), (0.063, 4.12, 0.07), ICE, 2)
    for i in range(11):
        part(
            (0, 0.65 + i * 0.333, -3.74),
            (0.36 if i % 5 == 0 else 0.17, 0.028, 0.02),
            SILVER,
            0.57,
        )
    for y in (0.26, 4.58, 4.88):
        part((0, y, -3.67), (21, 0.2, 0.36), STEEL)
    lamp((0, 5.1, 2.2), ICE, 15, 8)
    scene = {
        "title": "Flow Lab",
        "version": data["version"],
        "actors": actors,
        "terrain": "void",
        "assets": {},
        "materials": {},
        "gameplay": data["gameplay"],
        "gameplay_variables": data["gameplay_variables"],
        "camera": {"position": [0, 3.0, 7.95], "target": [0, 1.75, 0], "fov": 37},
        "lighting": {
            "azimuth": -42,
            "elevation": 53,
            "power": 2.4,
            "ambient": 0.38,
            "exposure": -0.42,
            "contrast": 1.06,
            "bloom": 0.38,
            "vignette": 0.27,
            "fog": 0,
        },
    }
    write(out / NAME, scene)
    return build(out)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("out", type=Path)
    args = cli.parse_args()
    print(stage(args.source.resolve(), args.out.resolve()))
