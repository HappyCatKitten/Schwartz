"""Static import adapters. All outputs have glTF axes, units and top-left UVs."""

import base64
import json
import struct
from urllib.parse import unquote

import numpy as np
from scipy.spatial.transform import Rotation


def local_file(root, name):
    """External references may only read regular files under the import folder."""
    path = (root / name.replace("\\", "/")).resolve()
    if not path.is_relative_to(root.resolve()) or not path.is_file():
        raise ValueError(f"Missing file or path outside asset folder: {name}")
    return path


def entry(seq, index):
    if type(index) is not int or index < 0 or index >= len(seq):
        raise ValueError(f"Invalid glTF index {index}")
    return seq[index]


def gltf(path, nodes, warnings):
    raw = path.read_bytes()
    blob = None
    if path.suffix.lower() == ".glb":
        if len(raw) < 20 or struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)):
            raise ValueError("Invalid binary glTF 2 header")
        size, tag = struct.unpack_from("<I4s", raw, 12)
        if tag != b"JSON" or size + 20 > len(raw):
            raise ValueError("Invalid GLB JSON chunk")
        if len(raw) > 20 + size:
            n, kind = struct.unpack_from("<I4s", raw, 20 + size)
            if kind != b"BIN\0" or size + 28 + n > len(raw):
                raise ValueError("Invalid GLB binary chunk")
            blob = memoryview(raw)[28 + size : 28 + size + n]
        raw = raw[20 : 20 + size]
    doc = json.loads(raw)
    if doc["asset"]["version"] != "2.0":
        raise ValueError("Expected glTF 2.0")
    if doc.get("animations") or doc.get("skins"):
        warnings.append("Animation and skinning omitted. Only the static mesh pose was imported.")
    supported = {
        "KHR_materials_emissive_strength",
        "EXT_texture_webp",
        "KHR_texture_transform",
        "KHR_mesh_quantization",
    }
    for extension in set(doc.get("extensionsUsed", [])) - supported:
        if extension in (
            "KHR_draco_mesh_compression",
            "EXT_meshopt_compression",
            "EXT_mesh_gpu_instancing",
            "KHR_texture_basisu",
        ):
            raise ValueError(f"Re-export as uncompressed glTF without {extension}")
        warnings.append(f"Using core glTF fallback for {extension}.")

    def uri(ref):
        if ref.startswith("data:") and ";base64," in ref:
            return base64.b64decode(ref.split(",", 1)[1], validate=True)
        return local_file(path.parent, unquote(ref)).read_bytes()

    buffers = []
    for buf in doc.get("buffers", []):
        data = uri(buf["uri"]) if "uri" in buf else blob
        n = buf["byteLength"]
        if data is None or n < 0 or n > len(data):
            raise ValueError("Truncated glTF buffer")
        buffers.append(memoryview(data)[:n])

    def view(index):
        v = entry(doc["bufferViews"], index)
        buf = entry(buffers, v["buffer"])
        start, length = v.get("byteOffset", 0), v["byteLength"]
        if start < 0 or length < 0 or start + length > len(buf):
            raise ValueError("glTF buffer view exceeds binary data")
        return buf[start : start + length]

    def array(index, shape):
        a = entry(doc["accessors"], index)
        if "sparse" in a or a["type"] != shape:
            raise ValueError(f"Expected dense glTF {shape} accessor")
        dtype = np.dtype(
            {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[
                a["componentType"]
            ]
        )
        width = 1 if shape == "SCALAR" else int(shape[-1])
        buf = view(a["bufferView"])
        stride = doc["bufferViews"][a["bufferView"]].get("byteStride", width * dtype.itemsize)
        offset, count = a.get("byteOffset", 0), a["count"]
        limit = 6_000_000 if shape == "SCALAR" else 1_000_000
        if (
            stride < width * dtype.itemsize
            or not 1 <= count <= limit
            or offset < 0
            or offset + (count - 1) * stride + width * dtype.itemsize > len(buf)
        ):
            raise ValueError("Invalid glTF accessor stride, offset or count")
        values = np.ndarray((count, width), dtype, buf, offset, (stride, dtype.itemsize))
        if shape == "SCALAR":
            if dtype.kind != "u":
                raise ValueError("Expected unsigned glTF triangle indices")
            return values[:, 0]
        if a.get("normalized"):
            return np.maximum(-1.0, values.astype(float) / np.iinfo(dtype).max)
        return values.astype(float)

    def material(index):
        m = entry(doc["materials"], index) if index is not None else {}
        p = m.get("pbrMetallicRoughness", {})
        recipe = dict(
            name=m.get("name", f"Material {index}"),
            albedo=p.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0]),
            roughness=p.get("roughnessFactor", 1.0),
            metallic=p.get("metallicFactor", 1.0),
            emission=m.get("emissiveFactor", [0.0, 0.0, 0.0]),
            gain=m.get("extensions", {})
            .get("KHR_materials_emissive_strength", {})
            .get("emissiveStrength", 1.0),
            normal_scale=m.get("normalTexture", {}).get("scale", 1.0),
            ao_strength=m.get("occlusionTexture", {}).get("strength", 1.0),
            alpha=m.get("alphaMode", "OPAQUE"),
            cutoff=m.get("alphaCutoff", 0.5),
            two_sided=m.get("doubleSided", False),
        )
        extras = m.get("extras", {})
        extras = extras if isinstance(extras, dict) else {}
        multiplier = extras.get("schwartzBaseProduct", {})
        if multiplier:
            recipe["mask_channel"] = multiplier["channel"]
            recipe["mask_srgb"] = multiplier["srgb"]
        if extras.get("schwartzSineHz") == 1:
            recipe["sine"] = True
        coords = []
        for name, info in (
            ("base", p.get("baseColorTexture")),
            ("orm", p.get("metallicRoughnessTexture")),
            ("ao", m.get("occlusionTexture")),
            ("normal", m.get("normalTexture")),
            ("light", m.get("emissiveTexture")),
            ("paint", multiplier.get("multiplierTexture")),
        ):
            if not info:
                continue
            tex = entry(doc["textures"], info["index"])
            image = (
                tex.get("extensions", {})
                .get("EXT_texture_webp", {})
                .get("source", tex.get("source"))
            )
            src = entry(doc["images"], image)
            recipe[name] = uri(src["uri"]) if "uri" in src else view(src["bufferView"])
            x = info.get("extensions", {}).get("KHR_texture_transform", {})
            coords.append(
                (
                    x.get("texCoord", info.get("texCoord", 0)),
                    x.get("scale", [1, 1]),
                    x.get("offset", [0, 0]),
                    x.get("rotation", 0),
                )
            )
            if "sampler" in tex:
                sampler = entry(doc["samplers"], tex["sampler"])
                if any(sampler.get(key, 10497) != 10497 for key in ["wrapS", "wrapT"]):
                    warnings.append("Sampler wrapping converted to repeat.")
        if ("schwartzGlassIOR" in extras and recipe["alpha"] == "BLEND" and not coords
                and not any(recipe["emission"])):
            ior = extras["schwartzGlassIOR"]
            if type(ior) not in (int, float) or not 1 < ior <= 2.5:
                raise ValueError("Invalid glass index of refraction")
            recipe["transmission"] = dict(ior=ior, opacity=recipe["albedo"][3])
            recipe["alpha"] = "OPAQUE"
        if coords:
            if any(c != coords[0] for c in coords[1:]):
                warnings.append("Multiple texture transforms use the first texture's UV mapping.")
            recipe["coords"] = coords[0]
        return recipe

    raw_nodes = doc["nodes"]
    if doc.get("scenes"):
        roots = entry(doc["scenes"], doc.get("scene", 0)).get("nodes", [])
    else:
        child = {i for n in raw_nodes for i in n.get("children", [])}
        roots = [i for i in range(len(raw_nodes)) if i not in child]

    stack = [(i, None, np.eye(4)) for i in reversed(roots)]
    seen = set()
    while stack:
        index, parent, world = stack.pop()
        node = entry(raw_nodes, index)
        if index in seen:
            raise ValueError("Repeated or cyclic glTF node")
        seen.add(index)
        mat = np.eye(4)
        if "matrix" in node:
            mat = np.array(node["matrix"], dtype=float).reshape(4, 4).T
        else:
            rot = Rotation.from_quat(node.get("rotation", [0, 0, 0, 1])).as_matrix()
            mat[:3, :3] = rot @ np.diag(node.get("scale", [1, 1, 1]))
            mat[:3, 3] = node.get("translation", [0, 0, 0])
        if not np.all(np.isfinite(mat)) or not np.allclose(mat[3], [0, 0, 0, 1]):
            raise ValueError("Expected a finite affine transform")
        world = world @ mat
        idx = len(nodes)
        name = node.get("name", f"Node {index}")
        nodes.append(dict(name=name, parent=parent, matrix=mat.tolist()))
        stack.extend((c, idx, world) for c in reversed(node.get("children", [])))
        if "mesh" not in node:
            continue
        mesh = entry(doc["meshes"], node["mesh"])
        for j, prim in enumerate(mesh["primitives"]):
            if prim.get("mode", 4) != 4:
                warnings.append(f"Skipped non-triangle primitive in {name}.")
                continue
            if prim.get("targets"):
                warnings.append("Morph targets omitted.")
            attrs = prim["attributes"]
            if "COLOR_0" in attrs:
                warnings.append("Vertex colours omitted. Use a colour texture for painted detail.")
            attr = {
                k: array(attrs[k], shape)
                for k, shape in (
                    ("POSITION", "VEC3"),
                    ("NORMAL", "VEC3"),
                    ("TANGENT", "VEC4"),
                    *((f"TEXCOORD_{i}", "VEC2") for i in range(8)),
                )
                if k in attrs
            }
            ix = (
                array(prim["indices"], "SCALAR")
                if "indices" in prim
                else np.arange(len(attr["POSITION"]))
            ).reshape(-1, 3)
            key = prim.get("material")
            yield idx, f"{name}/{mesh.get('name', 'mesh')}.{j}", world, attr, ix, key, material(key)


def _records(path):
    for line in path.read_text(encoding="utf-8-sig", errors="replace").splitlines():
        terms = line.partition("#")[0].split()
        if len(terms) >= 2:
            yield terms[0], terms[1:]


def _mtl(path, root, materials, warnings):
    maps = {
        "map_kd": "base",
        "map_d": "opacity",
        "norm": "normal",
        "map_kn": "normal",
        "map_pm": "metal",
        "map_pr": "rough",
        "map_ao": "ao",
        "map_ke": "light",
        "map_bump": "bump",
        "bump": "bump",
    }
    m = None
    for key, args in _records(path):
        field = key.lower()
        if field == "newmtl":
            name = " ".join(args)
            m = materials[name] = dict(name=name)
        elif m is None:
            continue
        elif field in maps:
            if args[0].startswith("-"):
                warnings.append(f"Texture options on {key} ignored.")
                args = args[-1:]
            p = local_file(root, str((path.parent / " ".join(args).strip('"')).resolve()))
            m[maps[field]] = p
            if field == "map_d":
                m["alpha"] = "MASK"
            if field == "map_pm":
                m.setdefault("metallic", 1.0)
            if field == "map_pr":
                m.setdefault("roughness", 1.0)
            if field == "map_ke":
                m.setdefault("emission", [1.0, 1.0, 1.0])
        elif field in ("kd", "ke"):
            m["albedo" if field == "kd" else "emission"] = list(map(float, args[:3]))
        elif field in ("pr", "pm"):
            m["roughness" if field == "pr" else "metallic"] = float(args[0])
        elif field == "ns":
            m.setdefault("roughness", (2.0 / (2.0 + max(0.0, float(args[0])))) ** 0.25)
        elif field in ("d", "tr"):
            m["opacity_factor"] = float(args[-1]) if field == "d" else 1 - float(args[-1])
            if m["opacity_factor"] < 1:
                m["alpha"] = "BLEND"


def obj(path, nodes, warnings):
    """Read OBJ's independent position, UV and normal index streams."""
    p, t, n, groups, materials = [], [], [], {}, {}
    name, material = path.stem, None
    for key, args in _records(path):
        if key == "v":
            p.append(tuple(map(float, args[:3])))
            if len(args) > 4 and "OBJ vertex colours omitted." not in warnings:
                warnings.append("OBJ vertex colours omitted.")
        elif key == "vt":
            t.append([float(args[0]), 1.0 - float(args[1])])
        elif key == "vn":
            n.append(tuple(map(float, args[:3])))
        elif key == "mtllib":
            _mtl(
                local_file(path.parent, " ".join(args).strip('"')), path.parent, materials, warnings
            )
        elif key in ("o", "g"):
            name = " ".join(args)
        elif key == "usemtl":
            material = " ".join(args)
        elif key == "f":
            if len(args) < 3:
                raise ValueError("OBJ face requires at least three corners")
            lookup, faces = groups.setdefault((name, material), ({}, []))
            poly = []
            for token in args:
                values = []
                for i, count in zip(token.split("/") + ["", ""], (len(p), len(t), len(n))):
                    if i:
                        v = int(i)
                        v = count + v if v < 0 else v - 1
                        if v < 0 or v >= count:
                            raise ValueError("OBJ index outside input array")
                        values.append(v)
                    else:
                        values.append(None)
                if values[0] is None:
                    raise ValueError("Missing position index")
                poly.append(lookup.setdefault(tuple(values), len(lookup)))
            faces.extend((poly[0], poly[i], poly[i + 1]) for i in range(1, len(poly) - 1))
    ids = {}
    for (name, key), (unique, faces) in groups.items():
        if name not in ids:
            ids[name] = len(nodes)
            nodes.append(dict(name=name, parent=None, matrix=np.eye(4).tolist()))
        attr = {}
        for indices, values, field in zip(
            zip(*unique), (p, t, n), ("POSITION", "TEXCOORD_0", "NORMAL")
        ):
            if None not in indices:
                attr[field] = np.asarray([values[i] for i in indices], dtype=float)
        if key is not None and key not in materials:
            warnings.append(f"Missing OBJ material {key}, using default.")
        yield (
            ids[name],
            name,
            np.eye(4),
            attr,
            np.asarray(faces),
            key,
            materials.get(key, dict(name=key or "Default")),
        )
