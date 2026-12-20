"""Carry only local surface edits into a fresh conversion of the same Unreal level."""

from collections import Counter, defaultdict
from copy import deepcopy
from pathlib import Path
import shutil

from PIL import Image

from .project import NAME, asset_path, digest, inside, name, number, project, read, validate_actor, write


ACTOR_FIELDS = ("color", "roughness", "metallic", "glow", "material")
ROW_FIELDS = ("red", "green", "blue", None, "normalScale", "roughness", "metallic",
              "emissive", "flags", "cutoff", "tilingU", "tilingV")
DECAL_FIELDS = ("red", "green", "blue", None, "emissionR", "emissionG", "emissionB",
                "roughness", "depthFade", "premultiplied")


def _binding(row):
    return {f: row[f] for f in ACTOR_FIELDS if f in row}


def _mesh(asset):
    return asset.get("source") or asset["ref"].split("#", 1)[0]


def _layer(info, row):
    slot = row[3]
    if slot == -1:
        return {}
    if int(slot) != slot or not 0 <= slot < len(info["layers"]):
        raise ValueError("Invalid material texture layer")
    return info["layers"][int(slot)]


def _plane(folder, filename):
    # All toolkit-generated images sit directly beside the material or asset manifest.
    if not isinstance(filename, str) or Path(filename).name != filename or "\\" in filename:
        raise ValueError("Expected a material image filename inside its asset directory")
    path = inside(folder, filename)
    if path.suffix.lower() not in (".webp", ".png") or not path.is_file() or path.stat().st_size > 64 << 20:
        raise ValueError(f"Invalid material image {filename}")
    return path


def _hashes(folder, info, row):
    return {k: digest(_plane(folder, file)) for k, file in _layer(info, row).items()}


def _copy_image(old, new):
    with Image.open(old) as im:
        if im.format not in ("WEBP", "PNG") or im.width != im.height or im.width > 4096 or im.is_animated:
            raise ValueError(f"Invalid material image {old.name}")
        im.verify()
    shutil.copyfile(old, new)


def _slot_identity(info, i, mesh, materials):
    """Match the material name exported into the GLB to the original static-mesh slot."""
    display = info["material_names"][i]
    sources = mesh.get("materials", [])
    slots = mesh.get("slots", [])
    matches = [j for j, src in enumerate(sources) if materials.get(src, {}).get("name") == display]
    if len(matches) == 1:
        index = matches[0]
    elif len(sources) == 1 and len(info["material_names"]) == 1:
        index = 0
    else:
        # Never guess an index when the glTF exporter reordered or merged sections.
        return display, None, bool(sources)
    return (slots[index] if index < len(slots) else display), sources[index], False


def baseline(data, doc, root, mapped, meshes):
    """Record untouched imported values before any local changes are carried forward."""
    actors, assets = {}, {}
    for row, actor in mapped:
        if "mesh" not in row:
            continue
        actors[actor["name"]] = dict(source=row["name"], actor=row.get("actor", row["name"]),
                                     component=row.get("component"), instance=row.get("instance"),
                                     asset=actor["asset"], defaults=_binding(actor))
    for ref, (key, info) in meshes.items():
        mesh = data["meshes"][ref]
        folder = asset_path(root, key)
        slots = []
        for i, record in enumerate(info["materials"]):
            title, src, ambiguous = _slot_identity(info, i, mesh, data.get("materials", {}))
            slots.append(dict(slot=title, material=src, uncertain=ambiguous, values=list(record),
                              planes=_hashes(folder, info, record),
                              transmission=deepcopy(info.get("transmission", {}).get(str(i)))))
        assets[key] = dict(ref=ref, source=mesh.get("source"), slots=slots)
    state = dict(version=1, actors=actors, assets=assets)
    if "projectors" in doc:
        projectors = doc["projectors"]
        hashes = [digest(_plane(inside(root, "decals"), f)) for f in projectors["images"]]
        state["projectors"] = [
            dict(source=e["source"], material=e["material"], values=list(e["record"][12:]),
                 image=hashes[e["record"][15]]) for e in projectors["entries"]
        ]
    # The source record is provenance. Recompute compiled values from the new export,
    # never overwrite upstream instance parameters with stale source data.
    for field, key in (("materialSources", "sources"), ("decalMaterialSources", "decalSources")):
        if data.get(field):
            state[key] = {src: {k: obj[k] for k in ("parent", "root", "overrides") if k in obj}
                          for src, obj in data[field].items()}
    doc["unreal"]["materialImport"] = state
    return state


def _prior_state(previous, old):
    state = old["unreal"].get("materialImport")
    if state is not None:
        if state.get("version") != 1:
            raise ValueError("Unsupported material-import manifest version")
        return state
    # Older conversions recorded the exported row name only in the local report.
    report = read(inside(previous, "conversion", "report.json"))
    assets = {k: dict(ref=v["unreal"], slots=[]) for k, v in old["assets"].items() if v.get("unreal")}
    actors = {r["name"]: dict(source=r["source"], asset=r["asset"], defaults={})
              for r in report["actors"] if r.get("source") and r["asset"] in assets}
    return dict(version=0, actors=actors, assets=assets)


def _copy_library(previous, old, root, doc, log):
    """Only copy registered material manifests and referenced PBR planes or derived maps."""
    for key, record in sorted(old["materials"].items()):
        source = asset_path(previous, name(key), True)
        target = asset_path(root, key, True)
        info = read(inside(source, "material.json"))
        if info.get("version") != 1 or len(info["materials"]) != 1 or len(info["layers"]) > 256:
            raise ValueError(f"Unsupported registered material {key}")
        target.mkdir(parents=True)
        allowed = {layer[c] for layer in info["layers"] for c in "abc"}
        allowed.update(info.get("maps", {}).values())
        for file in sorted(allowed):
            _copy_image(_plane(source, file), inside(target, file))
        write(inside(target, "material.json"), info)
        doc["materials"][key] = deepcopy(record)
        log("preserved", key, key, ["material"], "Copied the registered material and its referenced images")


def _actors(old, prior, doc, fresh, log):
    def identity(record):
        if not prior["version"]:
            return (record["source"],)
        return record["actor"], record["component"], record["instance"]

    old_actors = {actor["name"]: actor for actor in old["actors"]}
    new_actors = {actor["name"]: actor for actor in doc["actors"]}
    before = Counter(identity(r) for r in prior["actors"].values())
    after = defaultdict(list)
    for key, link in fresh["actors"].items():
        after[identity(link)].append((key, link))
    for key, link in prior["actors"].items():
        actor = old_actors.get(key)
        if actor is None:
            continue
        edits = {k: value for k, value in _binding(actor).items() if value != link["defaults"].get(k)}
        if not edits:
            continue
        index = identity(link)
        matches = after[index]
        if len(matches) != 1 or before[index] != 1:
            log("skipped", link["source"], key, list(edits), "Source component missing or ambiguous")
            continue
        target, match = matches[0]
        if actor["asset"] != link["asset"] or _mesh(prior["assets"][link["asset"]]) != _mesh(fresh["assets"][match["asset"]]):
            log("skipped", link["source"], key, list(edits), "Mesh changed on the source component")
            continue
        if "material" in edits and edits["material"] not in doc["materials"]:
            raise ValueError(f"Missing registered material on {key}")
        new_actors[target].update(edits)
        validate_actor(new_actors[target])
        log("preserved", link["source"], target, list(edits), "Matched the original actor and component")


def _slot_index(state):
    index = defaultdict(list)
    for key, asset in state["assets"].items():
        for i, slot in enumerate(asset["slots"]):
            index[(_mesh(asset), slot["slot"], slot["material"])].append((key, i))
    return index


def _slot_edits(info, i, baseline, directory):
    row = info["materials"][i]
    if len(row) != 12:
        raise ValueError("Invalid material row")
    values = {}
    for index, field in enumerate(ROW_FIELDS):
        if field and baseline["values"][index] != row[index]:
            maximum = 1 if field in ("roughness", "metallic", "cutoff") else (1023 if field == "flags" else 4096)
            minimum = -4096 if field in ("normalScale", "tilingU", "tilingV") else 0
            value = number(row[index], minimum, maximum, field)
            if field == "flags" and (value < 0 or int(value) != value):
                raise ValueError("Invalid material flags")
            values[index] = value
    hashes = _hashes(directory, info, row)
    planes = {k for k in set(hashes) | set(baseline["planes"]) if hashes.get(k) != baseline["planes"].get(k)}
    pane = info.get("transmission", {}).get(str(i))
    glass = pane != baseline["transmission"]
    return values, planes, glass


def _slots(previous, prior, root, fresh, meshes, log):
    """Three-way merge by source mesh, slot name and material, independent of cooked indices."""
    before, after = _slot_index(prior), _slot_index(fresh)
    new_info = {key: info for key, info in meshes.values()}
    dirty = set()
    for key, asset in prior["assets"].items():
        if not asset["slots"]:
            continue
        folder = asset_path(previous, key)
        info = read(inside(folder, "asset.json"))
        for i, original in enumerate(asset["slots"]):
            label = f"{key} / {original['slot']}"
            source = original["material"] or _mesh(asset)
            if i >= len(info["materials"]):
                log("skipped", source, label, [], "Previous cooked row was removed")
                continue
            values, planes, glass = _slot_edits(info, i, original, folder)
            fields = [ROW_FIELDS[k] for k in values] + ["plane " + k for k in sorted(planes)]
            if glass:
                fields.append("transmission")
            if not fields:
                continue
            identity = _mesh(asset), original["slot"], original["material"]
            matches = after[identity]
            old_matches = before[identity]
            if len(matches) > 1 or len(old_matches) > 1:
                # Mesh variants can share some slots while differing at others.
                matches = [(k, j) for k, j in matches if fresh["assets"][k]["ref"] == asset["ref"]]
                old_matches = [(k, j) for k, j in old_matches if prior["assets"][k]["ref"] == asset["ref"]]
            if original["uncertain"] or len(matches) != 1 or len(old_matches) != 1:
                log("skipped", source, label, fields, "Slot changed, merged or lacks an unambiguous source identity")
                continue
            target, j = matches[0]
            current = fresh["assets"][target]["slots"][j]
            out = new_info[target]
            row = out["materials"][j]
            old_row = info["materials"][i]
            new_files, old_files = _layer(out, row), _layer(info, old_row)
            if current["uncertain"] or planes - new_files.keys() or planes - old_files.keys():
                log("skipped", source, label, fields, "Texture layout or source association changed")
                continue
            conflicts = []
            for index, value in values.items():
                if row[index] not in (original["values"][index], value):
                    conflicts.append(ROW_FIELDS[index])
                row[index] = value
            for channel in sorted(planes):
                src = _plane(folder, old_files[channel])
                dest = _plane(asset_path(root, target), new_files[channel])
                if current["planes"][channel] not in (original["planes"].get(channel), digest(src)):
                    conflicts.append("plane " + channel)
                _copy_image(src, dest)
            if glass:
                pane = info.get("transmission", {}).get(str(i))
                if current["transmission"] not in (original["transmission"], pane):
                    conflicts.append("transmission")
                if pane is None:
                    out.get("transmission", {}).pop(str(j), None)
                else:
                    out.setdefault("transmission", {})[str(j)] = deepcopy(pane)
            dirty.add(target)
            reason = "Local values won simultaneous source changes in " + ", ".join(conflicts) if conflicts else (
                "Kept local edits. Untouched fields use the fresh export"
            )
            log("conflict" if conflicts else "preserved", source, f"{target} / {current['slot']}", fields, reason)
    for key in dirty:
        write(inside(asset_path(root, key), "asset.json"), new_info[key])


def _projectors(previous, old, prior, root, doc, log):
    """Keep paint parameters independent of refreshed projection matrices and atlas indices."""
    if "projectors" not in prior:
        return
    before, after = old.get("projectors", {}), doc.get("projectors", {})
    current = {(e["source"], e["material"]): e for e in before.get("entries", [])}
    targets = defaultdict(list)
    for row in after.get("entries", []):
        targets[row["source"], row["material"]].append(row)
    old_folder = inside(previous, "decals")
    new_folder = inside(root, "decals")
    images = after.get("images", [])
    slots = {digest(_plane(new_folder, f)): i for i, f in enumerate(images)}
    for original in prior["projectors"]:
        identity = original["source"], original["material"]
        if identity not in current:
            continue
        edited = current[identity]["record"]
        changes = {i: k for i, k in enumerate(DECAL_FIELDS)
                   if k and edited[i + 12] != original["values"][i]}
        old_image = _plane(old_folder, before["images"][edited[15]])
        fingerprint = digest(old_image)
        changed_image = fingerprint != original["image"]
        fields = list(changes.values()) + (["image"] if changed_image else [])
        if not fields:
            continue
        actor, material = identity
        if len(targets[identity]) != 1:
            log("skipped", material, actor, fields, "Projector missing or ambiguous")
            continue
        record = targets[identity][0]["record"]
        conflicts = []
        for i, field in changes.items():
            value = number(edited[i + 12], -1 if i == 7 else 0, 1 if i in (7, 9) else 4096, field)
            if record[i + 12] not in (original["values"][i], value):
                conflicts.append(field)
            record[i + 12] = value
        if changed_image:
            fresh_image = _plane(new_folder, images[record[15]])
            if fingerprint not in slots:
                # The new source may share this atlas layer across several instances.
                # Append a private copy, never overwrite a shared layer.
                with Image.open(fresh_image) as dst, Image.open(old_image) as src:
                    same = src.format == "WEBP" and src.size == dst.size
                    fits = len(images) < 256 and (len(images) + 1) * dst.width**2 <= 32 * 1024**2
                if same and fits:
                    filename = "local-" + fingerprint[:20] + ".webp"
                    _copy_image(old_image, inside(new_folder, filename))
                    slots[fingerprint] = len(images)
                    images.append(filename)
                else:
                    log("skipped", material, actor, ["image"], "Projector atlas dimensions or budget changed")
                    fields.remove("image")
            if fingerprint in slots:
                if digest(fresh_image) not in (original["image"], fingerprint):
                    conflicts.append("image")
                record[15] = slots[fingerprint]
        if fields:
            reason = "Local paint won simultaneous source changes in " + ", ".join(conflicts) if conflicts else (
                "Restored local paint on the refreshed projector"
            )
            log("conflict" if conflicts else "preserved", material, actor, fields, reason)


def migrate(previous, root, doc, state, meshes):
    """Called only on a temporary output tree. The previous project is always read-only."""
    if not inside(previous, NAME).is_file():
        collection = read(inside(previous, "conversion", "report.json"))
        matches = [item for item in collection["maps"] if item.get("map") == doc["unreal"]["level"]]
        if len(matches) > 1:
            raise ValueError("Ambiguous map in previous material collection")
        if not matches or "error" in matches[0]:
            return dict(entries=[], counts={}, notes=["No previous converted counterpart. Used fresh source values."])
        previous = inside(previous, "levels", name(matches[0]["id"]))
    old = project(previous)
    if any(old.get("unreal", {}).get(k) != doc["unreal"][k] for k in ("project", "level")):
        raise ValueError("Material reimport requires a previous Schwartz conversion of the same Unreal project and map")
    prior = _prior_state(previous, old)
    entries = []
    notes = ["Transferred material edits only. New geometry, transforms, gameplay, cameras and lighting come from the fresh import."]
    if not prior["version"]:
        notes.append("Legacy report matched actor rows. No baseline exists to distinguish hand-edited asset slots.")
    def log(status, source, target, fields, reason):
        entries.append(dict(status=status, source=source, target=target, fields=fields, reason=reason))

    _copy_library(previous, old, root, doc, log)
    _actors(old, prior, doc, state, log)
    _slots(previous, prior, root, state, meshes, log)
    _projectors(previous, old, prior, root, doc, log)
    counts = dict(Counter(item["status"] for item in entries))
    return dict(entries=entries, counts=counts, notes=notes)
