"""On-disk project contract. Commands operate on one project and never chdir."""

import hashlib
import json
import math
from pathlib import Path
import re
import tempfile

HERE = Path(__file__).resolve().parent
ENGINE = HERE.parents[1]
NAME = "schwartz.json"
PRIMITIVES = {"box", "sphere", "cylinder", "light", "spawn"}


def name(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]{0,79}", value):
        raise ValueError(
            f"Invalid identifier {value!r}. Use letters, digits, dot, dash or underscore."
        )
    return value


def inside(root, *parts):
    root = Path(root).resolve()
    p = root.joinpath(*parts)
    if (
        not p.resolve().is_relative_to(root)
        or not p.absolute().is_relative_to(root)
        or ".." in p.parts
    ):
        raise ValueError(f"Path outside project directory: {p}")
    for parent in (p, *p.parents):
        if parent == root:
            break
        if parent.is_symlink():
            raise ValueError(f"Symbolic links are not allowed in generated paths: {p}")
    return p


def read(path):
    if path.stat().st_size > 32 << 20:
        raise ValueError(f"JSON file too large: {path.name}")
    return json.loads(path.read_text(encoding="utf-8"))


def write(path, data):
    if not isinstance(data, (str, bytes)):
        data = json.dumps(data, indent=2, allow_nan=False, ensure_ascii=False) + "\n"
    if isinstance(data, str):
        data = data.encode("utf-8")
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        temp = Path(f.name)
        try:
            f.write(data)
            f.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def number(value, lo, hi, label):
    if type(value) not in (int, float) or not math.isfinite(value) or not lo <= value <= hi:
        raise ValueError(f"{label} must be a number in [{lo}, {hi}]")
    return value


def vector(values, lo=-5000, hi=5000, label="position"):
    if not isinstance(values, (list, tuple)) or len(values) != 3:
        raise ValueError(f"{label} needs three coordinates")
    return [number(x, lo, hi, label) for x in values]


def asset_path(root, key, material=False):
    return inside(root, "materials" if material else "assets", name(key))


def validate_actor(a):
    key = name(a["name"])
    name(a["asset"])
    vector(a["at"])
    vector(a.get("rotation", [0] * 3), -36000, 36000, "rotation")
    vector(a.get("scale", [1] * 3), 0.005, 1000, "scale")
    vector(a.get("color", [1] * 3), 0, 1, "color")
    for field, lo, hi in [
        ("roughness", 0.025, 1),
        ("metallic", 0, 1),
        ("glow", 0, 250),
        ("range", 0.05, 500),
        ("speed", -100, 100),
        ("amplitude", -250, 250),
    ]:
        if field in a:
            number(a[field], lo, hi, field)
    if a.get("body", "ghost") not in BODIES or a.get("action", "still") not in ACTIONS:
        raise ValueError(f"Invalid body or action for {key}")
    if a.get("material"):
        name(a["material"])
    if a["asset"] in ("light", "spawn") and a.get("material"):
        raise ValueError(f"{key} cannot have a surface material")


BODIES = ("ghost", "fixed", "dynamic")
ACTIONS = (
    "still",
    "spin",
    "hover",
    "patrol",
    "pickup",
    "pulse",
    "lift",
    "switch",
    "goal",
    "target",
)


def project(root):
    path = inside(root, NAME)
    if not path.is_file():
        raise ValueError(f"No {NAME} in {root}. Run schwartz new PATH or set --project PATH.")
    doc = read(path)
    if doc.get("version") != 1 or not isinstance(doc.get("actors"), list):
        raise ValueError(f"Expected {NAME} version 1 with actors array")
    if not isinstance(doc.get("title"), str) or not doc["title"].strip():
        raise ValueError("Missing project title")
    if not isinstance(doc.get("assets"), dict) or not isinstance(doc.get("materials"), dict):
        raise ValueError("Expected assets and materials objects")
    return doc


def new_project(root, title, empty=False):
    if root.exists() and (not root.is_dir() or any(root.iterdir())):
        raise ValueError(f"Create a new project in an empty directory: {root}")
    actors = [
        dict(
            name="floor",
            asset="box",
            at=[0, -0.12, 0],
            scale=[32, 0.24, 32],
            color=[0.22, 0.265, 0.33],
            roughness=0.35,
            metallic=0.35,
            background=True,
        ),
        dict(name="start", asset="spawn", at=[0, 0.05, 6]),
    ]
    if not empty:
        actors.extend(
            [
                dict(
                    name="core",
                    asset="box",
                    at=[0, 1.08, 0],
                    rotation=[25, 35, 20],
                    scale=[1.28] * 3,
                    color=[1, 0.32, 0.075],
                    metallic=0.56,
                    roughness=0.24,
                    action="pickup",
                    range=1.42,
                ),
                dict(
                    name="exit",
                    asset="cylinder",
                    at=[0, 0.03, -3.7],
                    scale=[2, 0.06, 2],
                    color=[0.04, 0.82, 1],
                    glow=2.2,
                    action="goal",
                    range=1.45,
                ),
                dict(
                    name="rim",
                    asset="light",
                    at=[-2, 2, -1],
                    color=[0.12, 0.62, 1],
                    glow=44,
                    range=8,
                ),
            ]
        )
    if not title.strip():
        raise ValueError("A title is required")
    root.mkdir(parents=True, exist_ok=True)
    write(
        root / NAME,
        dict(
            version=1,
            title=title,
            actors=actors,
            assets={},
            materials={},
            lighting=dict(azimuth=36, elevation=32, power=5.8, ambient=0.85, exposure=0.08),
        ),
    )
    if not empty:
        write(
            root / "playtest.json",
            [
                {"frames": 20, "expect": {"grounded": True}},
                {"frames": 20, "forward": 1, "expect": {"distance": {"min": 1}}},
                {"frames": 35, "forward": 1, "expect": {"distance": {"min": 1}}},
                {"frames": 50, "forward": 1, "expect": {"collected": 1}},
                {"frames": 35, "forward": 1, "expect": {"won": True}},
                {"frames": 20, "expect": {"speed": {"max": 1}}},
            ],
        )
    write(root / ".gitignore", ".schwartz/\ndist/\n")
    return {"project": str(root), "actors": len(actors), "manifest": NAME}
