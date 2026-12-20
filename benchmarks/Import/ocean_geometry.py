"""Verify the OceanResearch boat and Landscape against a separate, untampered UE LOD0 readback."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

import numpy as np


HERE = Path(__file__).resolve().parent
MAP = "/Game/Maps/L_Dev_Ocean"
MAP_DIGEST = "76da4ef4ac11fa59d76637f39cf91264dec0c5e65fb349f3070503bc8acc44fd"
HULL_DIGEST = "c5cbbe550101d705686e64d548f11beaf798c88e6cd87c375495e5a387323d68"
R16_DIGEST = "f394b7e9ab9d4ee3f4c1b48a89c5a0e8893bb01cbaf2385653aa632e0ef9ffb0"
AXIS = [0, 2, 1]


def require(valid, message):
    if not valid:
        raise ValueError(message)


def sha(path):
    return sha256(path.read_bytes()).hexdigest()


def read(path):
    return json.loads(path.read_text())


def glb(path):
    """Read the specific identity-node triangle GLBs used here, independently of the cooker."""
    blob = path.read_bytes()
    magic, version, length, size, kind = struct.unpack_from("<4sIII4s", blob)
    require((magic, version, length, kind) == (b"glTF", 2, len(blob), b"JSON"), "Invalid GLB header")
    doc = json.loads(blob[20:20+size])
    length, kind = struct.unpack_from("<I4s", blob, 20+size)
    require(kind == b"BIN\0" and length+size+28 == len(blob), "Invalid GLB body")
    node, = doc["nodes"]
    require(node["mesh"] == 0 and not {"matrix", "scale", "rotation", "translation"} & node.keys(),
            "Expected one untransformed mesh")
    mesh, = doc["meshes"]
    start = 28+size

    def stream(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        dtype = np.dtype({5121:"u1", 5123:"<u2", 5125:"<u4", 5126:"<f4"}[a["componentType"]])
        n = {"SCALAR":1, "VEC2":2, "VEC3":3, "VEC4":4}[a["type"]]
        width = n*dtype.itemsize
        stride = view.get("byteStride", width)
        offset, local = view.get("byteOffset", 0), a.get("byteOffset", 0)
        end = local + (a["count"]-1)*stride + width
        require(a["count"] > 0 and stride >= width and min(offset, local) >= 0 and
                end <= view["byteLength"] and offset+end <= length and
                not view.get("buffer", 0) and "sparse" not in a and not a.get("normalized"),
                "Invalid GLB accessor")
        return np.ndarray((a["count"], n), dtype, blob, start+offset+local, (stride, dtype.itemsize))

    result = {}
    for p in mesh["primitives"]:
        material = p["material"]
        require(material not in result and p.get("mode", 4) == 4, "Expected one primitive per slot")
        result[material] = {k: stream(i) for k, i in p["attributes"].items()}
        result[material]["indices"] = stream(p["indices"]).reshape(-1, 3)
    return result


def close(a, b, tol, label):
    a, b = np.asarray(a), np.asarray(b)
    require(a.shape == b.shape, f"{label} shape mismatch")
    error = float(np.max(np.abs(a.astype(np.float64)-b)))
    require(error <= tol, f"{label} maximum absolute error {error:.9g} exceeds {tol:.9g}")
    return error


def exact(a, b, label):
    require(np.array_equal(a, b), f"{label} mismatch")


def unit(x):
    length = np.linalg.norm(x, axis=-1, keepdims=True)
    require(np.all(length > 1e-10), "Degenerate vector")
    return x/length


def source_world(points_cm, placement):
    """UE local to world, applied directly with the authored quaternion. Return metres Y-up."""
    q = np.asarray(placement["q"], dtype=float)
    require(abs(q @ q - 1) < 1e-6, "Invalid source quaternion")
    v = np.asarray(points_cm)*placement["s"]
    w = v + 2*np.cross(q[:3], np.cross(q[:3], v) + q[3]*v) + placement["p"]
    return w[..., AXIS]*.01


def orientation(actor):
    """Rotation stored in the Schwartz project, Z then X then Y, in degrees."""
    x, y, z = np.deg2rad(actor.get("rotation", [0]*3))
    sx, sy, sz = np.sin([x, y, z])
    cx, cy, cz = np.cos([x, y, z])
    return np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]) @ \
        np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]]) @ \
        np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])


def world(points, actor):
    """World position for a local mesh with any X mirror already baked into its vertices."""
    return (np.asarray(points)*actor.get("scale", [1]*3)) @ orientation(actor).T + actor["at"]


def decode_tangent(vertices):
    """Independent decoding of the signed shader angle about each unit normal."""
    n = vertices[:, 3:6].astype(np.float64)
    axis = np.eye(3)[np.where(np.abs(n[:, 2]) < .95, 2, 1)]
    u = unit(np.cross(axis, n))
    angle = np.abs(vertices[:, 10:11].astype(np.float64))-4
    return np.cos(angle)*u+np.sin(angle)*np.cross(n, u)


def source_bounds(positions_cm):
    lo, hi = positions_cm.min(axis=0), positions_cm.max(axis=0)
    return np.stack(((lo+hi)*.5, (hi-lo)*.5))


def triangles(indices, count):
    require(indices.ndim == 2 and indices.shape[1] == 3 and indices.dtype.kind in "ui" and
            indices.min() >= 0 and indices.max() < count, "Invalid index buffer")


def geometry(project, folder, export, original):
    """Locate a named input by source path and validate the content-addressed cooked link."""
    key = original["mesh"].split(".")[0] if original["kind"] == "hull" else original["path"]
    row, = [a for a in export["actors"] if a.get("mesh") == key]
    entry = export["meshes"][key]
    name, = [name for name, a in project["assets"].items() if a.get("unreal") == key]
    actor, = [a for a in project["actors"] if a["asset"] == name]
    dest = folder/"assets"/name
    asset = read(dest/"asset.json")
    return row, entry, actor, dest, asset


def cooked_mesh(dest, asset, slot):
    rec, = [part for part in asset["meshes"] if part["material"] == slot]
    with np.load(dest/rec["file"], allow_pickle=False) as arrays:
        v, ix = arrays["v"], arrays["ix"]
    require(v.shape == (rec["vertices"], 12) and len(ix) == rec["triangles"] and
            np.isfinite(v).all() and (v[:, 11] == slot+32).all(), "Bad resident vertex layout")
    triangles(ix, len(v))
    return v, ix


def merged_indices(rows):
    counts = [len(row["positions"]) for row in rows]
    indices = [np.asarray(row["indices"], dtype=np.int64).reshape(-1, 3) for row in rows]
    starts = np.cumsum([0]+counts[:-1])
    for tri, n in zip(indices, counts, strict=True):
        triangles(tri, n)
    return np.concatenate([t+base for t, base in zip(indices, starts, strict=True)])


def hull(reference, original, path, source_row, entry, actor, dest, asset):
    sections = read(reference/"sections.json")
    native, repaired = glb(reference/"native.glb"), glb(path)
    require([s["slot"] for s in sections] == [0, 1, 0, 2, 0] and
            native.keys() == repaired.keys() == {0, 1, 2}, "Boat material sections changed")
    exact(original["slots"], entry["slots"], "Boat source slots")
    exact(original["slots"], asset["material_names"], "Boat resident slots")
    for field in ("p", "q", "s"):
        exact(original["placement"][field], source_row[field], "Hull placement")
    report = []
    geo = []
    for slot, name in enumerate(original["slots"]):
        ids = [i for i, s in enumerate(sections) if s["slot"] == slot]
        rows = [sections[i] for i in ids]
        ix = merged_indices(rows)
        raw, data = native[slot], repaired[slot]
        v, faces = cooked_mesh(dest, asset, slot)
        exact(data["indices"], ix, "Repaired source indices")
        exact(faces, ix, "Cooked source indices")
        require(raw.keys() == data.keys() and all(f"TEXCOORD_{i}" in raw for i in range(4)),
                "Lost source attributes")
        for key in raw.keys()-{"indices"}:
            exact(raw[key], data[key], "Original "+key)
        p = np.vstack([s["positions"] for s in rows])
        n = unit(np.vstack([s["normals"] for s in rows]))
        uv = np.vstack([s["uv"] for s in rows])
        source_t = np.vstack([s["tangents"] for s in rows])
        tangent = unit(source_t[:, :3])
        geo.append(p)
        peak = close(data["POSITION"], p[:, AXIS]*.01, 1e-6, "Position")
        exact(v[:, :3], data["POSITION"], "Cooked position")
        close(data["NORMAL"], n[:, AXIS], 2e-6, "Normal")
        close(v[:, 3:6], n[:, AXIS], 2e-6, "Cooked normal")
        close(data["TANGENT"][:, :3], tangent[:, AXIS], 2e-6, "Tangent")
        exact(uv, data["TEXCOORD_0"], "Section UV0")
        exact(v[:, 6:8], uv, "Resident UV0")
        exact(v[:, 8:10], data["TEXCOORD_1"], "Resident UV1")
        sign = raw["TANGENT"][:, 3]
        require(np.all(np.abs(sign) == 1), "Invalid tangent sign")
        exact(np.sign(v[:, 10]), sign, "Resident sign")
        # UE's glTF exporter retains W on the axis swap. Mapping the UE bitangent to
        # Schwartz is equivalent to inverting the texture's green channel once.
        authored_b = unit(np.cross(n, tangent)) * sign[:, None]
        cooked_b = unit(np.cross(v[:, 3:6], decode_tangent(v))) * np.sign(v[:, 10:11])
        frame_err = close(-cooked_b, authored_b[:, AXIS], 2e-6, "Effective bitangent")
        pose_err = close(world(v[:, :3], actor), source_world(p, original["placement"]), 2e-6,
                         "Hull world position")
        a, b, c = v[ix, :3].transpose(1, 0, 2)
        area = np.cross(b-a, c-a)
        require(np.all(np.linalg.norm(area, axis=1)>0), "Degenerate source triangle")
        opposed = np.sum(area*v[ix, 3:6].mean(axis=1), axis=1) < 0
        split = len(np.unique(np.column_stack((p, uv)), axis=0))-len(np.unique(p, axis=0))
        report.append(dict(slot=slot, name=name, sections=ids, vertices=len(p), indices=ix.size,
                           nativeMismatches=int((raw["indices"] != ix).sum()),
                           nativeOutOfRange=int((raw["indices"] >= len(p)).sum()),
                           repairedMismatches=0, cookedMismatches=0, uv0Splits=split,
                           trianglesOpposingMeanNormal=int(opposed.sum()),
                           negativeSigns=int((sign < 0).sum()),
                           proceduralFlagDifferences=int((source_t[:, 3] != sign).sum()),
                           peakPositionM=peak, peakWorldM=pose_err, peakBitangentError=frame_err))
    points = np.vstack(geo)
    bounds = source_bounds(points)
    close(bounds, original["bounds"], 1e-4, "Source hull bounds")
    close(bounds, entry["bounds"], 1e-4, "Export hull bounds")
    source_local = points[:, AXIS]*.01
    close(asset["bounds"], [source_local.min(axis=0), source_local.max(axis=0)], 2e-6, "Cooked bounds")
    count = sum(s["indices"] for s in report)
    require(count == 9312 and len(points) == 4360, "Boat LOD0 changed")
    return dict(indices=count, vertices=len(points), primitives=report, collision=original["collision"],
                slotOrder=[s["slot"] for s in sections], boundsCm=bounds.tolist(), pivotM=actor["at"],
                glbUV=[0, 1, 2, 3], residentUV=[0, 1])


def topology(points, ix, size):
    """Check a single, consistently wound indexed terrain disk in integer grid coordinates."""
    triangles(ix, len(points))
    width, height = size
    require(len(np.unique(points, axis=0)) == len(points), "Duplicate terrain vertex")
    require(len(np.unique(ix)) == len(points), "Unreferenced terrain vertex")
    require(np.all(points >= 0) and np.all(points < [width, height]), "Outside terrain bounds")
    a, b, c = points[ix].transpose(1, 0, 2)
    u, v = b-a, c-a
    area = u[:, 1]*v[:, 0] - u[:, 0]*v[:, 1]
    require(np.all(area > 0) and area.sum() == 2*(width-1)*(height-1), "Winding or area mismatch")
    edges = np.vstack((ix[:, [0, 1]], ix[:, [1, 2]], ix[:, [2, 0]])).astype(np.int64)
    keys, group, counts = np.unique(np.sort(edges, axis=1), return_inverse=True, axis=0, return_counts=True)
    require(np.all(counts <= 2), "Non-manifold terrain edge")
    balance = np.bincount(group.ravel(), weights=np.sign(edges[:, 1]-edges[:, 0]))
    require((balance[counts == 2] == 0).all(), "Mismatched shared edge orientation")
    boundary = points[keys[counts == 1]]
    end = np.array([width-1, height-1])
    on_side = np.all(boundary == 0, axis=1) | np.all(boundary == end, axis=1)
    perimeter = np.abs(boundary[:, 0]-boundary[:, 1]).sum()
    require(on_side.any(axis=1).all() and perimeter == 2*end.sum(), "Internal seam or open border")
    require(len(points)-len(keys)+len(ix) == 1, "Disconnected terrain")
    return dict(boundaryEdges=len(boundary), sharedEdges=int((counts == 2).sum()),
                projectedCells=int(area.sum()//2))


def raster(points, y_m, ix, raw, unit_m):
    """Intersect every triangle with integer rows, then evaluate its plane at every grid sample."""
    depth, width = raw.shape
    corners = points[ix]
    x, z = corners[..., 0], corners[..., 1]
    top, bottom = z.min(axis=1), z.max(axis=1)
    lengths = bottom-top+1
    require(lengths.sum() < 4_000_000, "Excessive number of triangle rows")
    face = np.repeat(np.arange(len(ix)), lengths)
    row = np.arange(len(face)) + (top+lengths-np.cumsum(lengths))[face]
    lo = np.full(len(face), np.inf)
    hi = np.full(len(face), -np.inf)
    for i, j in ((0, 1), (1, 2), (2, 0)):
        ax, az, bx, bz = x[face, i], z[face, i], x[face, j], z[face, j]
        use = (row >= np.minimum(az, bz)) & (row <= np.maximum(az, bz))
        px = ax + (bx-ax)*(row-az) / np.where(az == bz, 1, bz-az)
        lo = np.minimum(lo, np.where(use, np.where(az == bz, np.minimum(ax, bx), px), np.inf))
        hi = np.maximum(hi, np.where(use, np.where(az == bz, np.maximum(ax, bx), px), -np.inf))
    require(np.isfinite(lo).all() and np.isfinite(hi).all(), "Missing row intersection")
    first = np.ceil(lo-1e-8).astype(int)
    spans = np.floor(hi+1e-8).astype(int)-first+1
    require(spans.min() >= 0 and spans.sum() < 8*raw.size, "Invalid grid coverage")
    a, b, c = corners.transpose(1, 0, 2)
    u, v = b-a, c-a
    y0, y1, y2 = y_m[ix].T
    det = u[:, 0]*v[:, 1]-u[:, 1]*v[:, 0]
    slope_x = ((y1-y0)*v[:, 1]-(y2-y0)*u[:, 1])/det
    slope_z = (u[:, 0]*(y2-y0)-v[:, 0]*(y1-y0))/det
    cover = np.zeros_like(raw, dtype=bool)
    peak = 0.
    # Limit fan expansion memory even if a triangle spans the entire map.
    for left in range(0, len(spans), 256):
        sl = slice(left, left+256)
        lengths = spans[sl]
        sample = np.repeat(np.arange(left, left+len(lengths)), lengths)
        f, rz = face[sample], row[sample]
        rx = np.arange(len(f)) + np.repeat(first[sl]+lengths-np.cumsum(lengths), lengths)
        y = y0[f]+(rx-a[f, 0])*slope_x[f]+(rz-a[f, 1])*slope_z[f]
        expected = raw[rz, rx]
        exact(np.rint(y/unit_m+32768), expected, "Rasterized R16 heights")
        peak = max(peak, float(np.max(np.abs(y-(expected.astype(float)-32768)*unit_m), initial=0)))
        cover[rz, rx] = True
    require(cover.all(), "Terrain contains uncovered samples")
    return dict(samples=int(cover.sum()), repeatedSamples=int(spans.sum()-cover.sum()),
                mismatches=0, peakErrorM=peak, quantumM=unit_m)


def grounding(root, bed, grid, extra):
    """Run the actual height sampler in tools/agent/ocean.js with rendering and physics disabled."""
    message = json.dumps(dict(bed=bed, grid=grid, extra=extra), allow_nan=False).encode()
    binary = subprocess.check_output(["node", "--max-old-space-size=64", str(HERE/"sample_ground.mjs"),
                                      str(root/"tools/agent/ocean.js")], input=message)
    samples = np.frombuffer(binary, dtype="<f4")
    require(samples.size == grid["width"]*grid["depth"]+len(extra), "Incomplete collision samples")
    return samples


def terrain(root, reference, original, path, source_row, entry, actor, dest, asset, legacy):
    from tools.agent.ocean_scene import heightfield
    from tools.agent.unreal_landscape import write_landscape

    size = original["resolution"]
    require(size == [1009, 1009] and sha(reference/"landscape.r16") == R16_DIGEST,
            "Unexpected original Landscape")
    width, depth = size
    raw = np.fromfile(reference/"landscape.r16", "<u2").reshape(depth, width)
    placement = original["placement"]
    step = np.asarray(placement["s"])
    dx, dz, unit_m = step * [.01, .01, .01/128]
    exact(source_row["settings"]["resolution"], size, "Landscape resolution")
    exact(source_row["settings"]["step_cm"], step, "Landscape sample spacing")
    exact(source_row["p"], placement["p"], "Landscape origin")
    exact(source_row["q"], placement["q"], "Landscape orientation")
    exact(source_row["s"], [1, 1, 1], "Baked Landscape actor scale")
    origins = set()
    for comp in original["components"]:
        x0, z0 = comp["base"]
        origins.add((x0, z0))
        c = comp["placement"]
        exact(c["s"], step, "Component scale")
        exact(c["q"], placement["q"], "Component rotation")
        close(np.array(c["p"])[AXIS]*.01, source_world([x0, z0, 0], placement), 1e-6,
              "Component seam position")
    require(len(original["components"]) == 64 and
            origins == {(x, z) for x in range(0, width-1, 126) for z in range(0, depth-1, 126)},
            "Incomplete component grid")

    data = glb(path)[0]
    v, ix = cooked_mesh(dest, asset, 0)
    exact(data["indices"], ix, "Terrain indices")
    exact(data["POSITION"], v[:, :3], "Terrain stored positions")
    exact(data["TEXCOORD_0"], v[:, 6:8], "Terrain stored UVs")
    points = np.rint(v[:, [0, 2]]/[dx, dz]).astype(np.int64)
    graph = topology(points, ix, size)
    x, z = points.T
    units = raw[z, x].astype(float)-32768
    expected = np.column_stack((x*dx, units*unit_m, z*dz))
    close(v[:, :3], expected, 2e-6, "Terrain coordinates")
    close(v[:, 6:8], points/[width-1, depth-1], 1e-7, "Terrain UV orientation")
    p = world(v[:, :3], actor)
    peak = close(p, source_world(np.column_stack((x, z, units/128)), placement), 2e-6,
                 "Terrain world positions")
    lo, hi = [expected.min(axis=0), expected.max(axis=0)]
    close(asset["bounds"], [lo, hi], 2e-6, "Terrain cooked bounds")
    expected_bounds = source_bounds(expected[:, AXIS]*100)
    stale = not np.allclose(entry["bounds"], expected_bounds, atol=1e-5, rtol=0)
    if stale:
        require(legacy, "Incorrect source Landscape bounds. Use --legacy-bounds only for older exports")
        close(entry["bounds"], expected_bounds[:, AXIS], 1e-5, "Unrecognized legacy bounds")

    y_field = (raw.astype(float)-32768)*unit_m
    grad_z, grad_x = np.gradient(y_field, dz, dx)
    expected_n = unit(np.column_stack((-grad_x[z, x], np.ones(len(x)), -grad_z[z, x])))
    close(data["NORMAL"], expected_n, 1e-6, "Landscape normals")
    close(v[:, 3:6], expected_n, 1e-6, "Landscape resident normals")
    scan = raster(points, v[:, 1].astype(float), ix, raw, unit_m)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)/"repeat.glb"
        replay = write_landscape(out, width, depth, raw.ravel().tolist(), step.tolist())
        close(replay["bounds"], expected_bounds, 1e-5, "Current writer Landscape bounds")
        require(sha(out) == sha(path), "Current Landscape geometry differs from export")

    pose = [0, 0, 0, *actor["at"], *actor["rotation"], *actor["scale"]]
    bed = heightfield(v, pose)
    grid = dict(x=pose[3], z=pose[5], dx=dx, dz=dz, width=width, depth=depth)
    centres = p[ix].mean(axis=1)
    hits = grounding(root, bed, grid, centres[:, [0, 2]].tolist())
    exact(hits[:raw.size].reshape(raw.shape), y_field+pose[4], "Seabed collision lattice")
    tri_error = close(hits[raw.size:], centres[:, 1], 1e-6, "Seabed triangle centroids")
    return dict(**scan, **graph, cellsPerComponent=[126, 126], components=len(origins),
                vertices=len(v), triangles=len(ix), nonBaseSamples=int(np.count_nonzero(raw != raw[0, 0])),
                peakWorldM=peak, worldBoundsM=[p.min(axis=0).tolist(), p.max(axis=0).tolist()],
                expectedSourceBoundsCm=expected_bounds.tolist(), legacyBoundsDetected=stale,
                writerBoundsMatch=True, writerGLBByteIdentical=True, collisionSamples=raw.size,
                collisionPatch=[bed["width"], bed["depth"]], collisionCentroids=len(centres),
                peakCentroidErrorM=tri_error)


def scworld(path):
    """Read v1 runtime bytes directly to catch loss between the cooker and the stage."""
    blob = path.read_bytes()
    header = struct.Struct("<8s3I40f6f")
    magic, count, reserved, meshes = header.unpack_from(blob)[:4]
    require(magic == b"SCWORLD\x01" and reserved == 0 and 0 < count <= 4096 and 0 < meshes <= 256,
            "Unexpected SCWORLD v1 header")
    rows = np.frombuffer(blob, "<f4", count*32, header.size).reshape(count, 32)
    require(np.isfinite(rows).all(), "Bad runtime actor")
    cursor = header.size+rows.nbytes
    models = {}
    for model in range(100, 100+meshes):
        nv, ni = struct.unpack_from("<II", blob, cursor)
        cursor += 8
        require(nv >= 3 and ni >= 3 and ni % 3 == 0, "Invalid runtime counts")
        v = np.frombuffer(blob, "<f4", nv*12, cursor).reshape(nv, 12)
        cursor += v.nbytes
        ix = np.frombuffer(blob, "<u4", ni, cursor).reshape(-1, 3)
        cursor += ix.nbytes
        require(np.isfinite(v).all(), "Bad runtime vertex")
        triangles(ix, len(v))
        models[model] = (v, ix)
    require(cursor == len(blob), "Unexpected runtime bytes")
    return rows, models


def stage(project_dir, project, scene, raw, reference):
    """Check the actual packager's stage, including its deliberate shoreline UV change."""
    from tools.agent.packager import cook
    from tools.agent.ocean_scene import heightfield

    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        cook(project_dir, project, folder)
        path = folder/"stage.scw"
        saved = read(folder/"scene.json")
        rows, models = scworld(path)
        result = dict(sha256=sha(path), bytes=path.stat().st_size, actors=len(rows), meshes=len(models))

    sections = read(reference/"sections.json")
    for kind, role, count in (("hull", "hull", 3), ("terrain", "bed", 1)):
        _, _, actor, dest, asset = geometry(project, project_dir, scene, raw[kind])
        role_actor, = [a for a in saved["actors"] if a["name"] == saved["oceanActors"][role]]
        require(role_actor["name"] == actor["name"] and role_actor["asset"] == actor["asset"]
                and role_actor["count"] == count, "Bad runtime actor links")
        peak, total, slots, points = 0., 0, [], []
        for slot in range(count):
            index = role_actor["first"]+slot
            row = rows[index]
            require(row[0] == index+1 and row[2] == 0, "Incorrect actor ID or hidden geometry")
            pose = dict(at=row[3:6].astype(float), rotation=row[6:9].astype(float), scale=row[9:12])
            v, ix = models[row[1]]
            source, faces = cooked_mesh(dest, asset, slot)
            exact(ix, faces, "Runtime indices")
            exact(v[:, :6], source[:, :6], "Runtime positions or normals")
            exact(v[:, 8:11], source[:, 8:11], "Runtime UV1 or tangent frame")
            slot_id, = np.unique(v[:, 11])
            slots.append(int(slot_id)-32)
            p = world(v[:, :3], pose)
            if role == "hull":
                exact(v[:, 6:8], source[:, 6:8], "Runtime UV0")
                local = np.vstack([s["positions"] for s in sections if s["slot"] == slot])
                expected = source_world(local, raw[kind]["placement"])
            else:
                expected = world(source[:, :3], actor)
                bed = saved["seabed"]
                require(heightfield(source, row.astype(float).tolist()) == bed, "Incorrect packaged seabed")
                mid = np.array([bed["x"]+(bed["width"]-1)*bed["dx"]*.5,
                                bed["z"]+(bed["depth"]-1)*bed["dz"]*.5])
                close(v[:, 6:8], (p[:, [0, 2]]-mid)/64+.5, 1e-6, "Shoreline UV0")
                result["shorelineSpanM"] = 64
            peak = max(peak, close(p, expected, 3e-6, "Runtime world positions"))
            total += ix.size
            points.extend(p)
        close(role_actor["bounds"], [np.min(points, axis=0), np.max(points, axis=0)], 3e-6, "Runtime bounds")
        exact(slots, [0, 1, 2] if role == "hull" else [4], "Runtime material slots")
        result[role] = dict(vertices=len(points), indices=total, peakWorldM=peak, materialSlots=slots)
    return result


def audit(reference, export_dir, project_dir, root, legacy=False, skip_stage=False):
    sys.path.insert(0, str(root))
    try:
        captured = read(reference/"scene.json")
        package = read(reference/"source.json")
        require(package.get("Maps/L_Dev_Ocean.umap") == MAP_DIGEST and
                package.get("Meshes/boat_fishing/StaticMeshes/SM_Boat.uasset") == HULL_DIGEST,
                "Unexpected source revision")
        raw = {a["kind"]: a for a in captured["actors"]}
        scene = read(export_dir/"scene.json")
        project = read(project_dir/"schwartz.json")
        require(scene["source"]["map"] == captured["source"]["map"] == project["unreal"]["level"] == MAP,
                "Unexpected map")
        require(scene["source"]["engine"] == captured["source"]["engine"], "UE builds differ")
        report = dict(schema=1, source=captured["source"], packages=package,
                      rawDigests={name: sha(reference/name) for name in
                                  ("scene.json", "sections.json", "native.glb", "landscape.r16")})
        for kind in ("hull", "terrain"):
            args = geometry(project, project_dir, scene, raw[kind])
            path = export_dir/args[1]["file"]
            digest = sha(path)
            require(digest == project["assets"][args[2]["asset"]]["sha256"], "Export digest mismatch")
            if kind == "hull":
                measured = hull(reference, raw[kind], path, *args)
            else:
                measured = terrain(root, reference, raw[kind], path, *args, legacy)
            report[kind] = dict(glbSha256=digest, **measured)
        report['stage'] = None if skip_stage else stage(project_dir, project, scene, raw, reference)
        return report
    finally:
        sys.path.pop(0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="Independent editor capture directory")
    parser.add_argument("export", type=Path, help="Toolkit scene.json and glb/ directory")
    parser.add_argument("project", type=Path, help="Cooked schwartz.json and assets/ directory")
    parser.add_argument("--root", type=Path, default=HERE.parents[1], help="Trusted Schwartz repository")
    parser.add_argument("--legacy-bounds", action="store_true", help="Identify the old Y-up scene metadata")
    parser.add_argument("--skip-stage", action="store_true", help="For archived cooks missing texture files")
    args = parser.parse_args()
    result = audit(args.reference, args.export, args.project, args.root.resolve(),
                   args.legacy_bounds, args.skip_stage)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
