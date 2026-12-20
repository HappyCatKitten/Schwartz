"""Decode and validate the captured Lower Sector G-buffer, independently of display effects."""
import argparse
from hashlib import sha256
import gzip
import json
from pathlib import Path

import numpy as np
from PIL import Image


HERE = Path(__file__).resolve().parent
WIDTH, HEIGHT = 1920, 1080
VIEWS = ("street", "bridge")
SKY = np.float32(0.9999999)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def planes(raw, width=WIDTH, height=HEIGHT):
    """Three lossless RGBA8 attachments, followed by sampled float32 depth."""
    count = width * height
    require(len(raw) == count * 16, "Wrong readback length")
    colors = np.frombuffer(raw, np.uint8, count * 12).reshape(3, height, width, 4)
    depth = np.frombuffer(raw, "<f4", count, count * 12).reshape(height, width)
    require(np.isfinite(depth).all() and depth.min() >= 0 and depth.max() <= 1, "Invalid depth")
    return (*colors, depth)


def read(folder, name):
    """Return readback metadata, base+AO, normal+roughness+metal, actor metadata and device depth."""
    doc = json.loads((folder / f"{name}.json").read_text())
    require([doc["width"], doc["height"]] == [WIDTH, HEIGHT], "Expected 1080p")
    require(doc["name"] == name and doc["camera"] == VIEWS.index(name) + 1, "Wrong view")
    require(doc["backend"] == "webgpu" and doc["quality"] == 3 and doc["time"] == 0,
            "Expected Full WebGPU at t=0")
    require(doc["formats"] == ["rgba8unorm"] * 3 + ["depth24plus"], "Unexpected G-buffer")
    with gzip.open(folder / f"{name}-planes.gz", "rb") as f:
        raw = f.read(WIDTH * HEIGHT * 16 + 1)
    require(sha256(raw).hexdigest() == doc["hashes"]["planes"], "Raw G-buffer checksum failed")
    with Image.open(folder / f"{name}-final.png") as im:
        require(im.size == (WIDTH, HEIGHT) and im.mode == "RGBA", "Expected RGBA8 frame")
        require(sha256(im.tobytes()).hexdigest() == doc["hashes"]["rgba"], "Final RGBA checksum failed")
    return doc, *planes(raw)


def unpack_normals(rg):
    """Decode packNormal in web/gpu/frame.wgsl and permute Y-up XYZ into UE Z-up XYZ."""
    x = rg[..., 0].astype(np.float32) * (2 / 255) - 1
    y = rg[..., 1].astype(np.float32) * (2 / 255) - 1
    z = 1 - abs(x) - abs(y)
    t = np.maximum(0, -z)
    x -= np.where(x < 0, -t, t)
    y -= np.where(y < 0, -t, t)
    return np.stack((x, z, y), axis=-1) / np.sqrt(x*x+y*y+z*z)[..., None]


def linear_base(rgb):
    """Use the shader's own approximation to decode its sRGB colour bytes."""
    c = rgb[..., :3].astype(np.float32) / 255
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878)


def axes(pose):
    """Rows are UE camera forward, right, up, expressed in the Schwartz basis."""
    yaw, pitch = pose[3:5]
    sy, cy = np.sin(yaw), np.cos(yaw)
    sp, cp = np.sin(pitch), np.cos(pitch)
    return np.array([[sy*cp, sp, -cy*cp], [cy, 0, sy], [-sy*sp, cp, cy*sp]])


def normals_camera(normal_ue, pose):
    return normal_ue @ axes(pose)[:, [0, 2, 1]].astype(np.float32).T


def matrix(doc, name):
    result = np.array(doc[name], np.float64).reshape(4, 4).T
    require(np.isfinite(result).all(), "Invalid frame matrix")
    return result


def unproject(inv, x, y, z, w=WIDTH, h=HEIGHT):
    """Use the exact shader's inverse in double arithmetic. x and y are zero-based pixel indices."""
    ndc_x = 2 * (x + .5) / w - 1
    ndc_y = 1 - 2 * (y + .5) / h
    ndc_z = 2 * np.asarray(z, np.float64) - 1

    def apply(i):
        a, b, c, d = inv[i]
        return a * ndc_x + b * ndc_y + c * ndc_z + d

    return np.stack([apply(i) for i in range(3)], axis=-1) / apply(3)[..., None]


def metric_depth(doc, z):
    """Axial (view-space forward) and radial (eye-to-surface) distances in metres."""
    h, w = z.shape
    inv = matrix(doc, "world")
    forward = axes(doc["position"])[0]
    eye = doc["engineEye"]
    axial = np.zeros_like(z)
    radial = np.zeros_like(z)
    peak = 0.
    clip = matrix(doc, "clip")
    for start in range(0, h, 64):
        rows = slice(start, min(h, start+64))
        y, x = np.ogrid[rows, :w]
        part = z[rows]
        valid = part < SKY
        xyz = unproject(inv, x, y, part, w, h)
        delta = xyz - eye
        depth = delta @ forward
        dist = np.linalg.norm(delta, axis=-1)
        require(np.isfinite(dist[valid]).all() and (depth[valid] > 0).all(), "Invalid metric depths")
        axial[rows][valid] = depth[valid]
        radial[rows][valid] = dist[valid]
        # Independent check against the actual frame's forward projection.
        p = xyz @ clip[:3, :3].T + clip[:3, 3]
        divisor = xyz @ clip[3, :3] + clip[3, 3]
        dx = (1 + p[..., 0] / divisor) * w / 2 - x - .5
        dy = (1 - p[..., 1] / divisor) * h / 2 - y - .5
        peak = max(peak, float(np.hypot(dx, dy)[valid].max(initial=0)))
    return axial, radial, peak


def audit_pose(doc, expected):
    require(np.allclose(doc["position"], expected["schwartz"], rtol=0, atol=1e-8), "Camera mismatch")
    require(np.allclose(doc["engineEye"], expected["schwartz"][:3], rtol=0, atol=2e-6), "Eye mismatch")
    matrix_clip, inverse = matrix(doc, "clip"), matrix(doc, "world")
    require(np.allclose(matrix_clip @ inverse, np.eye(4), atol=5e-5), "Inconsistent frame matrices")
    xyz = np.array([a["schwartz_m"] for a in expected["projection"]["landmarks"]])
    original = np.array([a["source_px"] for a in expected["projection"]["landmarks"]])
    clip = xyz @ matrix_clip[:, :3].T + matrix_clip[:, 3]
    projected = (1 + clip[:, :2]/clip[:, 3:] * [1, -1]) * [WIDTH/2, HEIGHT/2]
    error = projected - original
    jitter = np.median(error, axis=0)
    peak = float(np.linalg.norm(error, axis=-1).max())
    residual = float(np.linalg.norm(error - jitter, axis=-1).max())
    require(peak < 1 and residual < .01, "Landmarks disagree with the original camera")
    if not doc["taa"]:
        require(peak < .01, "Non-zero shift with TAA disabled")
    return dict(count=len(original), maxErrorPixels=peak, offsetPixels=jitter.tolist(),
                maxOffsetCorrectedPixels=residual)


def analyse(folder, name, reference, preview=None, metrics=None):
    doc, base, packed, info, z = read(folder, name)
    check = audit_pose(doc, reference)
    valid = z < SKY
    ids = info[..., 0].astype(np.uint16) + info[..., 1].astype(np.uint16) * 256
    require(np.any(valid) and np.all(ids[valid] > 0), "No opaque actor metadata")
    normals = unpack_normals(packed)
    norm_error = float(np.abs(np.linalg.norm(normals[valid], axis=-1)-1).max())
    require(norm_error < 1.e-6, "Unexpected normal length")
    axial, radial, reprojection = metric_depth(doc, z)
    require(reprojection < .1, "Failed pixel round-trip")
    if metrics:
        metrics.mkdir(exist_ok=True, parents=True)
        for label, field in (("axial", axial), ("radial", radial)):
            blob = field.astype("<f4").tobytes()
            (metrics / f"{name}-{label}-m.f32.gz").write_bytes(gzip.compress(blob, mtime=0))
    if preview:
        preview.mkdir(exist_ok=True, parents=True)

        def save(key, arr):
            image = arr.copy()
            image[~valid] = 0
            Image.fromarray(image).save(preview / f"{name}-{key}.png")

        save("base", base[..., :3])
        save("normal", np.round((normals*.5+.5)*255).astype(np.uint8))
        save("mask", valid.astype(np.uint8)*255)
        save("depth", np.round(np.clip(np.log1p(axial) / np.log1p(100), 0, 1) * 255).astype(np.uint8))
    return dict(frame=doc, landmarks=check, visiblePixels=int(valid.sum()),
                actorCount=len(np.unique(ids[valid])), maxNormalLengthError=norm_error,
                maxReprojectionPixels=reprojection,
                axialM=np.quantile(axial[valid], [0, .5, 1]).tolist(),
                radialM=np.quantile(radial[valid], [0, .5, 1]).tolist(),
                sameRepeat={k: v == doc["repeat"][k] for k, v in doc["hashes"].items()}
                if "repeat" in doc else None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--inputs", type=Path, default=HERE / "lower-inputs.json")
    parser.add_argument("--previews", type=Path, help="PNG preview destination")
    parser.add_argument("--metrics", type=Path, help="Float32 distance destination")
    opt = parser.parse_args()
    expected = json.loads(opt.inputs.read_text())["cameras"]
    views = {name: analyse(opt.folder, name, expected[name], opt.previews, opt.metrics) for name in VIEWS}
    require(len({v["frame"]["indexHash"] for v in views.values()}) == 1, "Different player builds")
    result = dict(schema=1, scope="Opaque WebGPU geometry at the original 1080p poses. This measures "
                  "projection and repeatability. No cross-engine image or performance claim.",
                  depthSummary="min, median, max in metres over opaque pixels", views=views)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
