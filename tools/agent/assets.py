"""Static geometry, physically-based material conversion and standalone mesh LODs."""

import os
from pathlib import Path
import shutil
import struct
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import numpy as np

from tools.surface_cook import normalize, vertices
from .asset_convert import gltf, local_file, obj
from .asset_maps import check_size, generate_material, pack_material, read_pixels, write_layer
from .project import read, write

__all__ = ["import_asset", "optimise_asset", "generate_material"]


def _blender(source, target, blender):
    executable = shutil.which(blender or os.getenv("BLENDER_BIN") or "blender")
    if not executable:
        raise ValueError(
            f"{source.suffix} conversion requires Blender 4.5+. Set BLENDER_BIN or export a GLB."
        )
    # Pass paths as arguments after --. Do not execute scripts in a .blend file.
    cmd = [
        str(Path(executable).absolute()),
        "--background",
        "--factory-startup",
        "--disable-autoexec",
        "--offline-mode",
        "--python-exit-code",
        "1",
        "--python",
        str(Path(__file__).with_name("asset_blender.py")),
        "--",
        str(source),
        str(target),
    ]
    env = {k: v for k, v in os.environ.items() if not k.startswith(("BLENDER_", "PYTHON"))}
    env["BLENDER_USER_RESOURCES"] = str(target.parent / "config")
    try:
        job = subprocess.run(
            cmd,
            cwd=target.parent,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=300,
            env=env,
        )
    except subprocess.TimeoutExpired as exc:
        raise ValueError("Blender conversion exceeded five minutes") from exc
    if job.returncode or not target.is_file():
        raise ValueError(
            f"Blender conversion failed. {job.stdout[-1500:].decode(errors='replace')}"
        )


def _accumulate(values, ix, count):
    total = np.zeros((count, 3))
    for k in range(3):
        np.add.at(total, ix[:, k], values)
    return total


def _orthogonal(normals):
    return normalize(np.cross(np.where(abs(normals[:, 2:]) < 0.95, [0, 0, 1], [0, 1, 0]), normals))


def _tangents(pos, norm, uv, ix):
    """Estimate tangents when no authored frames are present."""
    a, b, c = ix.T
    x, y = pos[b] - pos[a], pos[c] - pos[a]
    u, v = uv[b] - uv[a], uv[c] - uv[a]
    det = u[:, 0] * v[:, 1] - u[:, 1] * v[:, 0]
    scale = np.divide(1.0, det, out=np.zeros_like(det), where=abs(det) > 1e-12)[:, None]
    t = _accumulate((x * v[:, 1:] - y * u[:, 1:]) * scale, ix, len(pos))
    bt = _accumulate((y * u[:, :1] - x * v[:, :1]) * scale, ix, len(pos))
    t = t - norm * np.sum(norm * t, axis=1, keepdims=True)
    t = np.where(np.linalg.norm(t, axis=1, keepdims=True) > 1e-10, normalize(t), _orthogonal(norm))
    w = np.where(np.sum(np.cross(norm, t) * bt, axis=1) < 0.0, -1.0, 1.0)
    return np.column_stack((t, w))


def _mesh(attr, ix, transform, slot, material, warnings):
    positions = attr["POSITION"]
    if (
        len(positions) > 1_000_000
        or ix.size > 6_000_000
        or not ix.size
        or ix.min() < 0
        or ix.max() >= len(positions)
        or positions.shape[1] != 3
    ):
        raise ValueError("Invalid vertex/index count or out-of-range mesh index")
    if any(len(v) != len(positions) or not np.isfinite(v).all() for v in attr.values()):
        raise ValueError("Non-finite or inconsistent vertex attributes")
    linear = transform[:3, :3]
    det = np.linalg.det(linear)
    if det == 0:
        raise ValueError("Mesh transform is singular. Remove or fix zero-scale nodes.")
    if det < 0:
        ix = ix[:, ::-1]
    p = positions @ linear.T + transform[:3, 3]
    if "NORMAL" in attr:
        norm = normalize(attr["NORMAL"] @ np.linalg.inv(linear))
    else:
        a, b, c = ix.T
        norm = normalize(_accumulate(np.cross(p[b] - p[a], p[c] - p[a]), ix, len(p)))
    norm = np.where(np.linalg.norm(norm, axis=1, keepdims=True) > 0.5, norm, [0.0, 1.0, 0.0])
    channel, scale, offset, angle = material.get("coords", (0, [1, 1], [0, 0], 0))
    key = f"TEXCOORD_{channel}"
    if key not in attr and any(
        k in material for k in ("coords", "base", "bump", "normal", "opacity")
    ):
        warnings.append(f"Texture uses missing {key}. Falling back to UV0 or a single texel.")
    uv = attr.get(key, attr.get("TEXCOORD_0", np.zeros((len(p), 2))))
    co, si = np.cos(angle), np.sin(angle)
    uv = (uv * scale) @ np.array([[co, si], [-si, co]]) + offset
    if "TANGENT" in attr and channel == 0 and not angle and min(scale) > 0:
        t = attr["TANGENT"]
        tangent = np.column_stack((normalize(t[:, :3] @ linear.T), t[:, 3] * np.sign(det)))
    else:
        tangent = _tangents(p, norm, uv, ix)
    data = {
        "POSITION": p,
        "NORMAL": norm,
        "TANGENT": tangent,
        "TEXCOORD_0": uv,
        "TEXCOORD_1": attr.get("TEXCOORD_1", uv),
    }
    # Unlike normal maps exported by UE, glTF bitangents already use +Y.
    return vertices(data, ix, slot, tangent_sign=1)


class _Writer:
    def __init__(self, dest, info):
        self.dest = dest
        self.info = info
        self.lo, self.hi = np.full(3, np.inf), np.full(3, -np.inf)
        self.info.update(meshes=[], triangles=0, vertices=0)

    def mesh(self, v, ix, name, node, material, extra_uv=None):
        idx = len(self.info["meshes"])
        if idx >= 256:
            raise ValueError("Merge meshes by material before importing more than 256 primitives")
        if not np.isfinite(v).all() or np.max(abs(v[:, :3])) > 1e6:
            raise ValueError(f"Invalid or excessive coordinates in {name}")
        self.lo = np.minimum(self.lo, v[:, :3].min(axis=0))
        self.hi = np.maximum(self.hi, v[:, :3].max(axis=0))
        filename = f"mesh{idx}.npz"
        # Keep spare authoring channels in the editable project only. The game
        # consumes just the material UV pair and the second (lightmap) pair in v.
        extra = {key: values.astype("<f4") for key, values in (extra_uv or {}).items()}
        if any(uv.shape != (len(v), 2) or not np.isfinite(uv).all() for uv in extra.values()):
            raise ValueError(f"Invalid spare UV coordinates in {name}")
        np.savez_compressed(self.dest / filename, v=v.astype("<f4"), ix=ix.astype("<u4"), **extra)
        self.info["meshes"].append(
            dict(
                name=name,
                file=filename,
                node=node,
                material=material,
                triangles=len(ix),
                vertices=len(v),
            )
        )
        self.info["vertices"] += len(v)
        self.info["triangles"] += len(ix)

    def finish(self):
        if not self.info["meshes"]:
            raise ValueError("The asset contains no visible triangle meshes")
        self.info["bounds"] = [self.lo.tolist(), self.hi.tolist()]
        self.info["warnings"] = sorted(set(self.info["warnings"]))
        write(self.dest / "asset.json", self.info)
        return self.info


def import_asset(source: Path, dest: Path, *, size=512, blender=None):
    """Convert a model to Schwartz's resident layout. Use an empty staging directory."""
    check_size(size)
    source = Path(source).resolve(strict=True)
    if not source.is_file():
        raise ValueError("Expected a regular asset file")
    ext = source.suffix.lower()
    if ext not in (".glb", ".gltf", ".obj", ".fbx", ".blend"):
        raise ValueError("Expected GLB, glTF, OBJ, FBX or .blend")
    nodes, warnings, layers, materials, names = [], [], [], [], []
    writer = _Writer(
        dest,
        dict(
            version=1,
            source=source.name,
            texture_size=size,
            nodes=nodes,
            layers=layers,
            materials=materials,
            material_names=names,
            warnings=warnings,
        ),
    )
    slots = {}
    with TemporaryDirectory(prefix="schwartz-import-") as tmp:
        if ext in (".fbx", ".blend"):
            target = Path(tmp) / "converted.glb"
            _blender(source, target, blender)
            source = target
            warnings.append(
                "Blender's visible mesh export uses the current pose and glTF-compatible materials."
            )
        reader = obj if ext == ".obj" else gltf
        try:
            for node, name, transform, attr, ix, key, m in reader(source, nodes, warnings):
                if key not in slots:
                    slots[key] = len(materials)
                    names.append(m["name"])
                    if "transmission" in m:
                        writer.info.setdefault("transmission", {})[str(slots[key])] = m["transmission"]
                    materials.append(pack_material(m, dest, size, layers, warnings))
                slot = slots[key]
                v, ix = _mesh(attr, ix, transform, slot, m, warnings)
                spare = {k: attr[k] for k in (f"TEXCOORD_{i}" for i in range(2, 8)) if k in attr}
                original = attr.get("TEXCOORD_0")
                if original is not None and not np.array_equal(v[:, 6:8], original.astype("<f4")):
                    spare["TEXCOORD_0"] = original
                writer.mesh(v, ix, name, node, slot, spare)
        except (IndexError, KeyError, TypeError, struct.error, np.linalg.LinAlgError) as exc:
            raise ValueError(f"Invalid or unsupported {ext} data: {exc}") from exc
    return writer.finish()


def _decimate(v, ix, ratio, spare=None):
    # Keep open edges (including split UV seams) fixed. Track each edge
    # collapse to preserve the surviving UV islands and hard normals.
    if ratio == 1 or len(ix) < 4:
        return v, ix
    from fast_simplification import simplify

    pos, faces, collapses = simplify(
        v[:, :3].astype(float),
        ix.astype(np.int32),
        target_count=max(1, round(len(ix) * ratio)),
        return_collapses=True,
        preserve_border=True,
    )
    if not len(faces) or len(faces) >= len(ix):
        return v, ix
    roots = np.arange(len(v))
    for kept, removed in collapses[::-1]:
        roots[removed] = roots[kept]
    # The simplifier compacts vertex indices in ascending input order.
    mapped = roots[ix]
    a, b, c = mapped.T
    active = np.unique(mapped[(a != b) & (b != c) & (a != c)])
    if len(active) != len(pos):
        raise ValueError("Unable to transfer UVs after decimation")
    if spare:
        for key in spare:
            spare[key] = spare[key][active]
    out = v[active].copy()
    out[:, :3] = pos
    mat = int(out[0, 11]) - 32
    return vertices(
        {
            "POSITION": pos,
            "NORMAL": out[:, 3:6],
            "TEXCOORD_0": out[:, 6:8],
            "TEXCOORD_1": out[:, 8:10],
            "TANGENT": _tangents(pos, out[:, 3:6], out[:, 6:8], faces),
        },
        faces,
        mat,
        tangent_sign=1,
    )


def optimise_asset(source: Path, dest: Path, *, ratio=0.5, size=256):
    """Create a separately placeable lower-detail asset without altering its parent."""
    check_size(size)
    if not 0 < ratio <= 1:
        raise ValueError("Ratio is the fraction of triangles to keep, in (0, 1]")
    if source.resolve() == dest.resolve():
        raise ValueError("Use a separate destination for the lower-detail asset")
    info = read(local_file(source, "asset.json"))
    size = min(size, info["texture_size"])
    meshes, layers, original = info["meshes"], info["layers"], info["triangles"]
    info.update(
        texture_size=size, layers=[], lod=dict(original_triangles=original, target_ratio=ratio)
    )
    writer = _Writer(dest, info)
    for index, layer in enumerate(layers):
        images = [read_pixels(local_file(source, layer[k]), size) for k in "abc"]
        info["layers"].append(write_layer(dest, index, *images))

    for mesh in meshes:
        filename = local_file(source, mesh["file"])
        with ZipFile(filename) as archive:
            if sum(f.file_size for f in archive.infolist()) > 80 << 20:
                raise ValueError("Saved mesh exceeds the SCWORLD geometry limits")
        with np.load(filename, allow_pickle=False) as data:
            v, ix = data["v"], data["ix"]
            spare = {k: data[k] for k in (f"TEXCOORD_{i}" for i in range(8)) if k in data}
            if any(uv.shape != (len(v), 2) or uv.dtype.kind != "f" for uv in spare.values()):
                raise ValueError("Invalid spare UV coordinates")
        if (
            v.ndim != 2
            or v.shape[1] != 12
            or v.dtype.kind != "f"
            or not np.isfinite(v).all()
            or ix.ndim != 2
            or ix.shape[1] != 3
            or ix.dtype.kind not in "ui"
            or not ix.size
            or ix.min() < 0
            or ix.max() >= len(v)
            or not (v[:, 11] == mesh["material"] + 32).all()
        ):
            raise ValueError(f"Invalid mesh data for {filename.name}")
        v, ix = _decimate(v, ix, ratio, spare)
        writer.mesh(v, ix, mesh["name"], mesh["node"], mesh["material"], spare)

    if info["triangles"] > round(original * ratio):
        info["warnings"].append("Open edges, UV seams or small primitives limited the reduction.")
    info["lod"]["actual_ratio"] = info["triangles"] / max(1, original)
    return writer.finish()
