"""Stage just the release players, rendered covers and metadata for Physics Lab."""

import argparse
import hashlib
import json
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

# Public metadata is deliberately independent of the private conversion reports.
DEMOS = (
    ("course", "Vehicle course", "Drive", "Drive the imported test track with W, A, S and D. Brake with Space.", None),
    ("ragdoll", "Ragdoll", "23 capsules", "Watch 22 joints limit the fall of a segmented mesh. Restart to drop it again.", "RagdollLab"),
    ("cloth", "Cloth", "150 particles", "Press G to send a gust through the pinned fabric.", "ClothLab"),
    ("fracture", "Fracture", "2 bonds", "Press I to strike the stack and break its welded joints.", "ShardLab"),
    ("radial", "Radial force", "Impulse", "Press B to launch the blue ball after it settles.", "ChaosLab"),
    ("vehicle", "Suspension", "4 wheels", "Watch each tyre make contact. Drive with W and reset with R.", "SportsCar"),
)


def gameplay_entries(projects, root):
    """The project launcher is a multi-file demo. Version it together with both maps."""
    entries = []
    for key, title, stat, hint, folder in (
        ("blueprint", "Blueprint Lab", "8 events", "E fires the launcher. Hold K to freeze the ball and press N to switch maps.", "BlueprintLab"),
        ("walk", "Rooftop run", "Character", "Walk with WASD. Jump the barrier with Space and reach the finish gate.", "WalkLab"),
        ("slider", "Linear actuator", "1.44 m travel", "Tap E to launch a 3 kg carriage. Watch it stop, fall and settle on the rail.", "SliderLab"),
        ("flow", "Flow Lab", "2 variables", "Watch a one-second delay, then press K to flip a switch and count each press.", "FlowLab"),
    ):
        src = projects / folder / "dist"
        multi = key == "blueprint"
        target = root / ("blueprint/index.html" if multi else key + ".html")
        target.parent.mkdir(exist_ok=True, parents=True)
        files = ["level-0001.html", "level-0002.html"] if multi else ["index.html"]
        fingerprint = hashlib.sha256()
        total = 0
        for file in files:
            payload = (src / file).read_bytes()
            if b'get("play")' not in payload or b'window.schwartz=' in payload:
                raise ValueError(f"{folder} needs a release player")
            (target.with_name(file) if multi else target).write_bytes(payload)
            total += len(payload)
            fingerprint.update(payload)
        if multi:
            page = (src / "index.html").read_bytes()
            page = page.replace(b".html?play=1", b".html?play=1&v=" + fingerprint.hexdigest()[:12].encode())
            target.write_bytes(page)
            total += len(page)
            fingerprint.update(page)
        options = "&variables=1" if key == "flow" else ""
        entries.append(dict(
            slug="physics-" + key, name=title, description=hint, stat=stat, new=True,
            url=f"{target.relative_to(root).as_posix()}?play=1{options}&v={fingerprint.hexdigest()[:12]}",
            thumb=f"{key}.webp", bytes=total, project=multi,
        ))
    return entries


def stage(projects, drive, output, gameplay=None):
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
        entries = gameplay_entries(gameplay, root) if gameplay else []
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
    cli.add_argument("--gameplay", type=Path, help="Parent of BlueprintLab, WalkLab, SliderLab and FlowLab release builds")
    args = cli.parse_args()
    stage(args.projects.resolve(), args.drive.resolve(), args.out.resolve(), args.gameplay)
