"""Link the imported physics data to cooked instances and the actual seabed."""

import numpy as np

from .project import asset_path, inside, read
from .unreal_ocean import validate


def heightfield(mesh, transform):
    # The Landscape exporter may have collapsed a flat border to four vertices.
    # Preserve the remaining regular patch and sample its original two triangles.
    if np.max(np.abs(transform[6:9])) > 1e-4 or min(transform[9:12]) <= 0:
        raise ValueError("OceanResearch needs an axis-aligned Landscape")
    v = mesh[:, :3].astype(float) * transform[9:12] + transform[3:6]
    x, z = (np.unique(v[:, i]) for i in (0, 2))
    if len(v) == (len(x) - 2) * (len(z) - 2) + 4 and len(v) < len(x) * len(z):
        x, z = x[1:-1], z[1:-1]
        v = v[(v[:, 0] >= x[0]) & (v[:, 0] <= x[-1]) & (v[:, 2] >= z[0]) & (v[:, 2] <= z[-1])]
    if (
        len(v) != len(x) * len(z)
        or len(v) > 1_000_000
        or min(len(x), len(z)) < 2
        or not all(np.allclose(np.diff(axis), axis[1] - axis[0], atol=1e-4) for axis in (x, z))
    ):
        raise ValueError("Expected the original Landscape heightfield for grounding")
    heights = v[np.lexsort((v[:, 0], v[:, 2])), 1]
    return dict(
        x=x[0],
        z=z[0],
        dx=x[1] - x[0],
        dz=z[1] - z[0],
        width=len(x),
        depth=len(z),
        heights=heights.tolist(),
    )


def shoreline(pack, dest, material, model, transform, bed, sea):
    """Fill the default Landscape slot with a generated PBR layer.

    Use the original world UVs to compute a wet band against the imported
    waterline. The heightfield itself stays unchanged. Override materials
    supplied by a project take precedence over this sample-specific look.
    """
    from PIL import Image

    if material[3] >= 0 or not pack["layers"]:
        return
    with Image.open(dest / pack["layers"][0]["a"]) as image:
        n = image.width
    if len(pack["layers"]) >= 256 or (len(pack["layers"]) + 1) * n * n > 32 * 1024**2:
        return
    span = 64
    edge = min(bed["dx"], bed["dz"])
    if max((bed["width"] - 1) * bed["dx"], (bed["depth"] - 1) * bed["dz"]) >= span or edge < 0.01:
        return
    center = np.array(
        [
            bed["x"] + (bed["width"] - 1) * bed["dx"] * 0.5,
            bed["z"] + (bed["depth"] - 1) * bed["dz"] * 0.5,
        ]
    )
    corners = model[:, [0, 2]] * [transform[9], transform[11]] + [transform[3], transform[5]]
    model[:, 6:8] = (corners - center) / span + 0.5
    axis = (np.arange(n, dtype=np.float32) + 0.5) / n
    x = (axis[None, :] - 0.5) * span + np.float32(center[0])
    z = (axis[:, None] - 0.5) * span + np.float32(center[1])
    heights = np.array(bed["heights"], dtype=np.float32).reshape(bed["depth"], bed["width"])

    def sample(field, u, v):
        ix = np.clip(u, 0, field.shape[1] - 1)
        iz = np.clip(v, 0, field.shape[0] - 1)
        i, j = ix.astype(np.int32), iz.astype(np.int32)
        a, b = np.minimum(i + 1, field.shape[1] - 1), np.minimum(j + 1, field.shape[0] - 1)
        s, t = ix - i.astype(np.float32), iz - j.astype(np.float32)
        return (field[j, i] * (1 - s) + field[j, a] * s) * (1 - t) + (
            field[b, i] * (1 - s) + field[b, a] * s
        ) * t

    height = sample(heights, (x - bed["x"]) / bed["dx"], (z - bed["z"]) / bed["dz"]) - sea
    rng = np.random.default_rng(7309)

    def noise(scale):
        values = rng.standard_normal((scale, scale), dtype=np.float32)
        values = np.pad(values, ((0, 1), (0, 1)), mode="wrap")
        return sample(values, axis[None, :] * scale, axis[:, None] * scale)

    def sat(x):
        return np.clip(x, 0, 1)

    def blend(a, b, t):
        return a + (b - a) * t

    def rgb(r, g, b):
        return np.array([r, g, b], dtype=np.float32)

    coarse = noise(9) * 0.58 + noise(24) * 0.29 + noise(50) * 0.16
    grit = noise(83) * 0.37 + noise(162) * 0.33 + noise(300) * 0.23
    grain = noise(512)
    # Darker fractured rock outcrops and pale rippled sand at low tide.
    wobble = coarse + 0.35 * grit
    waterline = height + wobble * 0.18 + grain * 0.022
    dry = sat((waterline - 0.02) * 2)
    rock = sat((wobble + grit * 0.35 + height * 0.09 - 0.5) * 4)
    ripple = np.sin(z * 12 + x * 4 + coarse * 4 + grit * 0.75)
    fracture = sat(1 - np.abs(grit * 6 + coarse * 2))
    dune = blend(rgb(133, 124, 91), rgb(231, 208, 161), dry[..., None])
    reef = blend(rgb(46, 45, 38), rgb(131, 116, 91), sat(0.54 + grit + grain * 0.19)[..., None])
    albedo = blend(dune, reef, rock[..., None])
    albedo *= (1 + 0.075 * grain + 0.1 * grit + 0.035 * ripple - 0.18 * fracture * rock)[..., None]
    roughness = 115 + 83 * dry + grain * 9 + rock * 21
    micro = (
        ripple * 0.004
        + grit * 0.021
        + grain * 0.004
        + rock * (0.11 + 0.045 * grit - 0.04 * fracture)
    )
    dz, dx = np.gradient(micro, span / n)
    norm = np.sqrt(1 + dx * dx + dz * dz)
    relief = np.stack((128 - 127 * dx / norm, 128 - 127 * dz / norm, roughness), axis=-1)
    tag = "shore-"
    for channel, field in (("a", albedo), ("b", relief)):
        Image.fromarray(np.uint8(np.clip(field, 0, 255))).save(
            dest / (tag + channel + ".webp"), quality=89, method=4
        )
    Image.new("RGB", (n, n)).save(dest / (tag + "c.webp"), lossless=True)
    material[:7] = [1, 1, 1, len(pack["layers"]), 1, 1, 0]
    pack["layers"].append({c: tag + c + ".webp" for c in "abc"})


def prepare(root, doc, world, scene, pack, dest):
    record = doc["unreal"]
    scene["ocean"] = validate(record["ocean"])
    camera = doc.get("camera")
    if not isinstance(camera, dict) or not {"position", "target", "fov"} <= camera.keys():
        raise ValueError("OceanResearch needs an explicit camera position, target and lens")
    roles = record.get("oceanActors")
    if not isinstance(roles, dict) or set(roles) != {"hull", "grid", "bed"}:
        raise ValueError("Missing OceanResearch actor links")
    actors = {a["name"]: a for a in scene["actors"]}
    if (
        not all(isinstance(k, str) and k in actors for k in roles.values())
        or len(set(roles.values())) != 3
    ):
        raise ValueError("OceanResearch requires distinct hull, water grid and Landscape actors")
    bound = {role: actors[key] for role, key in roles.items()}
    for role, actor in bound.items():
        if not actor["triangles"]:
            raise ValueError(f"{role} needs a mesh")
    scene["oceanActors"] = roles
    # Retain the grid and all original IDs for inspection. The displaced water
    # pass replaces its opaque glTF fallback when drawing the imported ocean.
    grid = bound["grid"]
    for row in world.items[grid["first"] : grid["first"] + grid["count"]]:
        row[2] = int(row[2]) | 1
    bed = world.items[bound["bed"]["first"]]
    model = next(v for slot, v, _ in world.meshes.values() if slot == bed[1])
    scene["seabed"] = heightfield(model, bed)
    slot = int(model[0, 11]) - 32
    if not any(a.get("material") for a in doc["actors"] if a["name"] == roles["bed"]):
        shoreline(
            pack,
            dest,
            pack["materials"][slot],
            model,
            bed,
            scene["seabed"],
            scene["ocean"]["seaLevel"],
        )
    scene["bounds"] = bound["hull"]["bounds"]
    hull = bound["hull"]
    if hull["asset"] == "Sable":
        asset = read(inside(asset_path(root, "Sable"), "asset.json"))
        sable(world, scene, hull, asset)


def sable(world, scene, hull, asset):
    """Local fittings on the original public vessel, independent of the UE hull."""
    from tools.surface_cook import actor

    for i, part in enumerate(asset["meshes"]):
        if asset["material_names"][part["material"]] == "Bridge glazing":
            pane = world.items[hull["first"] + i]
            pane[2] = int(pane[2]) | 1028
            pane[12:19] = [0.716, 0.815, 0.851, 0.104, 0.81, 1.56, -1]
            pane[27] = 14
    lights = [
        ([0, 4.52, 2.25], 10, 2.64, [1, 0.69, 0.36]),
        ([0, 4.52, -0.30], 10, 2.64, [1, 0.69, 0.36]),
        ([0, 4.27, -6.11], 16, 4.17, [1, 0.77, 0.48]),
        ([0, 4.52, 4.03], 19, 4.31, [1, 0.79, 0.53]),
        ([0, 3.54, -2.16], 8, 3.38, [1, 0.73, 0.46]),
        ([2.34, 3.54, 0.41], 4.6, 3.3, [1, 0.73, 0.43]),
        ([-2.34, 3.54, 0.41], 4.6, 3.3, [1, 0.73, 0.43]),
    ]
    if (
        sum(a[1] == 15 for a in world.items) + len(lights) > 32
        or len(world.items) + len(lights) > 4096
    ):
        raise ValueError("Leave seven light slots free for the Sable cabin and deck")
    scene["lamps"] = []
    for i, ((x, y, z), power, radius, color) in enumerate(lights):
        slot = len(world.items)
        world.items.append(actor(slot + 1, 15, [0, 0, 0], color=color, energy=power, radius=radius))
        scene["lamps"].append(dict(index=slot, mount=[z, y, -x], cabin=i < 2, power=power))
