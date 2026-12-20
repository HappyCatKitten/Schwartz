"""Local-only material audit. Previews use cooked PBR planes, never source-provided URLs."""

from collections import Counter, defaultdict
from hashlib import sha256
import re

import numpy as np
from PIL import Image

from .project import asset_path, inside
from .unreal_reimport import _layer


REVIEW = {"baked", "approximate", "dynamic", "unsupported"}
WARN = re.compile(r"material|texture|texcoord|roughness|metallic|transmission|albedo|opacity|blend|alpha|emiss|UV |projector", re.I)


def _pixels(path, size):
    with Image.open(path) as image:
        if image.format not in ("WEBP", "PNG") or max(image.size) > 4096:
            raise ValueError("Invalid cooked material image")
        return np.asarray(image.resize((size, size), Image.Resampling.BOX).convert("RGBA"), dtype=float) / 255


def _linear(rgb):
    return np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055)**2.4)


def _preview(dest, row, planes, decal=False, size=112):
    """Fixed studio illumination for a material swatch, independent of the scene camera."""
    y, x = np.mgrid[0:size, 0:size]
    x, y = ((v + 0.5) / size * 2 - 1 for v in (x, y))
    bg = (0.012 + (1 - y) * 0.009)[..., None] * np.array([0.87, 0.95, 1.15])
    color = np.asarray(row[:3], dtype=float)
    rough, metal = row[5], row[6]
    opacity, emit = 1, 0
    if planes:
        a = _pixels(planes["a"], size)
        color = color * _linear(a[..., :3])
        if decal:
            opacity = a[..., 3]
        else:
            b, c = (_pixels(planes[k], size) for k in ("b", "c"))
            color *= (.35 + .65 * a[..., 3:4])
            rough = b[..., 2] * rough
            metal = b[..., 3:4] * metal
            emit = _linear(c[..., :3]) * row[7]
            if int(row[8]) & 1:
                opacity = c[..., 3] >= row[9]
            elif int(row[8]) & 2:
                color *= c[..., 3:4]
    if decal:
        rgb = color
    else:
        x, y = x / .88, y / .88
        z = np.sqrt(np.maximum(0, 1 - x*x - y*y))
        opacity = np.where(z > 0, opacity, 0)
        if planes:
            dx, dy = (b[..., 0] * 2 - 1) * row[4], (b[..., 1] * 2 - 1) * row[4]
            x, y = x + dx * z, y - dy * z
            norm = np.maximum(1e-6, np.sqrt(x*x + y*y + z*z))
            x, y, z = x / norm, y / norm, z / norm
        light = np.maximum(0, -.54*x - .65*y + .534*z)
        nh = np.clip(-.308*x - .371*y + .876*z, 0, 1)
        spec = nh ** (2 / np.maximum(0.012, rough)**2)
        edge = (.03 + .38 * np.maximum(.25, x - y)) * (1 - z)**2
        f0 = .04 * (1 - metal) + color * metal
        diffuse = (.21 + 1.15 * light + .24 * (1 - y))[..., None]
        rgb = color * ((1 - metal) * diffuse + .28 * metal) + f0 * spec[..., None] * 2 + emit
        rgb += edge[..., None] * np.array([.88, .96, 1.14])
    rgb = bg + np.asarray(opacity)[..., None] * (rgb - bg)
    rgb = np.clip(rgb / (1 + .21 * rgb), 0, 1)
    srgb = np.where(rgb < .0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - .055)
    Image.fromarray(np.rint(srgb * 255).astype("u1")).save(dest, quality=87, method=4)


def _findings(source, raw, notices):
    results = []
    properties = raw.get("properties", {})
    for prop, record in sorted(properties.items()):
        status = record.get("status", "unsupported")
        if status in ("direct", "constant", "runtime"):
            continue
        if status not in REVIEW:
            status = "unsupported"
        results.append(dict(property=prop, status=status, node=record.get("node"),
                            reason=record.get("reason") or "Review the translated property",
                            textures=record.get("textures", [])))
    seen = {r["reason"] for r in results}
    for warning in sorted(set(notices)):
        message = warning.removeprefix(source).strip(" .")
        if not message or message in seen:
            continue
        match = re.search(r"\b(?:omitted|simplified|readable)\s+(?:decal\s+)?([A-Z_]{2,})\b", message)
        prop = match[1] if match else "MATERIAL"
        if match and any(r["property"] == prop and r["reason"] in message for r in results):
            continue
        results.append(dict(property=prop, status="approximate", reason=message))
        seen.add(message)
    return results


def review(data, doc, state, root, meshes, issues):
    sources = data.get("materialSources", {})
    decal_graphs = data.get("decalMaterialSources", {})
    records = data.get("materials", {})
    decal_sources = data.get("decalMaterials", {})
    paths = {p for p in (*records, *sources) if p}
    decal_paths = {p for p in (*decal_sources, *decal_graphs) if p}
    notices, bindings, cooked = defaultdict(list), defaultdict(list), {}
    by_key = {key: info for key, info in meshes.values()}
    for key, asset in state["assets"].items():
        info = by_key[key]
        for i, slot in enumerate(asset["slots"]):
            material = slot["material"] or asset["source"] or asset["ref"]
            paths.add(material)
            bindings[material].append(dict(mesh=asset["source"] or asset["ref"], asset=key,
                                            slot=slot["slot"], index=i))
            cooked.setdefault(material, (key, i))
            if slot["uncertain"]:
                notices[material, False].append("Could not match this exported section to one source slot")
            notices[material, False].extend(w for w in info.get("warnings", []) if WARN.search(w))
    decals = doc.get("projectors", {})
    projectors = {item["material"]: item for item in decals.get("entries", [])}
    for item in decals.get("entries", []):
        bindings[item["material"]].append(dict(projector=item["source"]))
    # Keep both uses discoverable if an asset appears in both material domains.
    domains = [(p, False) for p in sorted(paths)] + [(p, True) for p in sorted(decal_paths)]
    for warning in issues:
        for path, decal in domains:
            if path in paths and path in decal_paths and decal != bool(re.search("decal|projector", warning, re.I)):
                continue
            raw = (decal_graphs if decal else sources).get(path, {})
            if any(name and name in warning for name in (path, raw.get("root"), raw.get("parent"))):
                notices[path, decal].append(warning)
            elif "Landscape heights exported" in warning and "Landscape" in path:
                notices[path, decal].append(warning)
    rows = []
    folder = inside(root, "conversion", "materials")
    if domains:
        folder.mkdir(parents=True, exist_ok=True)
    for path, decal in domains:
        source = (decal_graphs if decal else sources).get(path, {})
        props = {} if decal else records.get(path, {}).get("pbrMetallicRoughness", {})
        row = [*props.get("baseColorFactor", [.18] * 3)[:3], -1, 1, props.get("roughnessFactor", .6),
               props.get("metallicFactor", 0), 0, 0, .5, 1, 1]
        domain = "decal" if decal else "surface"
        thumbnail = sha256((domain + "|" + path).encode()).hexdigest()[:20] + ".webp"
        planes, preview = {}, "Factor swatch"
        if not decal and path in cooked:
            key, i = cooked[path]
            asset = by_key[key]
            row = asset["materials"][i]
            planes = {k: inside(asset_path(root, key), file) for k, file in _layer(asset, row).items()}
            preview = "Cooked swatch"
        elif decal and path in projectors:
            material = projectors[path]["record"][-12:]
            row[:3] = material[:3]
            planes = {"a": inside(root, "decals", decals["images"][int(material[3])])}
            preview = "Projected decal"
        else:
            notices[path, decal].append("No cooked surface was linked. Preview uses source factors or neutral grey")
        _preview(inside(folder, thumbnail), row, planes, preview == "Projected decal")
        findings = _findings(path, source, notices[path, decal])
        if not findings:
            if source.get("properties"):
                status, reason = "mapped", "No property approximations reported"
            else:
                status, reason = "unverified", "This export has no per-property translation record"
            findings = [dict(property="MATERIAL", status=status, reason=reason)]
        for finding in findings:
            parent = source.get("parent") or (decal_sources.get(path, {}).get("parent") if decal else None)
            rows.append(dict(source=path, domain=domain, parent=parent,
                             preview=preview, thumbnail="materials/" + thumbnail, **finding))
    counts = dict(Counter(r["status"] for r in rows))
    return dict(records=sorted(rows, key=lambda x: (x["status"] not in REVIEW, x["source"], x["property"])),
                sources=sources, decalSources=decal_graphs, bindings=dict(bindings), counts=counts, sourceCount=len(domains),
                reviewCount=sum(counts.get(k, 0) for k in REVIEW))
