"""Cross-check a delayed hardware run against the same CPU admission route."""
import json
from pathlib import Path
import sys


def check(ok, label):
    if not ok:
        raise ValueError(label)


def compare(cpu, gpu):
    check(cpu["mode"] == "headless" and gpu["mode"] != "headless", "Expected CPU then hardware results")
    check(cpu["inputs"] == gpu["inputs"], "Input mismatch")
    out = {k: gpu[k] for k in ("width", "height")}
    out["device"] = gpu["results"]["after"]["device"]
    out["errorAgainstSameFrame"] = gpu["error"]
    out["runs"] = {}
    check(gpu["error"]["before-delayed"]["changed"] > 1024, "Insensitive camera")
    for run in ("before", "after", "control"):
        a, b = [report["results"][run] for report in (cpu, gpu)]
        for field in ("delayed", "recovered", "returned"):
            for key in ("triangles", "geometry", "tiles", "fallbacks", "pending"):
                check(a[field][key] == b[field][key], f"Different {run} {field} {key}")
        d, w = b["delivery"], b["jobs"]
        check(w["workerPages"] > 0 and w["workerMeshes"] > 0 and w["fallbackReads"] == 0,
              "Expected delivery workers")
        check(not d["failed"] and not d["inFlight"] and b["cancelledDemand"] > 0, "Failed return")
        check(b["frames"] == gpu["results"]["control"]["frames"], "Unequal route length")
        check(not b["returned"]["pending"] and b["returned"]["triangles"] == 24576, "Incomplete recovery")
        if run == "after":
            check(d["used"] and d["retried"] == b["misses"] == 1, "Missing recovery evidence")
        for phase in ("delayed", "recovered"):
            key = f"{run}-{phase}"
            if run != "control" and key != "before-delayed":
                check(gpu["error"][key]["peak"] == 0, key)
        out["runs"][run] = {
            "frames": b["frames"], "delayed": b["delayed"], "recovered": b["recovered"],
            "received": d["received"], "responses": b["responses"], "usedPrefetch": d["used"],
            "peakCache": d["peakBytes"], "cancelled": d["cancelled"], "retried": d["retried"],
            "workerRanges": w["workerPages"], "workerMeshes": w["workerMeshes"],
            "fallbackReads": w["fallbackReads"],
        }
    return out


if __name__ == "__main__":
    reports = [json.loads((Path(d) / "results.json").read_bytes()) for d in sys.argv[1:]]
    print(json.dumps(compare(*reports), indent=2))
