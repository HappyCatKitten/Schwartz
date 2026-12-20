"""Join bounded UE exports and cook a native Schwartz city archive without executing project code."""

from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

from tools.surface_cook import camera
from .assets import import_asset
from .city_cook import Cook
from .project import ENGINE, digest, inside, read, write
from .scene import mirror_x
from .unreal import transform, camera as ue_camera
from .workspace import source_path


def _digest(items):
    return hashlib.sha256(json.dumps(items, separators=(",", ":"), allow_nan=False).encode()).digest()


def _self_contained(path):
    """Only reuse an import across folders when the GLB owns all its inputs."""
    with path.open("rb") as file:
        header = file.read(20)
        if len(header) != 20:
            return False
        magic, version, _, size, tag = struct.unpack("<4sIII4s", header)
        if (magic, version, tag) != (b"glTF", 2, b"JSON") or size > 16 << 20:
            return False
        doc = json.loads(file.read(size))
    return all("uri" not in item or item["uri"].startswith("data:")
               for key in ("buffers", "images") for item in doc.get(key, ()))


def _model(cook, source, mirrored, warnings, scratch):
    """Keep local surface order but share identical layers across unrelated source objects."""
    with tempfile.TemporaryDirectory(dir=scratch) as name:
        dest = Path(name)
        data = import_asset(source, dest, size=cook.side)
        warnings.update(data["warnings"])
        textures = []
        for layer in data["layers"]:
            planes = []
            for key in "abc":
                with Image.open(inside(dest, layer[key])) as im:
                    planes.append(np.asarray(im.convert("RGBA")))
            textures.append(cook.layer(planes))
        surfaces = []
        for m in data["materials"]:
            m = list(m)
            if m[3] != -1:
                m[3] = textures[int(m[3])]
            surfaces.append(cook.material(m))
        raw, faces, offset = [], [], 0
        for mesh in data["meshes"]:
            with np.load(inside(dest, mesh["file"]), allow_pickle=False) as arrays:
                v, ix = arrays["v"], arrays["ix"].reshape(-1, 3)
            if mirrored:
                v, ix = mirror_x(v, ix)
            raw.append(v)
            faces.append(ix + offset)
            offset += len(v)
        return cook.model(np.vstack(raw), np.vstack(faces), surfaces)


def _sources(path):
    if path.is_file() and path.suffix.lower() == ".json":
        return [path]
    if path.is_dir():
        if inside(path, "scene.json").is_file():
            return [inside(path, "scene.json")]
        sources = [inside(path, p.name, "scene.json") for p in sorted(path.iterdir())
                   if p.is_dir() and (p / "scene.json").is_file()]
        if sources:
            return sources
    raise ValueError("Provide an exported scene.json or a directory with one export per subfolder.")


def assemble(cook, sources, scratch):
    skipped, warnings = Counter(), Counter()
    origin = view = None
    imported, reused = {}, 0
    for source in sources:
        data = read(source)
        src = data.get("source", {})
        if (data.get("version") != 1 or src.get("units") != "cm" or src.get("up") != "Z"
                or not isinstance(data.get("actors"), list) or not isinstance(data.get("meshes"), dict)
                or not src.get("map") or not src.get("project")):
            raise ValueError("Expected Schwartz Unreal export v1 in centimetres, Z up.")
        identity = (src["project"], src["map"], src.get("engine"))
        if origin is not None and origin != identity:
            raise ValueError("All city regions must come from the same project, map and engine.")
        origin = identity
        models = {}
        skipped.update(data.get("skipped", {}))
        skipped.update(data.get("unsupported", {}))
        warnings.update(data.get("warnings", []))
        for actor in data["actors"]:
            if not actor.get("visible", True):
                skipped["Hidden"] += 1
                continue
            if actor["cls"] in ("CineCameraActor", "CameraActor", "PlayerStart") and view is None:
                c = ue_camera(actor)
                view = camera(c["position"], np.subtract(c["target"], c["position"]), c["fov"])
            ref = actor.get("mesh")
            if not ref:
                skipped[actor["cls"]] += 1
                continue
            pose = transform(actor)
            key = (ref, pose.get("mirror_x", False))
            if key not in models:
                filename = data["meshes"].get(ref, {}).get("file")
                if not filename or Path(filename).suffix.lower() != ".glb":
                    raise ValueError(f"{ref} needs a complete exported GLB including its textures.")
                file = inside(source.parent, filename)
                cache_key = ((digest(file), key[1]) if len(sources) > 1 and _self_contained(file)
                             else None)
                if cache_key is not None and cache_key in imported:
                    models[key] = imported[cache_key]
                    reused += 1
                else:
                    models[key] = _model(cook, file, key[1], warnings, scratch)
                    if cache_key is not None:
                        imported[cache_key] = models[key]
            ids = models[key]
            identity = actor.get("actor_guid") or actor.get("actor") or actor["name"]
            owner = _digest([identity, actor.get("component"), actor.get("instance")])
            if not cook.owner(owner, _digest([ids, pose])):
                continue
            x, y, z = pose["rotation"]
            q = Rotation.from_euler("YXZ", [y, x, z], degrees=True).as_quat()
            cook.place(ids, pose["at"], q, pose["scale"])
    return dict(cook.finish(view), project=origin[0], map=origin[1], exports=len(sources),
                imports_reused=reused, skipped=dict(skipped), warnings=dict(warnings),
                scope="Static mesh instances and packed materials. Lighting is approximate. No gameplay or traffic.")


def player(folder):
    template = ENGINE / "examples" / "city-stream"
    subprocess.run([sys.executable, str(ENGINE / "build.py"), "--compact", "--sdk-only",
                    "--modules", "city_stream,webgpu,skies,shadows,indirect,bloom",
                    "--sdk", str(folder / "engine.mjs")], cwd=ENGINE, check=True, stdout=sys.stderr)
    for filename in ("index.html", "flight.mjs"):
        shutil.copyfile(template / filename, folder / filename)


def convert_city(root, opt, sandbox=None):
    sources = _sources(source_path(root, opt.source, sandbox))
    path = root / opt.out
    if path.is_symlink() or (sandbox and not path.resolve().is_relative_to(sandbox)):
        raise ValueError("Choose a destination inside the MCP workspace.")
    dest = path.resolve()
    if dest.exists():
        raise ValueError(f"Choose a fresh output directory. {dest} already exists.")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent, prefix=".city-") as work:
        scratch = Path(work)
        stage = scratch / "stage"
        stage.mkdir()
        with (stage / "city.sccity").open("xb") as file:
            cook = Cook(file, scratch / "placements.db", size=opt.size, pitch=opt.pitch)
            try:
                report = assemble(cook, sources, scratch)
            finally:
                cook.close()
        write(stage / "report.json", report)
        if opt.build:
            player(stage)
        if dest.exists():
            raise ValueError("Destination appeared while cooking")
        stage.rename(dest)
    return dict(directory=str(dest), archive=str(dest / "city.sccity"), built=opt.build, **report)
