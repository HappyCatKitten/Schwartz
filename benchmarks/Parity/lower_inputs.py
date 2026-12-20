"""Audit MA_Mod03 source inputs against the cooked Schwartz stage, without a renderer."""

import argparse
import hashlib
import json
import math
import re
import struct
import sys
from collections import Counter
from pathlib import Path

import numpy as np
from scipy.spatial.transform import Rotation

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import surface_cook

PACKAGE = "/Game/LS_Mod/MA_Mod03"
MAP_HASH = "9191a4b18a4d5ddc352f001470a6fbd3e6617a5fceed52c6a1611c442ff0e673"
VIEWS = {"street": "CineCameraActor_1", "bridge": "CineCameraActor_0"}
LOCAL = ("RectLight", "SpotLight", "PointLight")
SIZE = np.array([1920, 1080])
AXES = [0, 2, 1]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    # Old commandlet output embeds editor memory addresses in Python struct repr.
    data = re.sub(r" \(0x[0-9a-fA-F]+\)", "", path.read_text(encoding="utf-8"))
    return json.loads(data)


def stage(path):
    """Read the scene and actual float32 vertex tables emitted by the cooker."""
    data = path.read_bytes()
    magic, count, links, meshes = struct.unpack_from("<8s3I", data)
    require(magic == b"SCWORLD\x01" and not links, "Expected unlinked SCWORLD v1")
    require(0 < count <= 4096 and 0 < meshes <= 256, "Invalid stage limits")
    camera = np.frombuffer(data, "<f4", 6, 180)
    actors = np.frombuffer(data, "<f4", count * 32, 204).reshape(count, 32)
    offset = 204 + 128 * count
    tables = {}
    for key in range(100, 100 + meshes):
        nv, ni = struct.unpack_from("<II", data, offset)
        offset += 8
        verts = np.frombuffer(data, "<f4", nv * 12, offset).reshape(nv, 12)
        offset += nv * 48
        faces = np.frombuffer(data, "<u4", ni, offset).reshape(-1, 3)
        offset += ni * 4
        require(ni and faces.max() < nv and np.isfinite(verts).all(), "Bad vertex stream")
        tables[key] = verts, faces
    require(offset == len(data) and np.isfinite(actors).all(), "Malformed SCWORLD")
    return camera, actors, tables


def observations(path):
    """Only parse real observations, never a command line that requests them."""
    if not path:
        return []
    found = []
    for line in path.read_text(errors="replace").splitlines():
        if not re.search(r"\d+\)\s+PlayerCameraManager .*?\.CameraCachePrivate\s*=", line):
            continue
        if PACKAGE + "." not in line:
            continue

        def number(field, line=line):
            val = re.search(r"\b" + field + r"\s*=\s*([+\d.eE-]+)", line)
            if not val:
                raise ValueError("Missing camera observation field " + field)
            return float(val[1])

        found.append(
            {
                "position_cm": [number(k) for k in "XYZ"],
                "rotation_deg": [number(k) for k in ("Pitch", "Yaw", "Roll")],
                "horizontal_fov_deg": number("FOV"),
            }
        )
    require(len(found) == len(VIEWS), "Expected one PlayerCameraManager observation per camera")
    return found


def matrix(position, axes, focal):
    """World to homogeneous image coordinates. Divide x,y by z. Pixel origin top left."""
    position = np.array(position)
    world_to_camera = np.column_stack((axes, -axes @ position))
    cx, cy = SIZE / 2
    return np.array([[focal, 0, cx], [0, -focal, cy], [0, 0, 1]]) @ world_to_camera


def ue_projection(pos, axes, hfov):
    # Unreal camera axes in the actor rotation are forward, right, up.
    focal = SIZE[0] * 0.5 / math.tan(math.radians(hfov) * 0.5)
    return matrix(pos, axes.T[[1, 2, 0]], focal)


def sc_projection(camera):
    # Follow the public Rust Camera layout and Y-up convention, including f32 storage.
    x, y, z, yaw, pitch, vfov = np.array(camera, np.float32)
    sy, cy, sp, cp = np.sin(yaw), np.cos(yaw), np.sin(pitch), np.cos(pitch)
    right = np.array([cy, 0, sy])
    back = np.array([-sy * cp, -sp, cy * cp])
    focal = SIZE[1] * 0.5 / np.tan(np.deg2rad(vfov) * np.float32(0.5))
    return matrix([x, y, z], np.array([right, np.cross(back, right), -back]), focal)


def project(xyz, matrix):
    image = xyz @ matrix[:, :3].T + matrix[:, 3]
    with np.errstate(divide="ignore", invalid="ignore"):
        return image[:, :2] / image[:, 2:], image[:, 2]


class Check:
    """Compare every in-frustum vertex and record near, separated physical anchors."""

    def __init__(self, source, target, recorded=None):
        self.source = source
        self.target = target
        self.recorded = recorded
        self.maximum = self.log_maximum = 0.0
        self.count = 0
        self.samples = {}

    def add(self, actor, model, ue, sc):
        px, z = project(ue, self.source)
        ids = np.flatnonzero((z > 11.5) & (z < 415000) & (px >= 0).all(1) & (px < SIZE).all(1))
        if not len(ids):
            return
        self.count += len(ids)
        xy, depth = project(sc[ids], self.target)
        require((depth > 0).all() and np.isfinite(xy).all(), "Invalid cooked projection")
        differences = np.linalg.norm(xy - px[ids], axis=1)
        self.maximum = max(self.maximum, float(differences.max()))
        if self.recorded is not None:
            measured, distance = project(ue[ids], self.recorded)
            require((distance > 0).all() and np.isfinite(measured).all(), "Invalid logged pose")
            self.log_maximum = max(
                self.log_maximum, float(np.linalg.norm(xy - measured, axis=1).max())
            )
        # Keep the nearest real mesh vertex in each cell. Occlusion is tested separately
        # on rendered frames. These are geometric fiducials, not detected image features.
        cell = (px[ids] * [4, 3] / SIZE).astype(int) @ [1, 4]
        for c in np.unique(cell):
            subset = np.flatnonzero(cell == c)
            k = subset[z[ids[subset]].argmin()]
            j = ids[k]
            if c in self.samples and z[j] >= self.samples[c]["depth_cm"]:
                continue
            self.samples[c] = {
                "actor": actor,
                "mesh": model,
                "vertex": int(j),
                "depth_cm": float(z[j]),
                "ue_cm": ue[j].tolist(),
                "schwartz_m": sc[j].tolist(),
                "source_px": px[j].tolist(),
                "cooked_px": xy[k].tolist(),
            }

    def report(self):
        require(self.count and self.samples, "No testable geometry")
        result = {
            "in_frustum_vertices": self.count,
            "max_error_px": self.maximum,
            "pixel_tolerance": 1,
            "passed": max(self.maximum, self.log_maximum) <= 1,
            "landmarks": [self.samples[c] for c in sorted(self.samples)],
        }
        if self.recorded is not None:
            result["max_error_against_logged_pose_px"] = self.log_maximum
        return result


def view_inputs(scene, lenses, meta, logged):
    checks, results = {}, {}
    for i, (name, actor_id) in enumerate(VIEWS.items()):
        actor = next(a for a in scene["actors"] if a["name"] == actor_id)
        cam = lenses[actor_id]
        require(
            cam["constrain_aspect_ratio"] and abs(cam["aspect_ratio"] - 16 / 9) < 1e-6,
            "This test requires the original 16:9 gate",
        )
        axes = Rotation.from_quat(actor["q"]).as_matrix()
        require(np.allclose(axes.T[[0, 2]], [actor["forward"], actor["up"]]), "Bad camera axes")
        yaw, neg_pitch, neg_roll = Rotation.from_matrix(axes).as_euler("ZYX", degrees=True)
        pose = {
            "actor": actor_id,
            "position_cm": actor["p"],
            "rotation_deg": [-neg_pitch, yaw, -neg_roll],
            "quaternion_xyzw": actor["q"],
            "horizontal_fov_deg": cam["current_horizontal_fov"],
            "filmback_mm": [cam["sensor_width"], cam["sensor_height"]],
            "lens_mm": cam["current_focal_length"],
            "aperture": cam["current_aperture"],
            "focus_cm": cam["current_focus_distance"],
        }
        ue = ue_projection(actor["p"], axes, pose["horizontal_fov_deg"])
        sc = sc_projection(meta["cameras"][i])
        observed = None
        row = {
            "ue": pose,
            "schwartz": meta["cameras"][i],
            "player_query": f"?camera={i + 1}&light=day",
            "ue_cm_to_pixel": ue.tolist(),
            "schwartz_m_to_pixel": sc.tolist(),
        }
        if logged:
            row["logged_pose"] = m = logged[i]
            p, y, r = m["rotation_deg"]
            basis = Rotation.from_euler("ZYX", [y, -p, -r], degrees=True).as_matrix()
            observed = ue_projection(m["position_cm"], basis, m["horizontal_fov_deg"])
        checks[name] = Check(ue, sc, observed)
        results[name] = row
    return checks, results


def row_basis(row):
    return Rotation.from_euler("YXZ", row[[7, 6, 8]], degrees=True).as_matrix()


def geometry(lab, scene, ids, materials, rows, tables, checks):
    """Use source positions and transforms on one side and stored stage data on the other."""
    actors = {a["name"]: a for a in scene["actors"] if a["cls"] == "StaticMeshActor"}
    actual = [a[0] for a in ids]
    require(len(set(actual)) == len(actual) and set(actual) <= actors.keys(), "Bad actor ID table")
    omitted = {k: a["mesh"] for k, a in actors.items() if k not in actual}
    require(not any(v and v.startswith("/Game/") for v in omitted.values()), "Missing map mesh")
    cache, paths, usage = {}, {}, Counter()
    substitutes = Counter()
    max_position_error = 0.0
    count = triangles = mirrored = 0
    slots = dict(materials["materials"])
    for slot, special in enumerate(materials["special"], len(materials["layers"])):
        slots[special] = slot
    for i, (name, label, model, mat) in enumerate(ids):
        a, row = actors[name], rows[i]
        mesh = scene["meshes"][a["mesh"]]
        require(mesh["name"] == model and row[0] == i + 1, f"Bad placement {name}")
        exported = (a["materials"] or mesh["materials"])[0] or mesh["materials"][0]
        require(mat == exported.rsplit("/", 1)[-1], f"Wrong material ID on {name}")
        usage[exported] += 1
        verts, faces = tables[int(row[1])]
        require((verts[:, 11] == 32 + slots[mat]).all(), f"Wrong vertex material on {name}")
        if a["mesh"].startswith("/Engine/"):
            substitutes[a["mesh"]] += 1
            continue
        if model not in cache:
            path = lab / "glb" / (model + ".glb")
            [(attr, source_faces, _)] = surface_cook.glb_primitives(path)
            cache[model] = attr["POSITION"][:, AXES].astype(float) * 100, source_faces
            paths[model] = a["mesh"]
        pos, source_faces = cache[model]
        reflected = np.prod(a["s"]) < 0
        expected = source_faces[:, ::-1] if reflected else source_faces
        require(
            len(pos) == len(verts) and np.array_equal(expected, faces),
            f"Vertex or index set differs for {name}",
        )
        world = Rotation.from_quat(a["q"]).apply(pos * a["s"]) + a["p"]
        cooked = (verts[:, :3].astype(float) * row[9:12]) @ row_basis(row).T + row[3:6]
        delta = np.linalg.norm(world[:, AXES] - cooked * 100, axis=1)
        max_position_error = max(max_position_error, float(delta.max()))
        count += 1
        mirrored += int(reflected)
        triangles += len(faces)
        for check in checks.values():
            check.add(name, model, world, cooked)
    return {
        "placements": len(ids),
        "verified_placements": count,
        "verified_triangles": triangles,
        "mirrored_placements": mirrored,
        "unique_project_meshes": len(cache),
        "mesh_paths": paths,
        "max_position_error_cm": max_position_error,
        "excluded_replacements": dict(substitutes),
        "unplaced": omitted,
    }, usage


def lights(scene, meta, rows):
    imported = [a for a in scene["actors"] if a["visible"] and a["cls"] in LOCAL]
    require(
        len(imported) == meta["importedLights"] and len(rows) == meta["lights"],
        "Unexpected light count",
    )
    result = []
    for i, a in enumerate(imported):
        r, s = rows[i], a["settings"]
        expected = np.array(a["p"])[AXES] / 100
        require(np.allclose(expected, r[3:6], atol=1e-5), f"Position mismatch {a['name']}")
        flags = int(r[2])
        require((flags & 4 == 0) == s["cast_shadows"], "Shadow flag changed")
        if a["cls"] == "RectLight":
            extent = [s["source_width"] / 100, s["source_height"] / 100]
            require(flags & 512 and np.allclose(extent, r[9:11]), "Bad light panel size")
        if a["cls"] == "SpotLight":
            require(flags & 256 and np.isclose(r[9], s["outer_cone_angle"]), "Bad cone")
        # UE forward (X), right (Y), up (Z) correspond to -Z, X, Y on a Schwartz lamp.
        basis = Rotation.from_quat(a["q"]).as_matrix()[AXES][:, [1, 2, 0]] * [1, 1, -1]
        require(np.allclose(basis, row_basis(r), atol=1e-5), "Bad lamp orientation")
        require(np.isclose(s["attenuation_radius"] * 0.01, r[27]), "Bad lamp range")
        srgb = np.array(s["light_color"][:3]) / 255.0
        linear = np.where(srgb > 0.04045, ((srgb + 0.055) / 1.055) ** 2.4, srgb / 12.92)
        power = r[12:15].astype(float) ** 2 * r[17]
        require(
            "CANDELAS" in s["intensity_units"]
            and np.allclose(linear * s["intensity"] * meta["lightGain"], power),
            f"Bad lamp power {a['name']}",
        )
        result.append(
            {
                "actor": a["name"],
                "type": a["cls"],
                "position_cm": a["p"],
                "quaternion_xyzw": a["q"],
                "settings": s,
                "stage_id": int(r[0]),
                "stage_power_rgb": power.tolist(),
            }
        )
    return {
        "imported": result,
        "counts": dict(Counter(a["cls"] for a in imported)),
        "stage_light_gain": meta["lightGain"],
        "extra_night_lights": len(rows) - len(imported),
        "source_sun_lux": meta["sourceSunIlluminance"],
        "sun_tint": meta["solarTint"],
        "sky_tint": meta["skyTint"],
        "direction_toward_sun": meta["sun"],
    }


def material_mappings(scene, materials, usage, decals):
    """Distinguish source parameters, cooked choices and substitutions explicitly."""
    table = {}
    for path, source in sorted(scene["materials"].items()):
        name = source["name"]
        rec = table[path] = {"source_type": source["cls"]}
        for field in ("parent", "scalar", "vector", "texture"):
            if source.get(field):
                rec[field] = source[field]
        if path in usage:
            rec.update(placements=usage[path])
            if name in materials["special"]:
                rec["special"] = name
            else:
                rec["layer"] = materials["materials"][name]
        elif path in decals:
            rec.update(projectors=decals[path], decal=materials["decals"][name])
        else:
            rec["status"] = "No direct mesh or decal assignment in the imported stage"
    return table


def source_profile():
    """Report known daylight constants only for the published profile that defines them."""
    player = Path(surface_cook.__file__).resolve().parents[1] / "examples/lower-sector/film.js"
    sha = digest(player)
    if sha != "822fe6701e960aa2341c921a64b8785963b056f0f5997495d15d037f27a89790":
        return {"script_sha256": sha, "status": "Changed player. Recheck daylight overrides."}
    return {
        "script_sha256": sha,
        "status": "Source setting audit only. No live player telemetry.",
        "lighting": "day",
        "solar_power": 16.5,
        "solar_warmth": 0,
        "wetness": 0,
        "rain": 0,
        "ambient": 1.78,
        "fog": 0.0017,
        "decal_emission_factor": 0.26,
        "exposure": {
            "key": 0.125,
            "minEV": -0.85,
            "maxEV": 1.55,
            "strength": 0.46,
            "grade": 0.78,
            "warmth": -0.1,
            "tint": 0.075,
            "toe": -0.14,
        },
    }


def crosscheck(report, asset_flags):
    """Match the separate mesh and component audit by path or actor name."""
    flags = read(asset_flags)
    require(flags["map"] == report["map"], "Component probe used a different map")
    meshes = report["geometry"]
    sources = set(meshes["mesh_paths"].values())
    require(
        sources == {k for k in flags["meshes"] if k.startswith("/Game/")}, "Mesh inventory changed"
    )
    meshes["source_nanite_enabled"] = sorted(k for k in sources if flags["meshes"][k]["enabled"])
    components = {c["name"]: c for c in flags["lights"]}
    for light in report["lighting"]["imported"]:
        c = components[light["actor"]]
        s = light["settings"]
        require(
            c["visible"]
            and c["shadows"] == s["cast_shadows"]
            and np.allclose(c["positionCm"], light["position_cm"], atol=0.001)
            and np.isclose(c["intensity"], s["intensity"])
            and c["color"] == s["light_color"][:3]
            and c["units"] in s["intensity_units"]
            and np.isclose(c["radius"], s["attenuation_radius"]),
            f"Fixture disagrees with component export: {light['actor']}",
        )
        light["mobility"] = c["mobility"]
    report["sha256"]["component_export"] = digest(asset_flags)


def audit(workspace, cooked=None, source_map=None, ue_log=None):
    lab = workspace / "lab"
    if cooked is None:
        cooked = workspace / "cooked"
    if source_map is None:
        source_map = workspace / "ue/Content/LS_Mod/MA_Mod03.umap"
    require(digest(source_map) == MAP_HASH, "Wrong MA_Mod03.umap")
    scene, lenses = read(lab / "scene.json"), read(lab / "cameras.json")
    meta, ids, pack = [read(cooked / (key + ".json")) for key in ("meta", "actors", "pack")]
    materials = read(workspace / "materials/index.json")
    default, rows, tables = stage(cooked / "stage.scw")
    require(np.array_equal(default, np.float32(meta["cameras"][0])), "Startup camera changed")
    require(meta["actors"] == len(ids), "Actor table length mismatch")
    checks, views = view_inputs(scene, lenses, meta, observations(ue_log))
    meshes, usage = geometry(lab, scene, ids, materials, rows, tables, checks)
    for k, check in checks.items():
        views[k]["projection"] = check.report()
    fixtures = lights(scene, meta, rows[len(ids) :])
    decals = Counter(a["material"] for a in scene["actors"] if a["cls"] == "DecalActor")
    require(sum(decals.values()) == len(pack["decals"]), "Decal count changed")
    mat = {
        "mapping": material_mappings(scene, materials, usage, decals),
        "specials": materials["special"],
        "layers": len(pack["layers"]),
        "slots": len(pack["materials"]),
        "source_materials": len(scene["materials"]),
        "instances": materials["instances"],
        "emission_gain": meta["emissionGain"],
        "night_wetness": pack["wetness"],
        "baked_placements": meta.get("baked", 0),
        "channels": materials["channels"],
    }
    excluded = {"StaticMeshActor", "DecalActor", "CineCameraActor", *LOCAL}
    environment = {
        a["name"]: {
            "type": a["cls"],
            "position_cm": a["p"],
            "quaternion_xyzw": a["q"],
            "settings": a.get("settings", {}),
        }
        for a in scene["actors"]
        if a["cls"] not in excluded
    }
    # Pin cooked descriptors and canonicalised editor records.
    pins = dict(
        map=MAP_HASH,
        archive=materials["sourceSha256"],
        materials=digest(workspace / "materials/index.json"),
        **{f: digest(cooked / f) for f in ("stage.scw", "actors.json", "pack.json", "meta.json")},
    )
    for name, obj in (("canonical_scene", scene), ("canonical_lenses", lenses)):
        pins[name] = hashlib.sha256(
            json.dumps(obj, sort_keys=True, separators=(",", ":")).encode()
        ).hexdigest()
    return {
        "version": 1,
        "map": PACKAGE,
        "sha256": pins,
        "cameras": views,
        "camera_size": SIZE.tolist(),
        "projection_passed": all(v["projection"]["passed"] for v in views.values()),
        "projection_scope": "Analytic mesh and unjittered camera projections without depth testing. "
        "Includes occluded vertices. No image, motion or photometric verdict.",
        "rotation_order": "pitch,yaw,roll in UE degrees. Schwartz x,y,z metres, yaw,pitch radians, vertical FOV degrees.",
        "lighting": fixtures,
        "geometry": meshes,
        "materials": mat,
        "environment": environment,
        "source_postprocess": lenses["fx"],
        "daylight": source_profile(),
        "lighting_equivalence": "unverified",
        "known_differences": [
            (
                "Daylight retains the authored sun direction and local fixtures but normalizes power and tint. "
                "The night-only accent lights and wetness are removed."
            ),
            (
                "Schwartz uses baked sky visibility, its own sky, haze, local reflection captures, "
                "emissive rescaling, exposure and colour grade."
            ),
            (
                "Material names and vertex slots check assignment only. Packed maps and five special "
                "materials do not execute the original Unreal material graphs."
            ),
            (
                "Engine floor and cube substitutes are excluded from landmark tests. The sky mesh and "
                "four empty hose actors have no matching stage mesh."
            ),
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "workspace", type=Path, help="Lower Sector source folder with lab/, ue/, materials/"
    )
    parser.add_argument("--cooked", type=Path, help="Default WORKSPACE/cooked")
    parser.add_argument("--map", type=Path, help="Original MA_Mod03.umap if outside the workspace")
    parser.add_argument("--ue-log", type=Path, help="Optional two-view PlayerCameraManager log")
    parser.add_argument(
        "--asset-flags", type=Path, help="Independent mesh and light component audit"
    )
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = audit(args.workspace, args.cooked, args.map, args.ue_log)
    if args.asset_flags:
        crosscheck(report, args.asset_flags)
    data = json.dumps(report, indent=2, allow_nan=False, sort_keys=True) + "\n"
    if args.out:
        args.out.write_text(data, encoding="utf-8")
    else:
        sys.stdout.write(data)
    if not report["projection_passed"]:
        raise SystemExit("Landmark projection exceeds one pixel")


if __name__ == "__main__":
    main()
