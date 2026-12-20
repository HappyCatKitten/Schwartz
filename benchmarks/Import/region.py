"""Compare an ordinary export and the same map with an editor region selected."""
import argparse
from pathlib import Path
import json

import numpy as np

from ocean_geometry import AXIS, glb, read, require, source_world


def shapes(folder):
    source = read(folder/"scene.json")
    library = {}
    triangles = {}
    for key, mesh in source["meshes"].items():
        path = (folder/mesh["file"]).resolve(strict=True)
        require(path.is_relative_to(folder.resolve()), "Expected local export data")
        sections = glb(path).values()
        library[key] = np.concatenate([s["POSITION"][s["indices"]] for s in sections])
    for actor in source["actors"]:
        if "mesh" not in actor:
            continue
        name = actor["name"]
        require(name not in triangles, "Duplicate component ID")
        local = library[actor["mesh"]]
        triangles[name] = source_world(local[..., AXIS]*100, actor)
    return source, triangles


def receipt(source, triangles):
    audit = source["source"]["partition"]
    data = dict(descriptors=audit["saved"], runtime=audit["runtime"], requested=audit["requested"],
                observed=audit["observed"], absent=audit["unobserved"], outside=audit["outside"],
                missing=[row["name"].split("_UAID")[0] for row in audit["missing_sample"]],
                placements=len(source["actors"]), meshes=len(source["meshes"]),
                instances=len(triangles), triangles=sum(len(t) for t in triangles.values()))
    require(data["requested"]+data["outside"] == data["runtime"], "Missing coverage")
    require(data["absent"]+data["observed"] == data["requested"], "Wrong descriptor count")
    return data


def compare(whole, part):
    original, all_meshes = shapes(whole)
    selected, selected_meshes = shapes(part)
    require(original["source"]["map"] == selected["source"]["map"], "Different source maps")
    require(original["source"]["partition"]["region_cm"] is None, "Need a full reference")
    box = selected["source"]["partition"]["region_cm"]
    require(box and len(box)==6, "Missing region")
    bounds = np.array(box, dtype=float).reshape(2,3)[:,AXIS]/100
    retained = set(selected_meshes)
    require(retained and retained < set(all_meshes), "Expected a strict subset")
    error = 0.
    excluded = 0
    records = []
    for key, triangles in all_meshes.items():
        low, high = triangles.min(axis=(0,1)), triangles.max(axis=(0,1))
        overlap = bool(np.all((low<=bounds[1]) & (high>=bounds[0])))
        if key in retained:
            err = float(np.abs(triangles-selected_meshes[key]).max())
            require(err < .00001, "Selected geometry or transform changed")
            error = max(error, err)
        elif overlap:
            excluded += 1
        records.append(dict(retained=key in retained, triangles=triangles.round(5).tolist()))
    require(not excluded, "Region excluded overlapping mesh bounds")
    result = dict(map=original["source"]["map"], editor=original["source"]["engine"],
                  regionCM=box, full=receipt(original, all_meshes), region=receipt(selected, selected_meshes),
                  omittedIntersections=excluded, maximumRetainedPositionErrorM=error)
    return result, dict(bounds=bounds.tolist(), objects=records)


if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("whole", type=Path)
    p.add_argument("region", type=Path)
    p.add_argument("--diagram", type=Path, help="Local scratch to render the coverage diagram")
    args=p.parse_args()
    result, diagram=compare(args.whole,args.region)
    if args.diagram:
        args.diagram.write_text(json.dumps(diagram, allow_nan=False))
    print(json.dumps(result, indent=2))
