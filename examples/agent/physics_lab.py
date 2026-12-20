"""Bundle local Schwartz physics examples into a standalone player."""

import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("vehicles", "radial", "fracture", "cloth"):
        parser.add_argument(key, type=Path, help=f"Converted {key} project directory")
    parser.add_argument("--course", type=Path, help="Converted Vehicle Advanced course level")
    parser.add_argument("--ragdoll", type=Path, help="Converted RagdollLab project")
    parser.add_argument("--out", type=Path, required=True, help="New HTML file")
    args = parser.parse_args()
    projects = [args.vehicles, args.radial, args.fracture, args.cloth]
    bonus = []
    if args.course:
        projects.append(args.course)
        bonus.append([
            "Course", "Terrain",
            "Press Play to drive the course. Use W/S to drive, A/D to steer and R to reset.",
            "The GameMode supplies the car. Saved Landscape heights support the wheels. Road splines use straight sections.",
        ])
    if args.ragdoll:
        projects.append(args.ragdoll)
        bonus.append([
            "Ragdoll", "22 joints",
            "Press Play to drop the rig. Press Escape and Play to repeat the fall.",
            "Each section follows a capsule from the Physics Asset. Seams can open as joints bend.",
        ])
    pages = [(project / "dist/index.html").read_text(encoding="utf-8") for project in projects]
    template = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    embedded = json.dumps(pages, ensure_ascii=True).replace("<", r"\u003c")
    with args.out.open("x", encoding="utf-8") as output:
        output.write(template.replace("__BONUS__", json.dumps(bonus)).replace("__PAGES__", embedded))


if __name__ == "__main__":
    main()
