"""Audit actual Unreal commandlet GLBs and editable Schwartz imports, offline."""

import argparse
from collections import Counter, defaultdict
from functools import lru_cache
import hashlib
import json
from pathlib import Path
import struct

import numpy as np
from PIL import Image

from material_views import linear, local, read, rgba, srgb, swatch


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def glb(path):
    raw = path.read_bytes()
    magic, version, length, size, kind = struct.unpack_from("<4sIII4s", raw)
    require((magic, version, length, kind) == (b"glTF", 2, len(raw), b"JSON"), "Invalid GLB")
    info = json.loads(raw[20:20+size])
    count, tag = struct.unpack_from("<I4s", raw, 20+size)
    require(tag == b"BIN\0" and count+28+size == len(raw), "Invalid binary section")
    return info, memoryview(raw)[28+size:]


def uv_data(doc, blob, index):
    a = doc["accessors"][index]
    require(a["componentType"] == 5126 and a["type"] == "VEC2" and not a.get("sparse"),
            "Expected Unreal float32 UV pairs")
    view = doc["bufferViews"][a["bufferView"]]
    start, stride = a.get("byteOffset", 0), view.get("byteStride", 8)
    n = a["count"]
    require(n > 0 and stride >= 8 and start >= 0 and start+(n-1)*stride+8 <= view["byteLength"],
            "Invalid UV span")
    return np.ndarray((n, 2), "<f4", buffer=blob, offset=view.get("byteOffset", 0)+start,
                      strides=(stride, 4))


def check_uv(doc, blob, primitive, packed, label):
    """Measure resident and authoring layers separately, including channels unused by the shader."""
    count = Counter()
    with np.load(packed, allow_pickle=False) as data:
        v = data["v"]
        for key, index in primitive["attributes"].items():
            if not key.startswith("TEXCOORD_"):
                continue
            original = uv_data(doc, blob, index)
            channel = int(key[9:])
            if key in data:
                actual, location = data[key], "editable"
            elif channel in (0, 1):
                start = 6 + 2*channel
                actual, location = v[:, start:start+2], "resident"
            else:
                raise ValueError(f"{label} dropped {key}")
            require(np.array_equal(original, actual), f"{label} changed {key}")
            count[f"{location}UV{channel}"] += len(actual)
    return count


def compare_map(label, actual, expected):
    require(actual.shape == expected.shape, f"{label} changed dimensions")
    delta = np.abs(actual.astype("i2") - expected)
    error = int(delta.max())
    require(error == 0, f"{label} differs by up to {error} byte values")
    return int(delta.size)


@lru_cache(maxsize=12)
def resized(path, side, channels, transfer=None):
    """Compare the exported input after the documented per-channel sampling step."""
    with Image.open(path) as src:
        require(src.width*src.height <= 64*1024**2, "Texture too large")
        im = src if src.mode == "RGBA" else src.convert("RGBA")
        planes = []
        for channel in channels:
            plane = im.getchannel(channel)
            if transfer is not None:
                if transfer:
                    lut = np.rint(255*linear(np.arange(256))).astype("u1")
                    plane = plane.point(lut.tolist())
                method = Image.Resampling.BOX
            else:
                method = Image.Resampling.LANCZOS
            planes.append(np.asarray(plane.resize((side, side), method)))
    return np.stack(planes, axis=-1)


def slots(material):
    pbr = material.get("pbrMetallicRoughness", {})
    return dict(base=pbr.get("baseColorTexture"), normal=material.get("normalTexture"),
                orm=pbr.get("metallicRoughnessTexture"), occlusion=material.get("occlusionTexture"),
                emissive=material.get("emissiveTexture"),
                paint=material.get("extras", {}).get("schwartzBaseProduct", {}).get("multiplierTexture"))


def factors(material, row, pane):
    label = material["name"]
    pbr = material.get("pbrMetallicRoughness", {})
    base = pbr.get("baseColorFactor", [1.0]*4)
    glow = np.asarray(material.get("emissiveFactor", [0.0]*3))
    glow = glow * material.get("extensions", {}).get("KHR_materials_emissive_strength", {}).get(
        "emissiveStrength", 1)
    target = [*base[:3], material.get("normalTexture", {}).get("scale", 1),
              pbr.get("roughnessFactor", 1), pbr.get("metallicFactor", 1), float(glow.max())]
    require(np.allclose(target, row[:3]+row[4:8], atol=1e-6, rtol=0), f"{label} changed PBR factors")
    extras = material.get("extras", {})
    alpha = material.get("alphaMode", "OPAQUE")
    if alpha == "BLEND":
        require(pane and np.isclose(pane["opacity"], base[3])
                and np.isclose(pane["ior"], extras.get("schwartzGlassIOR", 0)),
                f"{label} lost transmission")
    require(bool(row[8] & 8) == bool(extras.get("schwartzSineHz")), f"{label} changed emission timing")
    require(bool(row[8] & 64) == bool(material.get("doubleSided")), f"{label} changed sidedness")
    return dict(linearBase=base[:3], normalScale=target[3], roughness=target[4], metalness=target[5],
                emission=glow.tolist(), sineHz=extras.get("schwartzSineHz", 0),
                alpha=alpha, transmission=pane, paint=bool(row[8]&2))


def compare_texture_set(raw, lookup, gltf, mat, folder, data, i):
    row = data["materials"][i]
    props = factors(mat, row, data.get("transmission", {}).get(str(i)))
    info = dict(factors=props, inputs={}, valuesChecked=0)
    if row[3] < 0:
        require(not any(slots(mat).values()), f"{mat['name']} lost texture set")
        return info
    files = data["layers"][row[3]]
    a, b, c = [rgba(local(folder, files[k])) for k in "abc"]
    side = data["texture_size"]
    require(a.shape == b.shape == c.shape == (side, side, 4), "Packed map size mismatch")
    expected = {
        "base": np.full_like(a[..., :3], 255),
        "occlusion": np.full_like(a[..., 3:], 255),
        "normal": np.full_like(b[..., :2], 128),
        "orm": np.full_like(b[..., 2:], 255),
        "emissive": np.zeros_like(c[..., :3]),
        "paint": np.full_like(c[..., 3:], 255),
    }
    channels = dict(base="RGB", normal="RG", orm="GB", occlusion="R", emissive="RGB", paint="R")
    if row[7] > 0:
        expected["emissive"][:] = srgb(np.array(props["emission"])/row[7])
    for key, ref in slots(mat).items():
        if not ref:
            continue
        tex = gltf["textures"][ref["index"]]
        uri = gltf["images"][tex["source"]]["uri"]
        src = lookup[uri]
        path = local(raw, uri)
        uv = ref.get("texCoord", 0)
        require(uv == 0 and not ref.get("extensions"), "These benchmark materials need native UV0")
        label = f"{mat['name']} {key}"
        item = dict(asset=src["asset"], uv=uv, srgb=src["srgb"], channels=channels[key])
        info["inputs"][key] = item
        if key == "paint":
            mask = mat["extras"]["schwartzBaseProduct"]
            channel = mask["channel"]
            require(row[8] & 2 and src["srgb"] == mask["srgb"], f"{label} changed mask semantics")
            item["channels"] = channel
            expected[key] = resized(path, side, channel[0], src["srgb"])
        else:
            require(src["srgb"] == (key in ("base", "emissive")), f"{label} colour space mismatch")
            values = resized(path, side, channels[key])
            if key == "normal":
                flipped = src["invertedGreenOnExport"]
                require(flipped != src["flipGreenChannel"], f"{label} expected one green conversion")
                error = np.abs(b[..., 1].astype("i2") - (255-values[..., 1]))
                item.update(sourceFlipGreen=src["flipGreenChannel"], invertedOnExport=flipped,
                            invertedGreenMaeByte=round(float(error.mean()), 4))
            elif key == "occlusion":
                values = np.rint(255 - ref.get("strength", 1)*(255-values)).astype("u1")
            elif key == "emissive":
                if row[7] > 0:
                    values = srgb(linear(values) * (np.array(props["emission"])/row[7]))
                else:
                    values = np.zeros_like(values)
            expected[key] = values
    for key, value in dict(base=a[..., :3], occlusion=a[..., 3:], normal=b[..., :2],
                           orm=b[..., 2:], emissive=c[..., :3], paint=c[..., 3:]).items():
        info["valuesChecked"] += compare_map(mat["name"]+" "+key, value, expected[key])
    return info


def role_map(doc):
    return {v: k for k, v in doc["unreal"].get("oceanActors", {}).items()}


def audit(source, project):
    """Check all placed GLB sections, even duplicates hidden by shared texture arrays."""
    original = read(source / "scene.json")
    doc = read(project / "schwartz.json")
    report = read(project / "conversion/report.json")
    roles = role_map(doc)
    before = {a["name"]: a for a in original["actors"] if a.get("mesh") and a.get("visible", True)}
    after = {a["source"]: a for a in report["actors"] if a["asset"] in doc["assets"]}
    require(before.keys() == after.keys(), "Changed actor set")
    actors = {a["name"]: a for a in doc["actors"]}
    used, assigned = defaultdict(list), defaultdict(list)
    for key, old in before.items():
        new = after[key]
        asset = new["asset"]
        require(new["label"] == old["label"] and actors[new["name"]]["asset"] == asset,
                f"{key} changed assignment or label")
        require(doc["assets"][asset]["unreal"] == old["mesh"], f"{key} changed mesh")
        used[asset].append(key)
    by_name, tex_hashes, uv_counts = {}, {}, Counter()
    checked, neutral, sections = 0, [], 0
    for asset, names in sorted(used.items()):
        root = local(project, "assets", asset)
        data = read(root / "asset.json")
        model = doc["assets"][asset]
        src = original["meshes"][model["unreal"]]
        file = local(source, src["file"])
        require(digest(file) == model["sha256"], f"{asset} changed GLB")
        spec, blob = glb(file)
        primitives = [p for mesh in spec["meshes"] for p in mesh["primitives"]]
        require(len(primitives) == len(data["meshes"]), f"{asset} changed section count")
        for p, part in zip(primitives, data["meshes"]):
            sections += 1
            slot, i = p["material"], part["material"]
            mat = spec["materials"][slot]
            name = mat["name"]
            require(name == data["material_names"][i], f"{asset} changed material")
            key = src["materials"][slot] if src["materials"] else None
            if key:
                require(name == original["materials"][key]["name"], f"{asset} mismatched UE slot")
                for actor in names:
                    require(before[actor]["materials"][slot] == key, f"{actor} changed override")
            uv_counts.update(check_uv(spec, blob, p, local(root, part["file"]), asset))
            result = compare_texture_set(file.parent, original["textureSources"], spec, mat, root, data, i)
            checked += result.pop("valuesChecked")
            for ref in slots(mat).values():
                if ref:
                    image = spec["textures"][ref["index"]]["source"]
                    uri = spec["images"][image]["uri"]
                    if uri not in tex_hashes:
                        tex_hashes[uri] = digest(local(file.parent, uri))
            result.update(source=key, idColor="#%02x%02x%02x" % swatch(name))
            require(by_name.setdefault(name, result) == result, f"Conflicting material name {name}")
            for actor in names:
                assigned[name].append([actor, before[actor]["label"], asset])
            values = result["factors"]["linearBase"]
            if "base" not in result["inputs"] and max(values)-min(values) < 1e-7:
                role = roles.get(after[names[0]]["name"])
                neutral.append(dict(material=name, role=role, linearBase=values, source=key))
    for name in sorted(by_name):
        by_name[name]["assignments"] = len(assigned[name])
        by_name[name]["firstActor"] = sorted(assigned[name])[0]
    scene = dict(source=original["source"]["map"], assets=len(used), sections=sections,
                 actors=len(before), bindings=sum(map(len, assigned.values())),
                 valuesChecked=checked, UVPairs=dict(sorted(uv_counts.items())),
                 normalInputs=sum("normal" in item["inputs"] for item in by_name.values()),
                 materials=dict(sorted(by_name.items())), neutral=neutral,
                 textures=len(tex_hashes),
                 inputDigest=hashlib.sha256(json.dumps(tex_hashes, sort_keys=True).encode()).hexdigest(),
                 originalWarnings=[w for w in original["warnings"] if "omitted" in w.lower()
                                   and w.startswith(("/Game/", "Landscape "))])
    return scene


def check_decal_image(path, original, params, sources):
    """Independently verify colour premultiplication and the opacity source channel."""
    base, alpha = params["BASE_COLOR"], params.get("OPACITY", {})
    uri = base["image"]["uri"]
    raw = rgba(local(original, "glb", uri))
    atlas = rgba(path)
    rgb = linear(raw[..., :3]) if sources[uri]["srgb"] else raw[..., :3].astype("f4")/255
    if alpha.get("image"):
        require(alpha["image"]["uri"] == uri, "Unexpected separate decal opacity input")
        source = alpha["channel"]
        opacity = raw[..., 3].astype("f4")/255 if source == "A" else rgb[..., "RGB".index(source[0])]
    else:
        source, opacity = "constant", np.ones(raw.shape[:2], "f4")
    # Keep opacity independent of colour even when both use the same source channel.
    opacity = opacity * alpha.get("factor", [1])[0]
    if base["channel"] == "A":
        rgb = np.repeat(raw[..., 3:].astype("f4")/255, 3, axis=2)
    elif base["channel"] in ("R", "G", "B"):
        channel = "RGB".index(base["channel"])
        rgb = np.repeat(rgb[..., channel:channel+1], 3, axis=2)
    target = np.empty_like(atlas)
    for k in range(4):
        channel = rgb[..., k]*opacity if k < 3 else opacity
        filtered = np.asarray(Image.fromarray(channel).resize(atlas.shape[1::-1], Image.Resampling.BOX))
        target[..., k] = srgb(filtered) if k < 3 else np.rint(255*filtered).astype("u1")
    return source, compare_map(path.name, atlas, target)


def projectors(source, project, reference):
    """Compare with the independent scene-specific camera, projection and exposure recipe."""
    raw, doc = read(source / "scene.json"), read(project / "schwartz.json")
    original, spec = read(reference / "lab/scene.json"), read(reference / "cooked/pack.json")
    gain = read(reference / "cooked/meta.json")["emissionGain"]
    by_id = [a for a in original["actors"] if a["cls"] == "DecalActor" and a["visible"]]
    expected = {a["name"]: (a, row) for a, row in zip(
        sorted(by_id, key=lambda a: a["order"]), spec["decals"], strict=True)}
    layers = doc["projectors"]["images"]
    entries = doc["projectors"]["entries"]
    ids = {e["source"] for e in entries}
    require(len(entries) == len(ids) == len(expected) and ids == expected.keys(), "Lost projected decal")
    require(len(layers) == len(spec["images"]), "Missing projected image")
    records, unique, checked = {}, {}, 0
    peak = np.zeros(2)
    for entry in entries:
        source_id = entry["source"]
        actor, old = expected[source_id]
        require((actor["material"], actor["order"], actor["label"]) ==
                (entry["material"], entry["order"], entry["label"]), f"Reassigned {source_id}")
        row = np.array(entry["record"], "f8")
        layer = int(row[15])
        key = entry["material"]
        params = raw["decalMaterials"][key]
        input_file = params["BASE_COLOR"]["image"]["uri"]
        image_path = local(project, "decals", layers[layer])
        if layer not in unique:
            alpha, values = check_decal_image(image_path, source, params, raw["textureSources"])
            checked += values
            unique[layer] = (input_file, int(old[15]), alpha)
        file, old_index, alpha = unique[layer]
        require(file == input_file and old_index == old[15], f"{source_id} changed image mapping")
        # Projectors are sorted by actor in the general importer. Compare by source ID and
        # compensate only for layer numbering and the dedicated profile's exposure multiplier.
        row[15] = old[15]
        row[16:19] *= gain
        delta = np.abs(row - old)
        peak = np.maximum(peak, [delta[:12].max(), delta[12:].max()])
        name = params["name"]
        rec = records.setdefault(name, dict(asset=key, texture=raw["textureSources"][file]["asset"],
            idColor="#%02x%02x%02x" % swatch("decal/"+name), alpha=alpha,
            baseChannel=params["BASE_COLOR"]["channel"], tint=entry["record"][12:15],
            emission=entry["record"][16:19], roughness=entry["record"][19],
            firstActor=[source_id, entry["label"]], instances=0))
        rec["instances"] += 1
    require(peak.max() < 1e-6 and len(unique) == len(layers), "Projector transform or input mismatch")
    stats = read(project / "conversion/report.json")["stats"]
    require(stats["assignedProjectors"] == len(entries), "Projector has no recipient")
    return dict(projectors=len(entries), images=len(layers), palette=dict(sorted(records.items())),
                valuesChecked=checked, matrixMaxError=float(peak[0]), propertyMaxError=float(peak[1]),
                referenceExposure=gain)


def lower_counts(project):
    doc = read(project / "schwartz.json")
    assets = {k: read(local(project, "assets", k, "asset.json")) for k in doc["assets"]}
    stats = dict(paintMask=0, flicker=0, glass=0, projectors=len(doc.get("projectors", {}).get("entries", [])))
    hose = []
    for actor in doc["actors"]:
        if actor["asset"] not in assets:
            continue
        data = assets[actor["asset"]]
        for mesh in data["meshes"]:
            i = mesh["material"]
            row = data["materials"][i]
            stats["paintMask"] += bool(row[8] & 2)
            stats["flicker"] += bool(row[8] & 8)
            stats["glass"] += str(i) in data.get("transmission", {})
            if data["material_names"][i] == "M_Hose_temp":
                hose.append(dict(actor=actor["name"], linearBase=row[:3]))
    return dict(**stats, hose=sorted(hose, key=lambda x: x["actor"]))


def check_hose(old, new):
    require(len(old) == len(new) == 2, "Expected both hoses")
    for a, b in zip(old, new):
        require(a["actor"] == b["actor"], "Hose actor changed")
        require(np.allclose(a["linearBase"], [.5]*3, atol=1e-6), "Expected neutral legacy hose")
        require(np.allclose(b["linearBase"], np.array([149, 25, 10])/255, atol=1e-6, rtol=0),
                "Expected linear inline hose colour")


def lower_sector(source, project, before, reference):
    current = audit(source, project)
    definitions = read(reference / "cooked/actors.json")
    original = {key: (label, mat) for key, label, _, mat in definitions}
    first = lower_counts(before)
    last = lower_counts(project)
    check_hose(first["hose"], last["hose"])
    require(not current["neutral"], "Unexplained neutral Lower Sector fallback")
    expected = read(source / "scene.json")
    names = {a["name"]: (a["label"], a["materials"][0].split("/")[-1])
             for a in expected["actors"] if a.get("mesh")}
    require(names == original, "Mesh assignment differs from the original independent actor export")
    require(not current["originalWarnings"], "Unresolved graph warning")
    for field in ("paintMask", "glass", "flicker", "projectors"):
        require(first[field] == 0 and last[field] > 0, f"Unexpected {field} baseline")
    current.update(before=first, after=last, decals=projectors(source, project, reference))
    return current


def ocean_research(source, project, sable):
    current = audit(source, project)
    notes = {
        ("Untextured Landscape", "bed"): "Height mesh placeholder. The player supplies sand and rock in ocean_scene.shoreline.",
        ("M_Ocean_Master", "grid"): "Grid placeholder. The player hides the flat grid and uses displaced water.",
        ("Screen", "hull"): "Source Screen slot uses a constant white metallic surface without a colour texture.",
    }
    for neutral in current["neutral"]:
        key = neutral["material"], neutral["role"]
        require(key in notes, "Unexplained neutral OceanResearch fallback")
        neutral["reason"] = notes[key]
    if sable:
        public = read(sable / "schwartz.json")
        hull = public["unreal"]["oceanActors"]["hull"]
        actor, = [a for a in public["actors"] if a["name"] == hull]
        require(actor["asset"] == "Sable", "Expected public hull replacement")
        model = read(sable / "assets/Sable/asset.json")
        current["publicReplacement"] = dict(actor=hull, privateAsset="SM_Boat", publicAsset="Sable",
            triangles=model["triangles"], materials=model["material_names"],
            note="The public player uses the original Schwartz vessel. Hull surface tests above use the private source conversion.")
    return current


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lower-export", required=True, type=Path)
    parser.add_argument("--lower", required=True, type=Path)
    parser.add_argument("--before", required=True, type=Path)
    parser.add_argument("--reference", required=True, type=Path, help="Independent Lower Sector lab/ and cooked/ roots")
    parser.add_argument("--ocean-export", required=True, type=Path)
    parser.add_argument("--ocean", required=True, type=Path)
    parser.add_argument("--sable", type=Path)
    args = parser.parse_args()
    lower = lower_sector(args.lower_export, args.lower, args.before, args.reference)
    ocean = ocean_research(args.ocean_export, args.ocean, args.sable)
    print(json.dumps(dict(schema=1, lower=lower, ocean=ocean,
                          scope="GLB to editable imports. Exact packed channel bytes after resampling. UV counts are per vertex. No frame or lighting comparison."),
                     indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
