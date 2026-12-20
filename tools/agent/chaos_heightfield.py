"""Cook one imported Unreal Landscape as a local Y-up heightfield."""

import math

import numpy as np

MAX_SAMPLES = 1_000_000


def _resolution(x, z):
    """Recover spacing from the retained rectangular grid in older bundles."""
    axes = np.unique(x), np.unique(z)
    width, depth = map(len, axes)
    if len(x) == width * depth:
        return width, depth
    if min(width, depth) < 7 or len(x) != (width - 2) * (depth - 2) + 4:
        raise ValueError("Expected a complete Landscape grid or a flat outer band")
    return tuple(
        1 + round(float((axis[-1] - axis[0]) * (len(axis) - 3) / (axis[-2] - axis[1])))
        for axis in axes
    )


def _axis(values, size):
    lo = float(values.min())
    step = (float(values.max()) - lo) / (size - 1)
    if not math.isfinite(step) or step <= 0:
        raise ValueError("Landscape needs positive sample spacing")
    cells = (values - lo) / step
    nearest = np.rint(cells)
    # glTF stores positions in float32. Allow rounding at the far end of
    # large grids without accepting an ambiguous half-cell displacement.
    tolerance = min(0.125, size * 3 * np.finfo(np.float32).eps)
    if np.max(np.abs(cells - nearest)) > tolerance:
        raise ValueError("Expected uniformly spaced Landscape vertices")
    return lo, step, nearest.astype(np.intp)


def _heights(x, z, y, width, depth):
    slots = z * width + x
    total = width * depth
    if len(y) > total or np.bincount(slots, minlength=total).max() > 1:
        raise ValueError("Duplicate Landscape grid positions")
    grid = np.empty(total)
    if len(y) != total:
        # unreal_landscape.write_landscape retains only four corners of a
        # constant outer band. Restore it, including its nonzero base height.
        corner = ((x == 0) | (x == width - 1)) & ((z == 0) | (z == depth - 1))
        if corner.sum() != 4 or np.ptp(y[corner]) != 0:
            raise ValueError("Incomplete Landscape grid or non-flat outer band")
        base = y[corner][0]
        if len(y) > 4:
            u, v, h = x[~corner], z[~corner], y[~corner]
            left, right, top, bottom = u.min(), u.max(), v.min(), v.max()
            edge = (u == left) | (u == right) | (v == top) | (v == bottom)
            if (
                left == 0
                or right == width - 1
                or top == 0
                or bottom == depth - 1
                or min(right - left, bottom - top) < 4
                or (right - left + 1) * (bottom - top + 1) != len(h)
                or np.any(h[edge] != base)
            ):
                raise ValueError("Incomplete Landscape patch or non-flat seam")
        grid.fill(base)
    grid[slots] = y
    return grid


def heightfield(mesh, transform, resolution=None):
    """Serialize scaled samples along X, with rows in increasing local Z."""
    vertices = np.asarray(mesh)
    placement = np.asarray(transform, dtype=float)
    if (
        vertices.ndim != 2
        or vertices.shape[1] < 3
        or not 4 <= len(vertices) <= MAX_SAMPLES
        or not np.isfinite(vertices[:, :3]).all()
    ):
        raise ValueError("Expected 4 to 1,000,000 finite Landscape vertices")
    if (
        placement.ndim != 1
        or len(placement) < 12
        or not np.isfinite(placement[3:12]).all()
        or max(abs(placement[6]), abs(placement[8])) > 1e-4
        or np.min(placement[9:12]) <= 0
    ):
        raise ValueError(
            "Landscape collision requires positive scale and yaw-only rotation"
        )
    x, y, z = vertices[:, :3].astype(float).T
    if resolution is None:
        resolution = _resolution(x, z)
    if (
        not isinstance(resolution, (tuple, list))
        or len(resolution) != 2
        or any(type(n) is not int or n < 2 for n in resolution)
        or resolution[0] * resolution[1] > MAX_SAMPLES
    ):
        raise ValueError(
            "Landscape resolution needs 2 or more samples per axis and at most 1,000,000 total"
        )
    width, depth = resolution
    x0, dx, cols = _axis(x, width)
    z0, dz, rows = _axis(z, depth)
    sx, sy, sz = placement[9:12]
    heights = _heights(cols, rows, y, width, depth) * sy
    yaw = math.radians(placement[7])
    c, s = math.cos(yaw), math.sin(yaw)
    ox, oy, oz = placement[3:6]
    ox += c * x0 * sx + s * z0 * sz
    oz += c * z0 * sz - s * x0 * sx
    # Keep a bad scene from reaching the stricter WASM installation step.
    if (
        not all(1e-6 <= step <= 1e6 for step in (dx * sx, dz * sz))
        or max(abs(ox), abs(oy), abs(oz)) > 1e6
        or not np.all(np.abs(heights) <= 1e6)
    ):
        raise ValueError("Landscape exceeds the runtime spacing or position bounds")
    return [
        width,
        depth,
        float(ox),
        float(oy),
        float(oz),
        float(dx * sx),
        float(dz * sz),
        yaw,
        *heights.tolist(),
    ]


def cook(config, world, metadata):
    """Resolve the same mesh and instance transform used by the renderer."""
    if (
        not isinstance(config, dict)
        or not isinstance(config.get("actor"), str)
        or not config["actor"]
    ):
        raise ValueError("Landscape collision needs an actor name")
    matches = [meta for meta in metadata if meta["name"] == config["actor"]]
    if len(matches) != 1 or matches[0]["count"] != 1:
        raise ValueError("Landscape collision needs one actor with one original mesh")
    placement = world.items[matches[0]["first"]]
    for slot, vertices, _ in world.meshes.values():
        if slot == placement[1]:
            return heightfield(vertices, placement, config.get("resolution"))
    raise ValueError("Missing Landscape collision mesh")
