"""Verify isolated material changes on paired, native captures using compare_buffers' own depth mask."""
from argparse import ArgumentParser
import json
from pathlib import Path
import numpy as np
from PIL import Image

import compare_buffers as b
from lower_buffers import linear_base, read, require, metric_depth


def counts(values, key, mask):
    valid = values[mask]
    return dict(pixels=int(valid.size), outliers=int((valid >= .1).sum()),
                **{key: float(valid.mean(dtype=np.float64)) if valid.size else None})


def probe(args, camera, name, frame):
    before = read(args.before, name)
    after = read(args.after, name)
    for data in (before, after):
        require(not data[0]["taa"], "Expected stable captures")
        b.audit_pose(data[0], camera)
    require(before[0]["world"] == after[0]["world"], "Projections differ")
    d, rgb0, n0, info0, z0 = before
    d1, rgb1, n1, info1, z1 = after
    identical = {"distance": np.array_equal(z0, z1), "normalRoughMetal": np.array_equal(n0, n1),
                 "ao": np.array_equal(rgb0[..., 3], rgb1[..., 3]), "actorGlow": np.array_equal(info0[..., :3], info1[..., :3])}
    require(all(identical.values()), "Non-colour channels changed: " + str(identical))
    reclassified = info0[..., 3] != info1[..., 3]
    newcode = info1[..., 3][reclassified]
    require(not info0[..., 3][reclassified].any() and np.all((newcode >= 195) & (newcode <= 254)),
            "A class or motion record changed")
    actors = json.loads(args.actors.read_text())
    ids = info0[..., 0].astype(int) + 256*info0[..., 1].astype(int)
    z = b.load_exr(args.ue / f"ScreenShot{frame:05d}_SceneDepthWorldUnits.exr")[..., 0].copy()
    base = b.load_exr(args.ue / f"ScreenShot{frame:05d}_BaseColor.exr")
    _, radial, error = metric_depth(d, z0)
    require(error < .1, "Projection error")
    _, same, coverage = b.masks(radial, z)
    # Rank by the affected pixels, independently of the size or identity of the asset.
    changed = np.any(rgb0[..., :3] != rgb1[..., :3], axis=-1)
    weights = np.bincount(ids[changed & same], minlength=len(actors)+1)
    leaders = [int(i) for i in np.argsort(-weights, kind="stable") if 0 < i <= len(actors) and weights[i]][:8]
    result = dict(coverage=coverage, invariant=identical, encodedPixels=int(newcode.size),
                  changedBasePixels=int(changed.sum()), poses={})
    for key, raw, doc in (("before", rgb0, d), ("after", rgb1, d1)):
        colour = linear_base(raw)
        err = b.errors("base", colour, base)
        row = dict(indexHash=doc["indexHash"], planesHash=doc["hashes"]["planes"],
                   coincident=b.measure(colour, base, err, same),
                   outliers=b.worst(ids, same & (err >= .1), actors, 6), emitters={})
        row["largeErrors"] = int((same & (err >= .1)).sum())
        for i in leaders:
            mask = same & (ids == i)
            row["emitters"][actors[i-1][1]] = counts(err, "linearAbsoluteMean", mask)
        result["poses"][key] = row
        if args.previews:
            preview = np.clip(b.to_preview("base", colour), 0, 1)
            preview[z0 >= b.SKY] = 0.
            Image.fromarray(np.rint(preview * 255).astype(np.uint8)).save(args.previews / f"{name}-{key}-base.png")
    return result


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--before", required=True, type=Path)
    parser.add_argument("--after", required=True, type=Path)
    parser.add_argument("--ue", required=True, type=Path)
    parser.add_argument("--actors", required=True, type=Path)
    parser.add_argument("--inputs", required=True, type=Path)
    parser.add_argument("--previews", type=Path)
    args = parser.parse_args()
    if args.previews:
        args.previews.mkdir(exist_ok=True, parents=True)
    inputs = json.loads(args.inputs.read_text())
    result = dict(scope="Linear RGB errors on common opaque surfaces, no jitter, no offsets. Outliers >= 0.1.",
                  views={name: probe(args, inputs["cameras"][name], name, i) for i, name in enumerate(b.VIEWS)})
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
