"""Condense two cove_shore.mjs reports after checking the views are comparable."""
import argparse
import json
from pathlib import Path


def summary(paths):
    data = [json.loads(p.read_bytes()) for p in paths]
    keys = ("device", "width", "height", "profile", "backend", "raster", "demand", "samples", "steps", "travel")
    config = {k: data[0][k] for k in keys}
    if config != {k: data[1][k] for k in keys} or data[0]["source"] == data[1]["source"]:
        raise ValueError("Expected distinct builds with matching settings")
    runs = [r["trials"]["baseline"] for r in data]
    if runs[0]["budget"] != runs[1]["budget"]:
        raise ValueError("Different page budgets")
    report = dict(config, budget=runs[0]["budget"], sources=[r["source"] for r in data], views={})
    names = ("lagoon", "sunlit", "channel", "bay", "tour")
    for run in runs:
        if tuple(run["results"]) != names:
            raise ValueError("Expected the five views in release order")
    for name in names:
        views = [run["results"][name] for run in runs]
        frames = [[v["still"], *v["motion"]] for v in views]
        # Each track has a still, a separate warm start and one sample per step.
        if (len(frames[0]) != config["steps"] + 2
                or [x["camera"] for x in frames[0]] != [x["camera"] for x in frames[1]]):
            raise ValueError("Incomplete or unmatched cameras")
        row = report["views"][name] = {}
        for label, sequence, view in zip(("standard", "bounded"), frames, views):
            if any(f["limited"] or f["gpuBytes"] > report["budget"]["bytes"] for f in sequence):
                raise ValueError("Insufficient budget for the requested detail")
            if any(f["silhouette"]["unmatched"] for f in sequence):
                raise ValueError("Depth boundary mismatch on " + name)
            still = sequence[0]
            row[label] = dict(still=still["error"], stillTriangles=still["triangles"],
                              totalFetchedAtStill=still["fetched"], peakMotion=view["worst"]["peak"],
                              maxUnmatchedEdges=0, motionTriangles=sum(f["triangles"] for f in sequence[1:]),
                              peakGeometryBytes=max(f["gpuBytes"] for f in sequence))
    return report


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("reports", type=Path, nargs=2, metavar="file")
    args = cli.parse_args()
    print(json.dumps(summary(args.reports), indent=2, allow_nan=False))
