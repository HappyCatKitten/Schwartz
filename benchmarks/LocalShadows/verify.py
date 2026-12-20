"""Audit all report inputs and outputs, then summarize corrected right-edge metrics."""
from hashlib import sha256
import json
from pathlib import Path
from statistics import mean
import sys


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def summarize(site, folders):
    runs = []
    for folder in folders:
        result = json.loads((folder/"motion.json").read_text())
        assert result["hardware"] and result["size"] == [1280,720]
        assert set(result["variants"]) == {"webgpu","webgl2"}
        stats = {}
        for backend, pair in result["variants"].items():
            stats[backend] = {}
            for phase, s in pair.items():
                assert s["sha256"] == digest(site/(phase+".mjs"))
                curve = s["curve"]
                assert len(curve) == 7
                widths = []
                errors = []
                regressions = []
                for item in curve:
                    d = item["distance"]
                    ideal = .8 * 1.06 * d / (3.25 - d)
                    assert abs(ideal - item["expected"]) < 1e-8
                    assert item["components"] == 1
                    errors.append(abs(item["observed"] - ideal))
                    widths.append(item["observed"])
                    data = item["profile"]
                    first = data.index(min(data))
                    regressions.append(max(0,max(a-b for a,b in zip(data[first:],data[first+1:]))))
                assert all(a < b for a,b in zip(widths,widths[1:]))
                assert {r["name"] for r in s["captures"]} == {"point","spot","panel"}
                for i, t in enumerate(s["captures"]):
                    assert t["camera"] == pair["before"]["captures"][i]["camera"]
                    assert t["hash"] == digest(folder/f'{backend}-{phase}-{t["name"]}.png')
                    if phase == "after":
                        assert t["hash"] != pair["before"]["captures"][i]["hash"]
                if phase == "after":
                    assert [row["face"] for row in s["faces"]] == list(range(6))
                    assert all(row["open"] > .5 and row["closed"] == 0 for row in s["faces"])
                    for name in ("seam","spot"):
                        checks=s["checks"][name]
                        assert len(checks) == 3 and all(x["lit"]>.2 and x["shaded"]==0 for x in checks)
                    assert s["checks"]["spotControl"]["outside"] == 0
                    assert s["checks"]["spotControl"]["disabled"] > .2
                    if backend == "webgpu":
                        assert s["checks"]["grid"]["sources"] == 41
                    assert [x["budget"] for x in s["budget"]] == [16,8,7,6,5,4,1,0,9,16]
                    for row in s["budget"]:
                        assert row["resident"] == row["points"]*6 + row["spots"] + row["panels"]
                        assert row["refreshed"] <= row["resident"] <= row["budget"]
                        assert row["storage"] == (row["budget"]+3)//4*4
                stats[backend][phase] = {
                    "adapter":s["adapter"],
                    "sdk_bytes":(site/(phase+".mjs")).stat().st_size,
                    "receiver_mm_per_pixel":1000/s["scale"],
                    "mean_abs_width_error_mm":1000*mean(errors),
                    "max_abs_width_error_mm":1000*max(errors),
                    "max_reverse_step_on_rising_edge_per_mille":round(1000*max(regressions)),
                    "distances_m":[p["distance"] for p in curve],
                    "expected_widths_m":[p["expected"] for p in curve],
                    "measured_widths_m":widths,
                }
        runs.append((digest(folder/"motion.json"),stats))
    assert runs and all(item == runs[0] for item in runs)
    return {
        "paired_repetitions_per_backend":len(runs),
        "fresh_browser_launches":4*len(runs),
        "verified_pngs":12*len(runs),
        "motion_sha256":runs[0][0],
        "metrics":runs[0][1],
    }


if __name__ == "__main__":
    print(json.dumps(summarize(Path(sys.argv[1]),[Path(p) for p in sys.argv[2:]]),indent=2))
