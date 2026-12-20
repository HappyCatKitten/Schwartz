"""Stage the two imported CollisionLab maps with original Schwartz geometry.

python3 examples/agent/blueprint_lab.py ../BlueprintLab ../BlueprintShowcase

The source is a conversion of chaos_fixture.py --gameplay. Keep the saved
Level Blueprint actions, physics proxies, transforms and map routes intact.
Only publish the resulting dist directory. Never copy source mesh data.
"""

import argparse
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.unreal_batch import _page

DARK = [0.07, 0.095, 0.14]
IRON = [0.18, 0.23, 0.32]
SILVER = [0.65, 0.77, 0.85]
CYAN = [0.03, 0.85, 1]
CORAL = [1, 0.22, 0.045]
GOLD = [1, 0.59, 0.06]


def stage_level(src, dst, second):
    data = read(src / NAME)
    scene = {
        k: data[k] for k in ("version", "terrain", "chaos", "gameplay") if k in data
    }
    scene.update(
        title="Phase 02" if second else "Phase 01",
        assets={},
        materials={},
        actors=[],
        camera=dict(position=[-10, 4.3, -3.2], target=[0, 1.65, -0.5], fov=35),
        lighting=dict(
            azimuth=-48,
            elevation=56,
            power=3.0,
            ambient=0.33,
            exposure=-0.26,
            contrast=1.08,
            saturation=1.03,
            bloom=0.8,
            vignette=0.27,
            fog=0,
        ),
    )
    if second:
        scene["camera"] = dict(position=[-7, 2.45, 0], target=[0, 1.5, 0], fov=40)
    accent = GOLD if second else CYAN
    warm = CYAN if second else CORAL
    actors = scene["actors"]
    for obj in data["actors"]:
        if obj["asset"] == "light":
            continue
        actor = {k: obj[k] for k in ("name", "at", "rotation", "scale", "physics")}
        shape = actor["physics"]["shape"]
        if shape not in ("box", "sphere"):
            raise ValueError(f"Unexpected CollisionLab shape {shape}")
        color = {
            "Floor": DARK,
            "Landing": DARK,
            "DropSphere": CYAN,
            "Orb": GOLD,
            "BreakBlock": GOLD,
            "DropBox": CORAL,
            "Pendulum": CORAL,
        }.get(actor["name"], SILVER)
        actor.update(
            asset=shape,
            color=color,
            metallic=0.42,
            roughness=0.24,
            glow=0.18 if shape == "sphere" else 0,
        )
        actors.append(actor)

    def prop(at, scale, color, glow=0, angle=0, asset="box"):
        actors.append(
            dict(
                name=f"Lab{len(actors)}",
                at=at,
                scale=scale,
                color=color,
                rotation=[0, angle, 0],
                asset=asset,
                roughness=0.32,
                metallic=0.38,
                glow=glow,
            )
        )

    def lamp(at, color, energy, radius):
        actors.append(
            dict(
                name=f"Lamp{len(actors)}",
                asset="light",
                at=at,
                color=color,
                glow=energy,
                range=radius,
            )
        )

    def ring(x, y, z, radius, width, color, light=0, gap=0):
        for i in range(48):
            if gap and i % gap == 0:
                continue
            t = math.tau * i / 48
            prop(
                [x + radius * math.cos(t), y, z + radius * math.sin(t)],
                [width, width, math.tau * radius / 48 * 1.01],
                color,
                light,
                -360 * i / 48,
            )

    # Floor registration marks and instrument bay. All trim is decorative.
    for i in range(-4, 5):
        prop([i, 0.003, 0], [0.015, 0.006, 9], IRON)
        prop([0, 0.003, i], [9, 0.006, 0.015], IRON)
    for i in range(-20, 21):
        prop(
            [-2.4, 0.005, i * 0.2],
            [0.22 if i % 5 == 0 else 0.075, 0.005, 0.022],
            SILVER,
        )
    for z in (-4.45, 4.45):
        prop([0, 0.005, z], [8.98, 0.008, 0.035], warm, 2.5)
        for i in range(12):
            prop([i * 0.28 - 3.8, 0.01, z * 0.94], [0.13, 0.012, 0.23], GOLD, angle=28)
    prop([5.4, 2.1, 0], [0.25, 12, 38], DARK)
    for i in range(-10, 11):
        z = i * 1.32
        prop([5.2, 2.5, z], [0.29, 5, 1.26], IRON if i % 4 == 0 else DARK)
        prop([4.99, 2.5, z], [0.14, 4.9, 1.17], DARK)
        prop([4.91, 3.6, z], [0.04, 0.035, 1.05], accent, 3.1)
        for j in range(6):
            prop([4.9, 1.6 + j * 0.13, z], [0.06, 0.045, 0.86], IRON)
        if i % 3 == 0:
            prop([4.86, 2.05, z + 0.55], [0.08, 3.96, 0.042], accent, 2.3)
    for z in (-7.5, 7.5):
        prop([2.4, 2.3, z], [14, 8, 0.2], IRON)
        for y in (0.32, 3.75):
            prop([2.4, y, z * 0.98], [14, 0.06, 0.1], warm, 2.5)
    z = 0 if second else -0.24
    ring(0, 0.016, z, 1.09, 0.027, accent, 3.4)
    ring(0, 0.018, z, 1.24, 0.032, SILVER, gap=4)
    ring(0, 0.016, z, 1.37, 0.02, warm, 1.8, gap=6)
    if second:
        for i in range(3):
            ring(0, 1.3 + i * 0.34, z, 1.56 - 0.08 * i, 0.025, GOLD, 3.6, gap=8)
    else:
        # Mark the actual vertical extent of the imported box trigger.
        gate = scene["chaos"]["channels"]["volumes"][0]
        for sign in (-1, 1):
            ring(
                0,
                gate["at"][1] + sign * gate["half"][1],
                z,
                0.89,
                0.017,
                CYAN,
                1.6,
                gap=4,
            )
        for pos in (-3.75, 1.68):
            prop([2.63, 3.575, pos], [4.5, 0.17, 0.18], IRON)
            prop([2.63, 3.48, pos], [4.5, 0.026, 0.08], CORAL, 4)
    lamp([-2, 4.7, -2.6], [1, 0.88, 0.73], 38, 9)
    lamp([2.7, 2.8, 0], accent, 26, 6)
    lamp([-1, 3.1, 3.5], warm, 20, 5)
    lamp([0, 0.34, z], accent, 1.4, 2.1)
    write(dst / NAME, scene)
    return Path(build(dst)["html"])


def stage(source, out):
    if out.exists():
        raise ValueError("Choose a fresh output directory")
    report = read(source / "conversion/report.json")
    maps = report["maps"]
    expected = ["/Game/Maps/CollisionLab", "/Game/Maps/NextLab"]
    if [m["map"] for m in maps] != expected or maps[0].get("routes") != {
        "NextLab": "level-0002"
    }:
        raise ValueError("Expected the two-map CollisionLab fixture with OpenLevel")
    rows = []
    for i, item in enumerate(maps):
        key = f"level-{i + 1:04d}"
        source_level = source / "levels" / key
        path = stage_level(source_level, out / "levels" / key, bool(i))
        write(out / "dist" / (key + ".html"), path.read_bytes())
        rows.append(dict(id=key, level=item["map"], routes=item.get("routes", {})))
    write(out / "dist/index.html", _page("unreal_levels.html", "Blueprint Lab", rows))
    write(out / "conversion/report.json", dict(built=True, failed=0, maps=maps))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("out", type=Path)
    args = cli.parse_args()
    stage(args.source.resolve(), args.out.resolve())
