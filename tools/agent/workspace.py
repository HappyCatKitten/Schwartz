"""Named actor edits, versioned asset registration and a hash-pinned GLB library."""

import json
from pathlib import Path
import re
import tempfile
from urllib.request import urlopen

from .project import (
    HERE,
    NAME,
    PRIMITIVES,
    asset_path,
    digest,
    inside,
    name,
    project,
    read,
    validate_actor,
    vector,
    write,
)


def source_path(root, supplied, sandbox=None):
    if sandbox is None:
        return (root / supplied).resolve(strict=True)
    file = (root / supplied).resolve(strict=True)
    if not file.is_relative_to(sandbox):
        raise ValueError("Source must be inside the MCP workspace")
    return file


def edit(root, opt):
    doc = project(root)
    actors = doc["actors"]
    if opt.command == "camera":
        if opt.position == opt.target:
            raise ValueError("Camera position and target must differ")
        doc["camera"] = dict(
            position=vector(opt.position),
            target=vector(opt.target),
            fov=vector([opt.fov] * 3, 15, 110, "fov")[0],
        )
        write(root / NAME, doc)
        return doc["camera"]
    if opt.command == "list":
        return {k: doc[k] for k in ("title", "actors", "assets", "materials", "chaos") if k in doc}
    key = name(opt.name or opt.asset)
    actor = next((x for x in actors if x["name"] == key), None)
    if opt.command == "place":
        if actor is not None:
            raise ValueError(f"{key} exists. Pick a different --name or use move.")
        actor = dict(name=key, asset=name(opt.asset), at=[0, 0, 0])
        actors.append(actor)
    elif actor is None:
        raise ValueError(f"No actor named {key}")
    if opt.command == "remove":
        actors.remove(actor)
        if "chaos" in doc:
            physics = doc["chaos"]
            if physics.get("heightfield", {}).get("actor") == key:
                del physics["heightfield"]
            channels = physics.get("channels", {})
            channels.get("filters", {}).pop(key, None)
            if channels:
                channels["excluded"] = [p for p in channels.get("excluded", []) if key not in p]
            for field in physics.get("fields", []):
                field["ignored"] = [ref for ref in field.get("ignored", []) if ref != key]
            if "vehicles" in physics:
                physics["vehicles"] = [v for v in physics["vehicles"]
                                       if key not in (v["chassis"], *v["wheels"])]
            if not any("physics" in a for a in actors):
                physics.pop("fields", None)
            joints = physics.get("joints", [])
            doc["chaos"]["joints"] = [j for j in joints if key not in (j["a"], j["b"])]
    else:
        for field in (
            "at",
            "scale",
            "rotation",
            "asset",
            "color",
            "roughness",
            "metallic",
            "glow",
            "material",
            "body",
            "action",
            "speed",
            "amplitude",
            "range",
            "background",
        ):
            if getattr(opt, field, None) is not None:
                actor[field] = getattr(opt, field)
        if actor.get("material") == "-":
            del actor["material"]
        if actor["asset"] not in PRIMITIVES and actor["asset"] not in doc["assets"]:
            raise ValueError(f"Import {actor['asset']} before placing it")
        if actor.get("material") and actor["material"] not in doc["materials"]:
            raise ValueError(f"No material named {actor['material']}")
        validate_actor(actor)
        if "physics" in actor:
            from .chaos import body_values

            body_values(actor, actor["physics"])
    write(root / NAME, doc)
    return dict(actor=actor, actors=len(actors))


def register(root, opt, sandbox=None):
    from .assets import import_asset, optimise_asset, generate_material

    doc = project(root)
    material = opt.command == "material"
    library_item = None
    if opt.command == "optimise":
        parent = name(opt.asset)
        if parent not in doc["assets"]:
            raise ValueError(f"Unknown asset {parent}")
        src = asset_path(root, parent)
        key = name(opt.name or (parent + "-lod"))
        record = dict(doc["assets"][parent], parent=parent)
    else:
        if opt.command == "library":
            library_item = local(root, opt.item)
            src = inside(root, "library", opt.item, "model.glb")
        else:
            src = source_path(root, opt.source, sandbox)
        slug = re.sub("[^A-Za-z0-9._-]+", "-", src.stem).strip("._-")
        key = name(opt.name or (opt.item if library_item else slug))
        record = dict(source=src.name, sha256=digest(src))
        if library_item:
            record.update(
                library=opt.item, license=library_item["license"], credit=library_item["credit"]
            )
    section = doc["materials" if material else "assets"]
    if not material and key in PRIMITIVES:
        raise ValueError(f"{key} is reserved for a primitive. Use --name.")
    target = asset_path(root, key, material)
    if key in section or target.exists():
        raise ValueError(f"{key} already exists. Use --name to keep both versions.")
    target.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
        folder = Path(tmp) / "data"
        folder.mkdir()
        if material:
            info = generate_material(
                src,
                folder,
                size=opt.size,
                roughness=opt.roughness,
                metallic=opt.metallic,
                strength=opt.strength,
            )
        elif opt.command == "optimise":
            info = optimise_asset(src, folder, ratio=opt.ratio, size=opt.size)
        else:
            info = import_asset(src, folder, size=opt.size)
        section[key] = record
        folder.rename(target)
        try:
            write(root / NAME, doc)
        except Exception:
            target.rename(folder)
            raise
    fields = {
        k: info[k]
        for k in ("triangles", "bounds", "vertices", "warnings", "texture_size", "lod", "maps")
        if k in info
    }
    return dict(
        name=key,
        directory=str(target),
        meshes=len(info.get("meshes", [])),
        materials=len(info["materials"]),
        textures=len(info["layers"]),
        **fields,
    )


def local(root, key):
    folder = inside(root, "library", name(key))
    item = read(inside(folder, "entry.json"))
    if item["id"] != key or digest(inside(folder, "model.glb")) != item["sha256"]:
        raise ValueError(f"Library item {key} has changed. Check its source and checksum.")
    return item


def library(root, opt, sandbox=None):
    catalog = {i["id"]: i for i in read(HERE / "library.json")}
    folder = inside(root, "library")
    if opt.sub == "search":
        for path in folder.glob("*/entry.json"):
            if path.parent.name not in catalog:
                item = read(inside(root, "library", path.parent.name, "entry.json"))
                catalog[path.parent.name] = item
        return dict(
            items=[
                dict(item, cached=inside(folder, key, "model.glb").is_file())
                for key, item in catalog.items()
                if opt.query.casefold() in json.dumps(item).casefold()
            ]
        )
    if opt.sub == "use":
        return register(root, opt, sandbox)
    key = name(opt.item)
    dest = inside(folder, key)
    if opt.sub == "fetch":
        if key not in catalog:
            raise ValueError(f"{key} is not in the built-in catalog")
        entry = catalog[key]
        if dest.exists():
            if local(root, key)["sha256"] != entry["sha256"]:
                raise ValueError("Cached content differs from catalog")
            return dict(item=entry, directory=str(dest), cached=True)
        with urlopen(entry["url"], timeout=60) as response:
            data = response.read(entry["bytes"] + 1)
        if len(data) != entry["bytes"]:
            raise ValueError("Incomplete GLB download")
    else:
        if key in catalog or dest.exists():
            raise ValueError(f"{key} already exists")
        path = source_path(root, opt.source, sandbox)
        if path.suffix.lower() != ".glb" or path.stat().st_size > 128 << 20:
            raise ValueError("Use a self-contained GLB under 128 MiB")
        data = path.read_bytes()
        if not opt.credit.strip():
            raise ValueError("Provide the creator or source as --credit")
        entry = dict(
            id=key,
            name=path.stem,
            source=path.name,
            license=opt.license,
            credit=opt.credit,
            sha256=digest(path),
            bytes=len(data),
        )
    if data[:4] != b"glTF":
        raise ValueError("Invalid GLB header")
    folder.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        stage = Path(tmp) / "item"
        write(stage / "model.glb", data)
        if digest(stage / "model.glb") != entry["sha256"]:
            raise ValueError("GLB checksum mismatch")
        write(stage / "entry.json", entry)
        stage.rename(dest)
    return dict(item=entry, directory=str(dest), cached=False)
