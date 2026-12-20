"""Stage only the release players for the six Physics Lab scenes and DriveLab."""

import argparse
import hashlib
import json
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

# Public metadata is deliberately independent of the private conversion reports.
DEMOS = (
    ("course", "Vehicle course", "127 × 127", "Drive the imported test track with W, A, S and D. Brake with Space.", None),
    ("ragdoll", "Ragdoll", "23 capsules", "Watch 22 joints limit the fall of a segmented mesh. Restart to drop it again.", "RagdollLab"),
    ("cloth", "Cloth", "150 particles", "Press G to send a gust through the pinned fabric.", "ClothLab"),
    ("fracture", "Fracture", "2 bonds", "Press I to strike the stack and break its welded joints.", "ShardLab"),
    ("radial", "Radial force", "Impulse", "Press B to launch the blue ball after it settles.", "ChaosLab"),
    ("vehicle", "Suspension", "4 wheels", "Watch each tyre make contact. Drive with W and reset with R.", "SportsCar"),
)


def stage(projects, drive, output):
    if output.exists():
        raise ValueError("Choose a new physics directory")
    report = json.loads((drive / "conversion/report.json").read_text())
    levels = report["maps"]
    if report["failed"] or len(levels) != 3:
        raise ValueError("Expected the three-map startup fixture")
    course = next(m for m in levels if m["map"] == "/Game/VehicleTemplate/Maps/Lvl_VehicleBasic")
    if course["stats"].get("heightfields") != 1:
        raise ValueError("The course requires Landscape collision")
    output.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=output.parent) as tmp:
        root = Path(tmp) / "physics"
        maps = root / "drive"
        maps.mkdir(parents=True)
        for file in ("index.html", "level-0001.html", "level-0002.html", "level-0003.html"):
            shutil.copyfile(drive / "dist" / file, maps / file)
        entries = []
        for key, title, stat, hint, folder in DEMOS:
            if folder:
                target = root / (key + ".html")
                shutil.copyfile(projects / folder / "dist/index.html", target)
            else:
                target = maps / (course["id"] + ".html")
            data = target.read_bytes()
            if b'get("play")' not in data or b'window.schwartz=' in data:
                raise ValueError(f"Rebuild {key} with the current release player")
            version = hashlib.sha256(data).hexdigest()[:12]
            entries.append(dict(
                slug="physics-" + key, name=title, description=hint, stat=stat,
                url=f"{target.relative_to(root).as_posix()}?play=1&v={version}",
                thumb=f"{key}.webp", bytes=len(data),
            ))
        (root / "demos.json").write_text(json.dumps(entries, indent=2) + "\n")
        subprocess.run(["node", str(Path(__file__).with_name("physics.cjs")), str(root)], check=True)
        root.rename(output)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("projects", type=Path, help="Parent of the five single-scene conversions")
    cli.add_argument("drive", type=Path, help="DriveLab multi-map output")
    cli.add_argument("out", type=Path, help="Fresh gallery/physics directory")
    args = cli.parse_args()
    stage(args.projects.resolve(), args.drive.resolve(), args.out.resolve())
