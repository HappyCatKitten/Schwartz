"""Compare native UE EXR buffer exports to the two Schwartz captures on their original grids."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image

from lower_buffers import (HERE, HEIGHT, SKY, VIEWS, WIDTH, audit_pose, linear_base,
                           metric_depth, read, require, unpack_normals)


MIN_METRES = .02
RELATIVE = .0025
MAX_HALF = np.finfo(np.float16).max
LAYERS = ("SceneDepthWorldUnits", "WorldNormal", "BaseColor", "Roughness", "Metallic")


def decode_half_gbra(raw, width=WIDTH, height=HEIGHT):
    """Keep FFmpeg's native EXR half floats. Conversion to a display format can clip metres."""
    require(len(raw) == height * width * 8, "Unexpected EXR payload size")
    planes = np.frombuffer(raw, dtype="<f2").reshape(4, height, width)
    rgb = np.stack((planes[2], planes[0], planes[1]), axis=-1).astype(np.float32)
    require(np.isfinite(rgb).all(), "Nonfinite EXR sample")
    return rgb


def load_exr(path):
    probe = subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=codec_name,width,height,pix_fmt", "-of", "json", str(path)])
    require(json.loads(probe)["streams"] == [
        dict(codec_name="exr", width=WIDTH, height=HEIGHT, pix_fmt="gbrapf16le")],
        f"{path.name} requires 1920×1080 GBRA half-float EXR")
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1", "-i", str(path),
                                   "-pix_fmt", "gbrapf16le", "-f", "rawvideo", "-"])
    return decode_half_gbra(raw)


def reference(folder, frame):
    layers, hashes = {}, {}
    for key in LAYERS:
        path = folder / f"ScreenShot{frame:05d}_{key}.exr"
        rgb = load_exr(path)
        hashes[key] = sha256(path.read_bytes()).hexdigest()
        if key == "SceneDepthWorldUnits":
            require((rgb[..., 0] > 0).all(), "Expected positive radial distances in metres")
            layers["radialM"] = rgb[..., 0].copy()
        else:
            require(rgb.min() >= 0 and rgb.max() <= 1, f"Unexpected {key} range")
            if key == "WorldNormal":
                n = rgb * 2 - 1
                length = np.linalg.norm(n, axis=-1)
                visible = layers["radialM"] < MAX_HALF
                require(np.max(np.abs(length[visible] - 1)) < .01, "Unexpected UE normal encoding")
                layers["normal"] = n / np.maximum(1e-8, length)[..., None]
            elif key == "BaseColor":
                layers["base"] = rgb
            else:
                layers[key.lower()] = rgb[..., 0].copy()
    return layers, hashes


def masks(web_depth, ue_depth):
    """Disjoint coverage breakdown, without shifting cameras or moving samples."""
    web = web_depth > 0
    ue = (ue_depth > 0) & (ue_depth < MAX_HALF)
    shared = ue & web
    delta = np.abs(ue_depth - web_depth)
    same = shared & (delta <= np.maximum(MIN_METRES, RELATIVE * ue_depth))
    counts = dict(skyBoth=~web & ~ue, schwartzOnly=web & ~ue, unrealOnly=ue & ~web,
                  sharedDepthMiss=shared & ~same, coincident=same)
    summary = {k: int(mask.sum()) for k, mask in counts.items()}
    front = int((ue | web).sum())
    require(front and same.any(), "No common surfaces")
    summary.update(visibleUnion=front, shared=int(shared.sum()),
                   coincidentFraction=float(same.sum()/front))
    return shared, same, summary


def player_start_mask(ue_depth, camera, spawn_cm, radius=.4):
    """Spherical diagnostic anchored only by UE projection, UE depth and the source PlayerStart."""
    eye = np.asarray(camera["ue"]["position_cm"], dtype=np.float64) / 100
    centre = np.asarray(spawn_cm, dtype=np.float64) / 100
    inv = np.linalg.inv(np.asarray(camera["ue_cm_to_pixel"])[:, :3])
    candidate = np.abs(ue_depth - np.linalg.norm(centre-eye)) <= radius
    y, x = np.nonzero(candidate)
    rays = np.column_stack((x+.5, y+.5, np.ones_like(x))) @ inv.T
    rays /= np.linalg.norm(rays, axis=-1, keepdims=True)
    offsets = (eye-centre) + rays * ue_depth[y, x, None]
    distance = np.linalg.norm(offsets, axis=-1)
    mask = np.zeros_like(ue_depth, dtype=bool)
    mask[y, x] = distance <= radius
    return mask


def pearson(a, b):
    """Pearson's r for scalar samples. Constant planes are explicitly undefined."""
    x = a.ravel().astype(np.float64)
    y = b.ravel().astype(np.float64)
    x -= x.mean()
    y -= y.mean()
    scale = np.sqrt(np.einsum("i,i->", x, x) * np.einsum("i,i->", y, y))
    return float(np.clip(np.einsum("i,i->", x, y) / scale, -1, 1)) if scale else None


def measure(a, b, error, mask):
    """R uses the raw values, while MAE, median and p95 use the error map."""
    values = error[mask]
    median, p95 = np.quantile(values, [.5, .95])
    if a.ndim == 3:
        r = [pearson(a[..., i][mask], b[..., i][mask]) for i in range(a.shape[-1])]
    else:
        r = pearson(a[mask], b[mask])
    return dict(mean=float(values.mean(dtype=np.float64)), median=float(median),
                p95=float(p95), pearson=r)


def worst(ids, mask, actors, limit=4):
    """Schwartz-side addresses for investigation. Sky has no actor."""
    counts = np.bincount(ids[mask])
    ranks = []
    for i in np.argsort(-counts, kind="stable")[:limit]:
        if not counts[i]:
            break
        entry = dict(id=int(i), pixels=int(counts[i]))
        if i and actors is not None:
            entry.update(label=actors[i-1][1], material=actors[i-1][3])
        ranks.append(entry)
    return dict(pixels=int(mask.sum()), actors=ranks)


def errors(key, a, b):
    if key == "normal":
        dot = np.einsum("...i,...i->...", a, b)
        return np.degrees(np.arccos(np.clip(dot, -1, 1)))
    if key == "base":
        return np.mean(np.abs(a-b), axis=-1)
    return np.abs(a-b)


def to_preview(key, a):
    """Exposure-independent diagnostic display mapping, identical for both engines."""
    if key == "normal":
        return a*.5+.5
    if key == "radialM":
        return np.log1p(a)/np.log1p(100)
    if key == "base":
        return np.where(a <= .0031308, 12.92*a, 1.055*a**(1/2.4)-.055)
    return a


def previews(dest, name, sc, ue, shared, same):
    dest.mkdir(exist_ok=True, parents=True)
    web = sc["radialM"] > 0
    ref = ue["radialM"] < MAX_HALF
    for engine, data, valid in (("sc", sc, web), ("ue", ue, ref)):
        for key, layer in data.items():
            value = np.clip(to_preview(key, layer), 0, 1)
            value[~valid] = 0
            Image.fromarray(np.rint(value*255).astype(np.uint8)).save(dest/f"{name}-{engine}-{key}.png")
    mask = np.zeros((*web.shape, 3), np.uint8)
    mask[same] = [32, 44, 58]
    mask[web & ~ref] = [255, 55, 85]
    mask[ref & ~web] = [0, 205, 255]
    mask[shared & ~same] = [255, 194, 59]
    Image.fromarray(mask).save(dest/f"{name}-coverage.png")


def compare(folder, name, inputs, ue, spawn, actors=None, dest=None):
    doc, base, packed, info, z = read(folder, name)
    offset = audit_pose(doc, inputs)["offsetPixels"]
    _, radial, peak = metric_depth(doc, z)
    require(peak < .1, "Failed projection round-trip")
    sc = dict(radialM=radial, normal=unpack_normals(packed), base=linear_base(base),
              roughness=packed[..., 2].astype(np.float32)/255, metallic=packed[..., 3].astype(np.float32)/255)
    ids = info[..., 0].astype(np.int32) + 256*info[..., 1].astype(np.int32)
    web = z < SKY
    require((ids[web] > 0).all(), "Missing actor IDs")
    if actors is not None:
        require(ids[web].max() <= len(actors), "Unknown actor IDs")
    shared, same, coverage = masks(radial, ue["radialM"])
    # The runtime can spawn a pawn absent from the source mesh export. Report that
    # region separately and never suppress it in the main metrics or images.
    out_of_scope = spawn & ~same
    spawn_summary = dict(pixels=int(spawn.sum()), missesInside=int(out_of_scope.sum()),
                         missesOutside=int(coverage["visibleUnion"] - same.sum() - out_of_scope.sum()))
    if dest is not None:
        previews(dest, name, sc, ue, shared, same)
        Image.fromarray(spawn.astype(np.uint8)*255).save(dest/f"{name}-spawn.png")
    result = dict(taa=doc["taa"], offsetPixels=offset, indexHash=doc["indexHash"],
                  planesHash=doc["hashes"]["planes"], coverage=coverage,
                  playerStartRegion=spawn_summary)
    for key, cutoff in [("radialM", None), ("base", .1), ("normal", 25),
                        ("roughness", .15), ("metallic", .15)]:
        a, b = sc[key], ue[key]
        error = errors(key, a, b)
        # Keep UE-only pixels in coverage. They have no Schwartz actor to assign.
        outlier = web & ~same if cutoff is None else same & (error >= cutoff)
        result[key] = dict(shared=measure(a, b, error, shared), coincident=measure(a, b, error, same),
                           outliers=worst(ids, outlier, actors))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="TAA-on capture, with --stable capture in stable/")
    parser.add_argument("--ue", required=True, type=Path, help="UE EXR folder (Street=0, Bridge=1)")
    parser.add_argument("--ue-report", required=True, type=Path,
                        help="Corresponding ue_buffers.py report with EXR hashes and capture settings")
    parser.add_argument("--inputs", type=Path, default=HERE / "lower-inputs.json")
    parser.add_argument("--actors", type=Path, help="Same cooked actors.json used by the site")
    parser.add_argument("--previews", type=Path, help="Matched display encodings for TAA-off Schwartz vs UE")
    opt = parser.parse_args()
    expected = json.loads(opt.inputs.read_text())
    reference_report = json.loads(opt.ue_report.read_text())
    spawn_cm = expected["environment"]["PlayerStart_0"]["position_cm"]
    actors = json.loads(opt.actors.read_text()) if opt.actors else None
    report = dict(schema=1, reference=reference_report["mode"],
                  playerStartRegion=dict(positionCm=spawn_cm, radiusM=.4,
                                         scope="UE world positions, separate from main metrics"),
                  scope="Opaque pixels on original 1920×1080 grids. No resampling or spatial registration.",
                  coincident="Shared, radial error <= max(0.02 m, 0.0025 × UE distance)",
                  metric="Absolute error. Base mean RGB in linear space, normal angle in degrees, radialM "
                         "in metres. Pearson r on raw channels (RGB or UE XYZ), null if constant.",
                  outliers="Schwartz visible and not coincident for depth. On coincident pixels >= 0.10 "
                           "base, 25 deg normal, 0.15 roughness or metallic. Ranked by Schwartz visible actor.",
                  views={})
    if opt.actors:
        report["actorsHash"] = sha256(opt.actors.read_bytes()).hexdigest()
    for i, name in enumerate(VIEWS):
        ue, hashes = reference(opt.ue, i)
        files = reference_report["views"][name]["files"]
        require(all(hashes[key] == files[key]["sha256"] for key in LAYERS), "UE reference changed")
        camera = expected["cameras"][name]
        spawn = player_start_mask(ue["radialM"], camera, spawn_cm)
        stable = compare(opt.folder/"stable", name, camera, ue, spawn, actors, opt.previews)
        taa = compare(opt.folder, name, camera, ue, spawn, actors)
        require(not stable["taa"] and taa["taa"], "Expected both TAA phases")
        require(stable["indexHash"] == taa["indexHash"], "Player changes between phases")
        report["views"][name] = dict(exrHashes=hashes, stable=stable, temporal=taa)
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
