"""Headless Landscape extraction for the Schwartz Unreal commandlet.

Read one authored layer or saved collision tiles, with all placement and sample
data coming from the loaded project. Only a constant outer band may be
collapsed. Keep this module independent of editor imports for offline tests.
"""

import hashlib
import json
import math
import os
import struct
import sys
import tempfile
from array import array
from pathlib import Path


def _patch(width, height, samples):
    """Keep the nonconstant rectangle and two rows for finite differences."""
    base = samples[0]
    left, top, right, bottom = width, height, -1, -1
    for i, value in enumerate(samples):
        if value != base:
            y, x = divmod(i, width)
            left, top = min(left, x), min(top, y)
            right, bottom = max(right, x), max(bottom, y)
    if right < 0:
        return None
    if left <= 2 or top <= 2 or right >= width - 3 or bottom >= height - 3:
        return 0, 0, width - 1, height - 1
    return left - 2, top - 2, right + 2, bottom + 2


def write_landscape(path, width, height, samples, step_cm):
    """Write a Y-up GLB in metres from the editor's row-major R16 samples."""
    if width < 2 or height < 2 or len(samples) != width * height:
        raise ValueError("Invalid Landscape height dimensions")
    if len(step_cm) != 3 or not all(math.isfinite(x) and x > 0 for x in step_cm):
        raise ValueError("Landscape needs a positive finite scale")
    dx, dz, dy = [v * 0.01 for v in step_cm]
    dy /= 128
    end_x, end_z = width - 1, height - 1
    patch = _patch(width, height, samples)
    pos, norm, uv, index = (array(t) for t in "fffI")

    def altitude(x, z):
        return (samples[z * width + x] - 32768) * dy

    def vertex(x, z):
        n = len(pos) // 3
        pos.extend((x * dx, altitude(x, z), z * dz))
        uv.extend((x / end_x, z / end_z))
        west, east = max(x - 1, 0), min(x + 1, end_x)
        north, south = max(z - 1, 0), min(z + 1, end_z)
        nx = (altitude(west, z) - altitude(east, z)) / ((east - west) * dx)
        nz = (altitude(x, north) - altitude(x, south)) / ((south - north) * dz)
        k = 1 / math.sqrt(1 + nx * nx + nz * nz)
        norm.extend((nx * k, k, nz * k))
        return n

    if patch is None:
        for x, z in ((0, 0), (0, end_z), (end_x, end_z), (end_x, 0)):
            vertex(x, z)
        index.extend((0, 1, 2, 0, 2, 3))
    else:
        x0, z0, x1, z1 = patch
        w, h = x1 - x0 + 1, z1 - z0 + 1
        if w * h + (4 if x0 else 0) > 1_000_000:
            raise ValueError("Landscape exceeds the toolkit's single-mesh vertex limit")
        for z in range(z0, z1 + 1):
            for x in range(x0, x1 + 1):
                i = vertex(x, z)
                if z < z1 and x < x1:
                    index.extend((i, i + w, i + w + 1, i, i + w + 1, i + 1))
        if x0:
            # The four flat trapezoids share every boundary vertex with
            # the full-resolution grid. No T-junctions or hidden skirt.
            outer = [vertex(x, z) for x, z in ((0, 0), (end_x, 0), (end_x, end_z), (0, end_z))]
            edges = (
                range(w),
                range(w - 1, w * h, w),
                range(w * h - 1, w * (h - 1) - 1, -1),
                range(w * (h - 1), -1, -w),
            )
            for i, edge in enumerate(edges):
                for a, b in zip(edge, edge[1:]):
                    index.extend((outer[i], a, b))
                index.extend((outer[i], edge[-1], outer[(i + 1) % 4]))

    views, accessors = [], []
    offset = 0
    buffers = (pos, norm, uv, index)
    for i, values in enumerate(buffers):
        if values.itemsize != 4:
            raise ValueError("Unsupported numeric layout")
        if sys.byteorder != "little":
            values.byteswap()
        size = len(values) * 4
        views.append(dict(buffer=0, byteOffset=offset, byteLength=size))
        accessors.append(
            dict(
                bufferView=i,
                componentType=5125 if i == 3 else 5126,
                count=len(values) // (3, 3, 2, 1)[i],
                type=("VEC3", "VEC3", "VEC2", "SCALAR")[i],
            )
        )
        offset += size
    lo = [0, (min(samples) - 32768) * dy, 0]
    hi = [end_x * dx, (max(samples) - 32768) * dy, end_z * dz]
    accessors[0].update(min=lo, max=hi)
    doc = dict(
        asset=dict(version="2.0"),
        scene=0,
        scenes=[dict(nodes=[0])],
        nodes=[dict(mesh=0, name="Landscape")],
        meshes=[
            dict(
                primitives=[
                    dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3, material=0)
                ]
            )
        ],
        materials=[
            dict(
                name="Untextured Landscape",
                pbrMetallicRoughness=dict(
                    metallicFactor=0, roughnessFactor=1, baseColorFactor=[0.42, 0.42, 0.42, 1]
                ),
            )
        ],
        buffers=[dict(byteLength=offset)],
        bufferViews=views,
        accessors=accessors,
    )
    text = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    text += b" " * (-len(text) % 4)
    with path.open("wb") as stream:
        stream.write(
            struct.pack("<4sIIII", b"glTF", 2, 28 + len(text) + offset, len(text), 0x4E4F534A)
        )
        stream.write(text)
        stream.write(struct.pack("<II", offset, 0x004E4942))
        for values in buffers:
            values.tofile(stream)
    # Scene bounds follow UE centimetres (XYZ), while the GLB is Y-up in metres.
    bounds = [[(hi[i] + s * lo[i]) * 50 for i in (0, 2, 1)] for s in (1, -1)]
    return dict(triangles=len(index) // 3, bounds=bounds)


def _collision_grid(scene, actor, bridge):
    # A headless commandlet cannot merge edit layers. The editor's saved
    # complex collision grid already covers loaded streaming proxies.
    packet, transform = bridge.read_collision_grid(actor)
    if len(packet) < 6:
        return False
    width, height = packet[:2]
    if min(width, height) < 2 or width * height + 2 != len(packet):
        raise ValueError("Invalid saved Landscape collision grid")
    if max(abs(transform.rotation.x), abs(transform.rotation.y)) > 1e-6:
        raise ValueError("Tilted Landscapes are unsupported")
    s = transform.scale3d
    step = [s.x, s.y, s.z]
    import unreal as u

    transform.scale3d = u.Vector(1, 1, 1)
    _emit_grid(scene, actor, transform, width, height, array("H", packet[2:]), step, "collision")
    scene.warnings.add(
        "Landscape mesh uses saved collision heights. Check collision LOD, holes and unsaved edits."
    )
    return True


def export_landscape(scene, actor):
    """Add the saved collision grid or a single editable layer to a Scene."""
    import unreal as u

    bridge = getattr(u, "SchwartzHeightfieldLibrary", None)
    if (
        bridge
        and os.getenv("SCHWARTZ_OCEAN_RESEARCH") != "1"
        and _collision_grid(scene, actor, bridge)
    ):
        return
    layers = actor.get_edit_layers()
    if (
        len(layers) != 1
        or not layers[0].is_visible()
        or layers[0].get_editor_property("heightmap_alpha") != 1
    ):
        raise ValueError("Headless Landscape export needs one visible height layer at full opacity")
    layer = layers[0].get_layer_name()
    subsystem = u.get_editor_subsystem(u.LandscapeEditorSubsystem)
    res = subsystem.get_landscape_resolution(actor)
    if min(res.x, res.y) < 2 or res.x * res.y > 16_777_216:
        raise ValueError("Unsupported Landscape dimensions")
    components = actor.get_components_by_class(u.LandscapeComponent)
    grid = {(c.section_base_x, c.section_base_y): c for c in components}
    xs = sorted({x for x, _ in grid})
    ys = sorted({y for _, y in grid})
    if not grid or len(grid) != len(components) or len(xs) * len(ys) != len(grid):
        raise ValueError("Landscape needs a complete rectangular component grid")
    quads, remainder = divmod(res.x - 1, len(xs))
    if (
        remainder
        or not quads
        or res.y - 1 != quads * len(ys)
        or any(b - a != quads for row in (xs, ys) for a, b in zip(row, row[1:]))
    ):
        raise ValueError("Landscape component resolution mismatch")
    transform = grid[xs[0], ys[0]].get_world_transform()
    if max(abs(transform.rotation.x), abs(transform.rotation.y)) > 1e-6:
        raise ValueError("Tilted Landscapes are unsupported")
    s = transform.scale3d
    step = [s.x, s.y, s.z]
    transform.scale3d = u.Vector(1, 1, 1)
    with tempfile.TemporaryDirectory(dir=scene.folder) as temp:
        raw = Path(temp, "landscape.r16")
        subsystem.export_heightmap_to_file(actor, layer, str(raw))
        if raw.stat().st_size != res.x * res.y * 2:
            raise ValueError("Truncated or mismatched Landscape data")
        samples = array("H")
        with raw.open("rb") as stream:
            samples.fromfile(stream, res.x * res.y)
        if sys.byteorder != "little":
            samples.byteswap()
    _emit_grid(scene, actor, transform, res.x, res.y, samples, step, layer)


def _emit_grid(scene, actor, transform, width, height, samples, step, layer):
    key = actor.get_path_name()
    name = "Landscape-" + hashlib.sha256(key.encode()).hexdigest()[:16]
    path = scene.folder / "glb" / (name + ".glb")
    result = write_landscape(path, width, height, samples, step)
    settings = dict(resolution=[width, height], step_cm=step, layer=str(layer))
    scene.add(
        actor, "Landscape", transform, mesh=key, materials=[], cast_shadow=True, settings=settings
    )
    scene.meshes[key] = dict(
        file=path.relative_to(scene.folder).as_posix(),
        name=name,
        source=key,
        materials=[],
        slots=[],
        **result,
    )
    scene.warnings.add(
        "Landscape heights exported. Layer painting, material graphs and visibility masks omitted."
    )
