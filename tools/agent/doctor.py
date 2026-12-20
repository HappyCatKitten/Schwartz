"""Read-only project diagnostics. Exercise the same scene compiler as a web build."""

from importlib import metadata
import json
import math
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import tempfile

from .packager import scene_id
from .project import HERE, NAME, PRIMITIVES, asset_path, inside, name, project, read, validate_actor


def _probe(*args):
    try:
        # Never resolve JavaScript packages or run scripts from the game directory.
        process = subprocess.run(args, cwd=HERE, capture_output=True, text=True, timeout=5)
        if not process.returncode:
            return process.stdout.strip().splitlines()[0]
    except (OSError, subprocess.SubprocessError, IndexError, UnicodeError):
        pass
    return None


def _dependencies(errors, warnings):
    versions = {"python": platform.python_version()}
    for package in ("numpy", "scipy", "Pillow", "xatlas", "embreex", "fast-simplification"):
        try:
            versions[package] = metadata.version(package)
        except metadata.PackageNotFoundError:
            versions[package] = None
            target = errors if package in ("numpy", "scipy", "Pillow") else warnings
            target.append(f"Missing {package}. Install with python -m pip install {package}.")
    for cmd in ("cargo", "rustc", "node", "ffmpeg"):
        versions[cmd] = _probe(cmd, "-version" if cmd == "ffmpeg" else "--version")
    # Cargo can use a separate wasm sysroot even if rustup's default target is absent.
    try:
        flags = shlex.split(os.environ.get("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", ""))
    except ValueError:
        flags = []
    sysroot = flags[flags.index("--sysroot") :][:2] if "--sysroot" in flags else []
    target = _probe(
        "rustc", "--print", "target-libdir", "--target", "wasm32-unknown-unknown", *sysroot
    )
    versions["wasm32-unknown-unknown"] = bool(target and any(Path(target).glob("libcore-*.rlib")))
    if not versions["cargo"] or not versions["wasm32-unknown-unknown"]:
        warnings.append("Web builds require Cargo and rustup target add wasm32-unknown-unknown.")
    if not versions["ffmpeg"]:
        warnings.append("Install ffmpeg to export video.")
    versions["blender"] = shutil.which(os.getenv("BLENDER_BIN") or "blender")
    if not versions["blender"]:
        warnings.append(
            "Blender is optional for FBX and .blend conversion. Set BLENDER_BIN to enable it."
        )
    versions.update(playwright=None, chromium=None)
    info = _probe(
        "node",
        "-e",
        """
        const fs = require('node:fs');
        for (const pkg of ['playwright','playwright-core']) {
            try {
                const expected = require(pkg).chromium.executablePath();
                const path = process.env.CHROME_BIN || [expected, '/usr/bin/chromium',
                    '/usr/bin/google-chrome','/usr/bin/brave-browser','/usr/bin/chromium-browser']
                    .find(p=>fs.existsSync(p));
                console.log(JSON.stringify({playwright:require(pkg+'/package.json').version,
                    chromium:path && fs.existsSync(path) ? path : null}));
                break;
            } catch {}
        }
    """,
    )
    if info:
        versions.update(json.loads(info))
    if not versions["chromium"]:
        warnings.append(
            "Browser tools need Node, Playwright and Chromium. Install Chromium or set CHROME_BIN."
        )
    return versions


def _file(folder, label):
    path = inside(folder, label)
    if not path.is_file() or not path.stat().st_size:
        raise ValueError(f"Missing or empty file {label}")
    return path


def _assemble(root, doc):
    from .scene import assemble

    with tempfile.TemporaryDirectory(prefix="schwartz-doctor-") as directory:
        world, pack, scene = assemble(root, doc, Path(directory))
        return dict(
            actors=len(world.items),
            meshes=len(world.meshes),
            materials=len(pack["materials"]),
            texture_layers=len(pack["layers"]),
            triangles=sum(a["triangles"] for a in scene["actors"]),
        )


def _resource(root, key, record, material):
    """Check all cooked files. Source hashes are provenance, not hashes of cooked output."""
    from PIL import Image

    if not material and key in PRIMITIVES:
        raise ValueError("This asset name is reserved for a primitive")
    folder = asset_path(root, key, material)
    if (
        not isinstance(record, dict)
        or not isinstance(record.get("source"), str)
        or not record["source"].strip()
    ):
        raise ValueError("Expected a record with a source filename")
    if not isinstance(record.get("sha256"), str) or not re.fullmatch(
        r"[a-fA-F0-9]{64}", record["sha256"]
    ):
        raise ValueError("Invalid source sha256")
    data = read(_file(folder, "material.json" if material else "asset.json"))
    if not isinstance(data, dict) or data.get("version") != 1:
        raise ValueError("Expected cooked format version 1")
    rows, layers = data["materials"], data["layers"]
    if not isinstance(rows, list) or not rows or not isinstance(layers, list):
        raise ValueError("Expected materials and layers arrays")
    for i, row in enumerate(rows):
        if (
            not isinstance(row, list)
            or len(row) != 12
            or any(type(v) not in (int, float) or not math.isfinite(v) for v in row)
        ):
            raise ValueError(f"Material {i} requires 12 finite numeric values")
        if row[3] % 1 or not -1 <= row[3] < len(layers):
            raise ValueError(f"Invalid texture layer {row[3]} for material {i}")
        for label, idx, maximum in (
            ("roughness", 5, 1),
            ("metallic", 6, 1),
            ("emission", 7, 4096),
            ("opacity cutoff", 9, 1),
        ):
            if not 0 <= row[idx] <= maximum:
                raise ValueError(f"Invalid {label} for material {i}")
    images = [layer[c] for layer in layers for c in "abc"] + list(data.get("maps", {}).values())
    for label in images:
        path = _file(folder, label)
        with Image.open(path) as image:
            if (
                image.width != image.height
                or image.width > 4096
                or image.width != data.get("texture_size", image.width)
            ):
                raise ValueError(f"Invalid texture dimensions for {label}")
            image.load()
    if not material:
        if not isinstance(data["meshes"], list) or not data["meshes"]:
            raise ValueError("Expected a non-empty meshes array")
        for mesh in data["meshes"]:
            _file(folder, mesh["file"])
            if "material" in mesh and (
                type(mesh["material"]) is not int or not 0 <= mesh["material"] < len(rows)
            ):
                raise ValueError(f"Bad material for {mesh['file']}")
        if "lod" in data and "parent" not in record:
            raise ValueError("LOD record has no parent asset")


def _parents(assets, errors):
    done = set()
    for key in assets:
        path = set()
        while key not in done and isinstance(assets[key], dict) and "parent" in assets[key]:
            if key in path:
                errors.append(f"LOD parent cycle at {key}")
                break
            path.add(key)
            parent = assets[key]["parent"]
            if not isinstance(parent, str) or parent not in assets:
                errors.append(f"Asset {key} has missing LOD parent {parent!r}")
                break
            key = parent
        done.update(path)


def _check_bake(root, doc, warnings):
    folder = inside(root, ".schwartz", "bake")
    if not folder.exists():
        return "absent"
    bake = read(_file(folder, "bake.json"))
    if bake["scene"] != scene_id(root, doc):
        warnings.append(
            "Stale lighting bake. Builds will use dynamic lighting. Run schwartz lighting bake."
        )
        return "stale"
    _file(folder, "stage.scw")
    read(_file(folder, "scene.json"))
    pack = read(_file(folder, "pack.json"))
    for label in (
        pack["lightmaps"] + pack["images"] + [p for layer in pack["layers"] for p in layer.values()]
    ):
        _file(folder, label)
    if "reflection" in bake["results"]:
        path = _file(folder, "reflection.scre")
        if path.stat().st_size != bake["results"]["reflection"]["bytes"]:
            raise ValueError("Wrong size for reflection.scre")
    return "current"


def doctor(root: Path) -> dict:
    errors, warnings = [], []
    details = dict(dependencies=_dependencies(errors, warnings))
    result = dict(passed=False, errors=errors, warnings=warnings, diagnostics=details)
    try:
        doc = project(root)
        if type(doc["version"]) is not int:
            raise ValueError("Expected integer version 1")
        for group in ("lighting", "camera"):
            if not isinstance(doc.get(group, {}), dict):
                raise ValueError(f"Expected {group} object")
    except Exception as exc:
        errors.append(f"{NAME}: {exc}")
        return result

    seen, assets, materials = set(), set(), set()
    for index, actor in enumerate(doc["actors"]):
        label = f"actors[{index}]"
        try:
            if not isinstance(actor, dict):
                raise ValueError("Expected an actor object")
            key = name(actor["name"])
            label += f" ({key})"
            for field in ("asset", "at"):
                if field not in actor:
                    raise ValueError(f"Missing field {field}")
            if key in seen:
                errors.append(f"{label}: duplicate actor name")
            seen.add(key)
            validate_actor(actor)
            if "background" in actor and type(actor["background"]) is not bool:
                raise ValueError("background must be a boolean")
            src = actor["asset"]
            if src not in PRIMITIVES and src not in doc["assets"]:
                errors.append(f"{label}: missing asset {src}")
            if "material" in actor:
                material = name(actor["material"])
                materials.add(material)
                if material not in doc["materials"]:
                    errors.append(f"{label}: missing material {material}")
            else:
                assets.add(src)
        except Exception as exc:
            errors.append(f"{label}: {exc}")

    _parents(doc["assets"], errors)
    for section, used in (("assets", assets), ("materials", materials)):
        for key, record in doc[section].items():
            try:
                material = section == "materials"
                _resource(root, key, record, material)
                # Compile otherwise unused resources too, including assets whose
                # native surfaces are hidden by a material override.
                if key not in used:
                    actor = dict(name="probe", at=[0, 0, 0], asset="box" if material else key)
                    if material:
                        actor["material"] = key
                    _assemble(
                        root,
                        dict(
                            title="Doctor",
                            actors=[actor],
                            assets=doc["assets"],
                            materials=doc["materials"],
                        ),
                    )
            except Exception as exc:
                errors.append(f"{section}/{key}: {exc}")

    if not errors:
        try:
            details["scene"] = _assemble(root, doc)
        except Exception as exc:
            errors.append(f"Scene assembly: {exc}")
    try:
        details["lighting"] = _check_bake(root, doc, warnings)
    except Exception as exc:
        details["lighting"] = "invalid"
        errors.append(f"Lighting cache: {exc}. Run schwartz lighting bake to refresh.")
    result["passed"] = not errors
    return result
