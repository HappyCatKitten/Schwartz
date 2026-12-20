"""Open an Unreal level as an editable Schwartz scene, with a record of conversion losses."""

from collections import Counter
import math
import os
from pathlib import Path
import re
import shutil
import tempfile

from .project import (
    NAME,
    PRIMITIVES,
    digest,
    inside,
    new_project,
    project,
    read,
    validate_actor,
    write,
)
from .workspace import source_path


def unique(label, used):
    base = re.sub(r"[^a-zA-Z0-9._-]+", "-", str(label)).strip("._-")[:68] or "actor"
    key = base
    n = 1
    while key.casefold() in used:
        n += 1
        key = f"{base}-{n}"
    used.add(key.casefold())
    return key


def transform(row):
    """Factor a reflected UE transform into a proper rotation and one reusable X mirror."""
    import numpy as np
    from tools.surface_cook import degrees, direction, point, rotation

    scale = direction(row.get("s", [1, 1, 1]))
    basis = rotation(row.get("q", [0, 0, 0, 1]))
    signs = np.sign(scale)
    if np.any(signs == 0):
        raise ValueError("zero scale")
    mirror = bool(np.prod(signs) < 0)
    if mirror:
        signs[0] *= -1
    pose = dict(
        at=point(row["p"]).tolist(),
        rotation=degrees(basis * signs).tolist(),
        scale=np.abs(scale).tolist(),
    )
    if mirror:
        pose["mirror_x"] = True
    return pose


def camera(row):
    import numpy as np
    from tools.surface_cook import point, direction, normalize

    position = point(row["p"])
    look = normalize(direction(row.get("forward", [1, 0, 0])))
    if np.linalg.norm(look) < 0.9:
        raise ValueError("camera has no forward direction")
    cfg = row.get("settings", {})
    aspect = float(cfg.get("aspect_ratio") or 16 / 9)
    horizontal = float(cfg.get("field_of_view") or 75)
    vfov = math.degrees(2 * math.atan(math.tan(math.radians(horizontal) / 2) / aspect))
    return dict(
        position=position.tolist(),
        target=(position + look * 6).tolist(),
        fov=max(15, min(110, vfov)),
    )


def vehicle_camera(doc):
    """Frame the first car externally when a PlayerStart sits inside the chassis."""
    spec = doc["chaos"]["vehicles"][0]
    chassis = next(a for a in doc["actors"] if a["name"] == spec["chassis"])
    x, y, z = chassis["at"]
    yaw = math.radians(chassis["rotation"][1])
    s, c = math.sin(yaw), math.cos(yaw)
    scale = max(spec["wheelbase"], spec["track"], 0.5)
    return dict(
        position=[x + scale * (2.3 * s + 1.15 * c),
                  y + scale * 0.82,
                  z + scale * (2.3 * c - 1.15 * s)],
        target=[x - scale * 0.46 * s, y, z - scale * 0.46 * c],
        fov=44,
    )


def _actor_graphs(data, doc, stats):
    """Distinguish graph extraction from successful runtime binding."""
    rows = data.get("gameplay_actors", [])
    if not isinstance(rows, list) or len(rows) > 65536:
        raise ValueError("Invalid Blueprint actor inventory")
    bound = Counter(r["owner"] for r in doc.get("gameplay", []) if "owner" in r)
    result = []
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get("name"), str):
            raise ValueError("Missing Blueprint actor name")
        name = row["name"]
        imported = row.get("imported", bound[name])
        events = row.get("events", imported)
        warnings = row.get("unsupported", [])
        if (type(imported) is not int or type(events) is not int
                or not bound[name] <= imported <= events
                or not isinstance(warnings, list)
                or not all(isinstance(s, str) for s in warnings)):
            raise ValueError(f"Invalid event inventory for {name}")
        notes = list(warnings)
        if imported > bound[name]:
            notes.append(f"{imported - bound[name]} extracted event chains failed binding. See Warnings.")
        result.append({
            "name": name, "label": str(row.get("label") or name), "class": str(row.get("class", "")),
            "events": events, "imported": imported, "bound": bound[name], "unsupported": notes,
        })
    if result:
        events = sum(row["events"] for row in result)
        total = sum(row["bound"] for row in result)
        stats.update(blueprint_instances=len(result), blueprint_events=events,
                     blueprint_bound=total, blueprint_unbound=events-total)
    return result


def convert_scene(source, root, size=256, selected=None, extra_warnings=(), previous=None):
    from tools.surface_cook import direction, point, normalize
    from .asset_maps import check_size
    from .assets import import_asset
    from .scene import assemble
    from . import unreal_shot
    from .unreal_reimport import baseline, migrate
    from .unreal_material_review import review

    check_size(size)
    data = read(source)
    if (
        not isinstance(data, dict)
        or data.get("version") != 1
        or not isinstance(data.get("actors"), list)
    ):
        raise ValueError("Expected scene.json from schwartz unreal export")
    origin = data["source"]
    if origin.get("units") != "cm" or origin.get("up") != "Z":
        raise ValueError("Expected Unreal centimetres with Z up")
    title = Path(str(origin["project"])).stem
    level = origin["map"]
    new_project(root, title, True)
    doc = project(root)
    doc.update(actors=[], terrain="void", unreal=dict(project=title, level=level))
    if data.get("startup"):
        doc["unreal"]["startup"] = data["startup"]
    issues = list(extra_warnings) + list(data.get("warnings", []))
    if "audit" in origin:
        if not isinstance(origin["audit"], dict):
            raise ValueError("Invalid source audit")
        doc["unreal"]["sourceAudit"] = origin["audit"]
    if "ocean" in data:
        from .unreal_ocean import boat_camera, validate

        doc["unreal"]["ocean"] = validate(data["ocean"])
        source_camera = boat_camera(data["actors"])
        selected = selected or source_camera
        issues.append(
            "OceanResearch uses the exported wave, weather and hull data with Schwartz water, "
            "lighting, physics and controls. The original C++, UMG and Niagara do not run."
        )
    meshes = {}
    failures = set()
    used = set()
    used_assets = set(PRIMITIVES)
    skipped = Counter(data.get("skipped", {}))
    unsupported = Counter(data.get("unsupported", {}))
    rows = []
    mapped = []
    cameras = []
    sun = False
    lights = spawns = instances = 0
    triangle_count = 0
    material_count = texture_count = 0

    def model(ref):
        nonlocal material_count, texture_count
        if ref in failures:
            return None
        if ref in meshes:
            return meshes[ref]
        rec = data["meshes"].get(ref)
        if not rec or not rec.get("file"):
            failures.add(ref)
            issues.append(f"{ref} has no exported geometry.")
            return None
        path = inside(source.parent, rec["file"])
        if path.suffix.lower() != ".glb":
            raise ValueError("Only GLB meshes are accepted in an Unreal scene bundle.")
        key = unique(rec.get("name") or path.stem, used_assets)
        target = inside(root, "assets", key)
        target.mkdir(parents=True)
        try:
            info = import_asset(path, target, size=size)
        except (ValueError, FileNotFoundError) as error:
            failures.add(ref)
            issues.append(f"{ref} could not be imported. {error}")
            shutil.rmtree(target)
            return None
        material_count += len(info["materials"])
        texture_count += len(info["layers"])
        if material_count > 1024:
            raise ValueError("Level exceeds 1,024 materials. Split the level.")
        doc["assets"][key] = dict(source=path.name, sha256=digest(path), unreal=ref)
        issues.extend(f"{key} — {msg}" for msg in info["warnings"])
        meshes[ref] = (key, info)
        return key, info

    if any(row["cls"] == "DecalActor" for row in data["actors"]):
        from .unreal_decals import convert_projectors

        projected = convert_projectors(data, source, root, size, issues, skipped)
        if projected:
            doc["projectors"] = projected

    for row in data["actors"]:
        if not row.get("visible", True):
            skipped["Hidden"] += 1
            continue
        cls = row["cls"]
        if "shot" in data and cls in unreal_shot.LIGHTS:
            continue
        if cls == "DecalActor":
            continue
        label = row.get("label") or row["name"]
        key = unique(label, used)
        settings = row.get("settings", {})
        base = dict(name=key, at=point(row["p"]).tolist())
        if row.get("mesh"):
            loaded = model(row["mesh"])
            if loaded is None:
                skipped["Missing or invalid mesh"] += 1
                continue
            asset, info = loaded
            try:
                base.update(transform(row), asset=asset)
                validate_actor(base)
            except ValueError as exc:
                skipped["Invalid transform"] += 1
                issues.append(f"{key} — {exc}")
                continue
            triangle_count += info["triangles"]
            instances += len(info["meshes"])
        elif cls in ("CameraActor", "CineCameraActor"):
            cameras.append(dict(label=label, name=row["name"], camera=camera(row)))
            continue
        elif cls == "PlayerStart":
            base["asset"] = "spawn"
            if "forward" in row:
                x, _, z = direction(row["forward"])
                base["rotation"] = [0, -math.degrees(math.atan2(x, -z)), 0]
            spawns += 1
        elif cls in ("PointLight", "SpotLight", "RectLight"):
            if lights >= 32:
                skipped["Local light limit"] += 1
                continue
            rgb = settings.get("light_color") or [255, 255, 255]
            factor = 255 if max(rgb[:3]) > 1 else 1
            intensity = max(0, float(settings.get("intensity", 1)))
            base.update(
                asset="light",
                color=[min(1, max(0, c / factor)) for c in rgb[:3]],
                range=max(0.05, min(500, settings.get("attenuation_radius", 1000) * 0.01)),
                glow=min(250, 20 * math.sqrt(intensity)),
            )
            lights += 1
        elif cls == "DirectionalLight" and not sun:
            x, y, z = -normalize(direction(row.get("forward", [0, 0, -1])))
            doc["lighting"].update(
                azimuth=math.degrees(math.atan2(x, -z)),
                elevation=math.degrees(math.atan2(y, math.hypot(x, z))),
                power=min(30, 5 * math.sqrt(max(0, settings.get("intensity", 1)))),
            )
            sun = True
            continue
        else:
            unsupported[cls] += 1
            continue
        validate_actor(base)
        doc["actors"].append(base)
        mapped.append((row, base))
        instances += int(base["asset"] in ("light", "spawn"))
        rows.append(
            dict(
                name=key,
                label=label,
                cls=row.get("actor_cls") or cls,
                asset=base["asset"],
                at=base["at"],
                source=row["name"],
            )
        )
    if selected:
        choices = [item for item in cameras if selected in (item["name"], item["label"])]
        if len(choices) != 1:
            raise ValueError(
                "Choose one camera by label or unique name. Available names: "
                + ", ".join(item["name"] for item in cameras)
            )
        doc["camera"] = choices[0]["camera"]
    elif cameras:
        doc["camera"] = cameras[0]["camera"]
    elif spawns:
        spawn = next(
            row
            for row in data["actors"]
            if row["cls"] == "PlayerStart" and row.get("visible", True)
        )
        doc["camera"] = camera(spawn)
    if cameras:
        doc["unreal"]["cameras"] = cameras
    if "ocean" in data:
        roles = {}
        for role, cls in (("hull", "BP_Boat_C"), ("grid", "BP_OceanSurface_C"), ("bed", "Landscape")):
            names = [row["name"] for row in rows if row["cls"] == cls]
            if len(names) != 1:
                raise ValueError(f"Expected a single {cls} in the OceanResearch export. "
                                 + " ".join(issues[-4:]))
            roles[role] = names[0]
        doc["unreal"]["oceanActors"] = roles
        for cls in ("BP_OceanManager_C", "BP_WeatherManager_C"):
            unsupported.pop(cls, None)
    from .chaos import attach

    physics = attach(data, mapped, doc, rows, issues, skipped)
    if data.get("vehicles"):
        from .chaos_vehicle import attach as vehicles

        physics.update(vehicles(data, doc, rows, issues, skipped, model, used, unique, root=root))
        if physics.get("vehicles") and not cameras:
            doc["camera"] = vehicle_camera(doc)
        triangle_count += physics.get("vehicle_triangles", 0)
        instances += physics.get("vehicle_instances", 0)
        for key in ("dynamic_bodies", "approximate_colliders"):
            physics[key] = physics.get(key, 0) + physics.get("vehicles", 0)
    if "ocean" not in data:
        for row, actor in mapped:
            if row["cls"] != "Landscape" or not row.get("mesh"):
                continue
            res = row.get("settings", {}).get("resolution")
            if not (isinstance(res, list) and len(res) == 2
                    and all(type(n) is int and n >= 2 for n in res)
                    and res[0] * res[1] <= 1_000_000):
                issues.append(f"{actor['name']} has no supported collision grid (up to 1M samples).")
                continue
            if physics.get("heightfields"):
                issues.append(f"{actor['name']} is visual only. Only one Landscape can provide collision.")
                continue
            profile = doc.setdefault("chaos", {"joints": [], "gravity": 9.8})
            profile["heightfield"] = dict(actor=actor["name"], resolution=res)
            physics["heightfields"] = 1
    if data.get("ragdolls"):
        doc["unreal"]["ragdolls"] = data["ragdolls"]
        physics["ragdolls"] = len(data["ragdolls"])
    if data.get("fields"):
        from .chaos_fields import attach as fields

        physics.update(fields(data, mapped, doc, issues, skipped))
    if data.get("cloth"):
        from .chaos_cloth import attach as cloth

        physics.update(cloth(data, doc, rows, issues, skipped, used, unique))
        triangle_count += physics.get("cloth_triangles", 0)
        instances += physics.get("cloth_panels", 0)
    from .chaos_channels import attach as channels

    physics.update(channels(data, doc, rows, issues, skipped))
    if data.get("startup"):
        from .chaos_character import attach as character

        physics.update(character(data, doc, issues, selected))
        if physics.get("characters") and not spawns:
            spawns = 1
            instances += 1
    gameplay = {}
    if data.get("gameplay") and "ocean" not in data:
        from .unreal_gameplay import attach as bind_events

        gameplay = bind_events(data, doc, mapped, issues, skipped)
    if not triangle_count:
        raise ValueError(
            "No visible static geometry converted. Check the map, export log and mesh files. "
            + " ".join(issues[-3:])
        )
    if "shot" in data:
        chosen = (choices[0] if selected else cameras[0])["name"] if cameras else None
        camera_actor = next((r.get("actor", chosen) for r in data["actors"] if r["name"] == chosen), None)
        lights, sun = unreal_shot.attach(
            data, doc, rows, camera_actor, issues, skipped, unsupported, used, unique
        )
        instances += lights
    if instances > 4096:
        raise ValueError(f"{instances} instances exceed the 4096 limit. Export a smaller level.")
    if "ocean" not in data:
        if physics:
            if doc.get("character"):
                mode = "walk and jump from the imported player start"
            else:
                mode = "drive the first converted vehicle" if physics.get("vehicles") else "simulate and fly through the scene"
            issues.append(
                f"Press Play to {mode}. The solver approximates Unreal "
                "contacts and joint reactions. Check collision profiles, channels and lighting."
            )
        else:
            issues.append("Static map only. Lighting is approximate. No physics bodies imported.")
        if gameplay:
            issues.append("Only the listed Blueprint chains run. Port remaining graphs, UI and C++ separately.")
        else:
            issues.append("Port Blueprint and C++ behaviour, UI and gameplay systems separately.")
    if not texture_count and not doc.get("projectors"):
        issues.append("No mapped textures were exported. The scene uses material factors only.")
    if skipped:
        issues.extend(f"{reason} ({count})" for reason, count in skipped.items() if count)
    state = baseline(data, doc, root, mapped, meshes)
    reimport = migrate(previous, root, doc, state, meshes) if previous else None
    if reimport and any(r["status"] != "preserved" for r in reimport["entries"]):
        issues.append("Material reimport has conflicts or skipped edits. See the Reimport tab for details.")
    write(root / NAME, doc)
    # Verify the same scene and surface budgets even for an offline, no-build conversion.
    with tempfile.TemporaryDirectory(dir=root) as work:
        world, pack, _ = assemble(root, doc, Path(work))
        world.write(Path(work) / "validate.scw")
    stats = dict(
        actors=len(rows),
        meshes=len(world.meshes),
        assets=len(meshes),
        triangles=triangle_count,
        materials=len(pack["materials"]),
        textures=len(pack["layers"]),
        lights=lights + int(sun),
        cameras=len(cameras),
        spawns=spawns,
        skipped=sum(skipped.values()) + sum(unsupported.values()),
    )
    if "ocean" in data:
        stats.update(waves=2, weather_presets=len(data["ocean"]["weather"]),
                     buoyancy_points=len(data["ocean"]["boat"]["points"]))
    if pack["decals"]:
        assigned = {i for actor in pack["instances"] for i in actor["refs"]}
        stats.update(projectors=len(pack["decals"]), decalImages=len(pack["images"]),
                     assignedProjectors=len(assigned))
        for i, entry in enumerate(doc["projectors"]["entries"]):
            if i not in assigned:
                issues.append(f"{entry['source']} has no intersecting mesh bounds.")
    stats.update(physics)
    stats.update(gameplay)
    inventory = _actor_graphs(data, doc, stats)
    return dict(
        **({"gameplay_actors": inventory} if inventory else {}),
        **{key: doc[key] for key in ("chaos", "character", "gameplay", "gameplay_variables") if key in doc},
        project=title,
        level=level,
        **({"startup": data["startup"]} if data.get("startup") else {}),
        engine=str(origin.get("engine") or ""),
        built=False,
        preview=False,
        stats=stats,
        source_audit=origin.get("audit"),
        materialReview=review(data, doc, state, root, meshes, issues),
        **({"materialReimport": reimport} if reimport else {}),
        unsupported=dict(unsupported),
        skipped=dict(skipped),
        warnings=list(dict.fromkeys(issues)),
        actors=rows,
        cameras=cameras,
        **({"shot": doc["unreal"]["shot"]} if "shot" in data else {}),
    )


def unreal(root, opt, sandbox=None, *, project_scan=None):
    from .unreal_project import scan, export_project

    src = source_path(root, opt.source, sandbox)
    if opt.sub == "scan":
        return scan(src)
    launch = getattr(opt, "open", False)
    if launch and (sandbox or not opt.build):
        raise ValueError("Use --open with a local CLI conversion and web build.")
    is_project = src.suffix.lower() == ".uproject"
    flags = {k: True for k in ("content_only", "landscapes", "ocean_research", "physics_bridges") if getattr(opt, k, False)}
    if getattr(opt, "region_cm", None) is not None:
        flags["region_cm"] = opt.region_cm
    if flags and not is_project:
        raise ValueError("Use export options with a .uproject. An existing scene.json includes its export settings.")
    if is_project and sandbox and os.getenv("SCHWARTZ_MCP_UE") != "1":
        raise ValueError(
            "Opening a project can execute project code. Use an exported scene.json or start the MCP server with SCHWARTZ_MCP_UE=1 for trusted projects."
        )
    if not is_project and (opt.sub != "convert" or src.suffix.lower() != ".json" or opt.map):
        raise ValueError("Use a .uproject file, or convert an exported scene.json without --map.")
    dest = root / opt.out
    if dest.is_symlink() or (sandbox and not dest.resolve().is_relative_to(sandbox)):
        raise ValueError("Select an output folder inside the workspace.")
    dest = dest.resolve()
    if dest.is_relative_to(src.parent) and is_project:
        raise ValueError("Create the new project outside the Unreal source directory.")
    if dest.exists():
        raise ValueError(f"Choose a new destination. {dest} already exists.")
    previous = getattr(opt, "preserve_materials", None)
    if previous:
        previous = source_path(root, previous, sandbox)
        project_file = inside(previous, NAME).is_file()
        collection = inside(previous, "levels").is_dir() and inside(previous, "conversion", "report.json").is_file()
        if not previous.is_dir() or not (project_file or collection) or dest.is_relative_to(previous):
            raise ValueError("Choose a previous Schwartz project and a separate, new output directory.")
        if getattr(opt, "all_maps", False) and not collection:
            raise ValueError("For --all-maps, pass a previous multi-map conversion to --preserve-materials.")
    dest.parent.mkdir(parents=True, exist_ok=True)
    if getattr(opt, "all_maps", False):
        from .unreal_batch import convert_maps

        return convert_maps(root, opt, sandbox, src, dest)
    if project_scan is not None:
        flags["project_scan"] = project_scan
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        tmp = Path(tmp)
        stage = tmp / "project"
        warnings = []
        if is_project:
            exported = export_project(src, opt.map, tmp / "export", **flags)
            if opt.sub == "export":
                (tmp / "export").rename(dest)
                return dict(exported, directory=str(dest), scene=str(dest / "scene.json"))
            src = Path(exported["scene"])
            warnings = exported["warnings"]
        from .asset_maps import shared_images

        with shared_images():
            report = convert_scene(src, stage, opt.size, opt.camera, warnings, previous)
        info = stage / "conversion"
        info.mkdir(exist_ok=True)
        summary = dict(
            directory=str(dest),
            report=str(dest / "conversion" / "report.json"),
            gallery=str(dest / "conversion" / "index.html"),
        )
        from .packager import build

        summary["materialReview"] = {k: report["materialReview"][k] for k in ("sourceCount", "reviewCount")}
        if "materialReimport" in report:
            summary["materialReimport"] = report["materialReimport"]["counts"]

        if opt.build:
            product = build(stage)
            summary.update(html=str(dest / "dist" / "index.html"), bytes=product["bytes"])
            report["built"] = True
        if opt.preview:
            from .checks import run_browser

            product = build(stage, agent=True)
            shots = tmp / "capture"
            shots.mkdir()
            result = run_browser(
                dict(
                    mode="inspect",
                    camera="scene",
                    html=product["html"],
                    width=1440,
                    height=810,
                    physicsPreview=any(report["stats"].get(k) for k in ("dynamic_bodies", "start_frozen", "cloth_panels")),
                    angles=1,
                    output=str(shots),
                ),
                tmp,
            )
            shot = result["shots"][0]
            if not shot["visible"] or not shot["triangles"]:
                report["warnings"].append(
                    "Camera sees no geometry. Choose another camera or frame the scene manually."
                )
            shutil.copyfile(inside(shots, shot["file"]), info / "preview.png")
            if "physics" in result:
                shutil.copyfile(shots / "simulation.png", info / "simulation.png")
                summary["simulation"] = str(dest / "conversion" / "simulation.png")
                summary["physics"] = report["physics"] = result["physics"]
            report.update(preview=True, capture=shot)
            summary.update(preview=str(dest / "conversion" / "preview.png"))
        from .unreal_report import report_page

        write(info / "report.json", report)
        report_page(info, report)
        if dest.exists():
            raise ValueError(
                "Output directory was created during conversion. Choose a new destination."
            )
        stage.rename(dest)
        summary.update(
            {
                k: report[k]
                for k in (
                    "project",
                    "engine",
                    "level",
                    "built",
                    "stats",
                    "unsupported",
                    "source_audit",
                    "skipped",
                    "warnings",
                )
            }
        )
        if launch:
            import webbrowser

            try:
                opened = webbrowser.open((dest / "dist" / "index.html").as_uri())
            except (OSError, webbrowser.Error):
                opened = False
            summary["opened"] = opened
            if not opened:
                summary["warnings"].append(
                    "No default browser opened. Open the generated dist/index.html manually."
                )
        return summary
