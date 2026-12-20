"""Check both Lower Sector camera sweeps against every cooked triangle."""
import argparse
import json
import math
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

import route
from lower_inputs import SIZE, digest, project, require, row_basis, sc_projection, stage

RADIUS_M = 0.27
NEAR_M = 0.115


def dot(u, v):
    return np.einsum("ij,ij->i", u, v)


def ratio(num, den):
    return np.divide(num, den, out=np.zeros_like(num), where=den != 0)


def distance(points, triangles):
    """Minimum distances including degenerate edges."""
    a, b, c = np.moveaxis(triangles, 1, 0)
    n = np.cross(b - a, c - a)
    nn = dot(n, n)
    inside = nn > 0
    outside = np.full(len(a), np.inf)
    for p, q in ((a, b), (b, c), (c, a)):
        d, w = q - p, points - p
        inside &= dot(np.cross(d, w), n) >= 0
        t = ratio(dot(w, d), dot(d, d)).clip(0, 1)
        off = w - t[:, None] * d
        outside = np.minimum(outside, dot(off, off))
    return np.sqrt(np.where(inside, ratio(dot(n, points - a)**2, nn), outside))


def clearance(poses, tris, labels, radius=RADIUS_M):
    """Certify the whole near-plane path between adjacent frames, excluding cuts."""
    pos = np.array([s["camera"][:3] for s in poses], np.float32).astype(float)
    prev = np.roll(pos, 1, 0)
    cut = [i for i, s in enumerate(poses) if s["cut"]]
    prev[cut] = pos[cut]
    mid = (prev + pos) * 0.5
    half = np.linalg.norm(pos - mid, axis=1)
    lo, hi = tris.min(axis=1), tris.max(axis=1)
    frame_min = np.full(len(mid), radius)
    actor = np.zeros(len(mid), np.int32)
    tree = cKDTree(mid)
    order = np.arange(len(tris))
    for k in range(0, len(tris), 8192):
        subset = order[k:k + 8192]
        bounds = np.linalg.norm(hi[subset] - lo[subset], axis=1) * 0.5 + radius + half.max()
        hit = tree.query_ball_point((hi[subset] + lo[subset]) * 0.5, bounds)
        have = np.flatnonzero([len(xs) for xs in hit])
        if not len(have):
            continue
        ii = np.repeat(subset[have], [len(hit[i]) for i in have])
        frames = np.concatenate(hit[have]).astype(np.int32)
        tol = (radius + half[frames])[:, None]
        good = ((mid[frames] + tol >= lo[ii]) & (mid[frames] - tol <= hi[ii])).all(1)
        frames, ii = frames[good], ii[good]
        margin = distance(mid[frames], tris[ii]) - half[frames]
        for j in np.flatnonzero(margin < radius):
            i = frames[j]
            if margin[j] < frame_min[i]:
                frame_min[i] = margin[j]
                actor[i] = labels[ii[j]]
    return frame_min, actor


def visible(poses, tris):
    """Direct line of sight to the lamp fixture in every frame it burns."""
    active = np.array([x["light"] > 0 for x in poses])
    if not active.any():
        return np.empty(0, dtype=np.int64)
    starts = np.array([s["camera"][:3] for s in poses], np.float32).astype(float)[active]
    source = np.asarray(route.LAMP)
    lo = np.minimum(starts.min(0), source)
    hi = np.maximum(starts.max(0), source)
    close = ((tris.max(1) >= lo) & (tris.min(1) <= hi)).all(axis=1)
    a, b, c = np.moveaxis(tris[close], 1, 0)
    e, f = b - a, c - a
    s = source - a
    q = np.cross(s, e)
    blocked = []
    for eye in starts:
        d = np.broadcast_to(eye - source, e.shape)
        h = np.cross(d, f)
        det = dot(e, h)
        u = ratio(dot(h, s), det)
        v = ratio(dot(d, q), det)
        t = ratio(dot(f, q), det)
        hits = (np.abs(det) > 1e-10) & (u >= 0) & (v >= 0) & (u + v <= 1) & (t > 1e-6) & (t < 1)
        blocked.append(hits.any())
    return np.flatnonzero(active)[np.array(blocked)]

def check(name, poses, tris, labels):
    camera = np.array([s["camera"] for s in poses], np.float32).astype(float)
    require(np.isfinite(camera).all(), "Invalid camera")
    continuous = ~np.array([s["cut"] for s in poses[1:]], dtype=bool)
    motion = np.diff(camera, axis=0)[continuous]
    speed = np.linalg.norm(motion[:, :3], axis=1) * route.FPS
    spin = np.degrees(np.linalg.norm(motion[:, 3:5], axis=1)) * route.FPS
    near_height = math.tan(math.radians(camera[:, 5].max()) / 2) * NEAR_M
    near_corner = math.hypot(NEAR_M, near_height, near_height * SIZE[0] / SIZE[1])
    require(near_corner < RADIUS_M, "Near plane exceeds the clearance radius")
    bounds, actors = clearance(poses, tris, labels)
    for i in np.flatnonzero(bounds < RADIUS_M):
        raise ValueError(f"{name} frame {i} too close to actor {actors[i]} ({bounds[i]:.5f} m)")
    active = np.flatnonzero([s["light"] > 0 for s in poses])
    require(len(active), "No lamp event")
    blocked = visible(poses, tris)
    require(not len(blocked), f"Lamp occluded on {name} at {blocked[:5]}")
    pixels = []
    for frame in active:
        xy, z = project(np.array([route.LAMP]), sc_projection(camera[frame]))
        require(z[0] > NEAR_M and (xy >= 0).all() and (xy < SIZE).all(),
                f"Lamp outside {name} view at {frame}")
        pixels.append(xy[0])
    return dict(cuts=[i for i, s in enumerate(poses) if s["cut"]],
                peak_m_s=round(speed.max(), 5), peak_yaw_pitch_deg_s=round(spin.max(), 5),
                length_m=round(speed.sum() / route.FPS, 5), near_corner_m=round(near_corner, 6),
                lamp_frames=len(active), blocked_frames=len(blocked),
                lamp_bounds_px=np.round([np.min(pixels, 0), np.max(pixels, 0)], 2).tolist())


def audit(root):
    scene = root / "stage.scw"
    meta = json.loads((root / "meta.json").read_text())
    _, rows, tables = stage(scene)
    count = meta["actors"]
    require(count > 0 and all(r[1] >= 100 for r in rows[:count])
            and all(r[1] < 100 for r in rows[count:]), "Unexpected actor layout")
    geometry = []
    for row in rows[:count]:
        verts, faces = tables[int(row[1])]
        v = verts[:, :3].astype(float) * row[9:12]
        geometry.append((v @ row_basis(row).T + row[3:6])[faces])
    tris = np.concatenate(geometry)
    labels = np.repeat(rows[:count, 0].astype(int), [len(g) for g in geometry])
    result = dict(stage_sha256=digest(scene), actors=count, triangles=len(tris),
                  frames=route.FRAMES, fps=route.FPS, near_m=NEAR_M,
                  certified_clearance_m=RADIUS_M, projection_px=SIZE.tolist(), routes={})
    for k, name in enumerate(("street", "bridge")):
        poses = [route.sample(i, name) for i in range(route.FRAMES)]
        require(poses[0]["camera"] == meta["cameras"][k], "Unexpected first camera")
        result["routes"][name] = check(name, poses, tris, labels)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cooked", type=Path, help="directory with stage.scw and meta.json")
    print(json.dumps(audit(parser.parse_args().cooked), indent=2, allow_nan=False))
