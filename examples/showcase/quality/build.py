"""Generate the live quality tracker from recorded evidence and the existing gallery."""
import argparse
import base64
import hashlib
import html
import json
import math
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
GITHUB = "https://github.com/HappyCatKitten/Schwartz/"
SRC = GITHUB + "blob/main/"
LIVE = "https://happycatkitten.github.io/Schwartz/"
EPIC = "https://dev.epicgames.com/documentation/en-us/unreal-engine/"
VIEWS = ("street", "bridge")
STATES = ("Local", "Testing", "Verified", "Limited", "Planned")


def read(name):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


def link(label, url):
    return f'<a href="{html.escape(url)}" target="_blank" rel="noopener">{html.escape(label)}</a>'


def shrink(path):
    return path.replace("/README.md", " results").split("/")[-1].removesuffix(".md").replace("_", " ").capitalize()


def assets(site, raw):
    dest = site / "media"
    dest.mkdir(parents=True, exist_ok=True)
    for view in VIEWS:
        for label, key in (("UE", "ue"), ("Schwartz", "sc")):
            source = raw / f"{label} {view.title()}.png"
            target = dest / f"quality-01-{view}-{key}.webp"
            subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-y", "-i", source,
                            "-frames:v", "1", "-c:v", "libwebp", "-q:v", "97",
                            "-compression_level", "5", target], check=True)


def validate(plan, progress):
    ids = {t["id"] for g in plan["groups"] for t in g["tasks"]}
    if ids != {f"{i:02}.{j}" for i in range(1,14) for j in range(1,6)}:
        raise ValueError("Check task numbering")
    for key, row in progress["items"].items():
        if key not in ids or row["state"] not in STATES:
            raise ValueError(f"Unknown task or status for {key}")
        if row["state"] == "Verified" and not row.get("path"):
            raise ValueError(f"Missing evidence for {key}")
        if row.get("path"):
            f = (REPO / row["path"]).resolve()
            if not f.is_file() or not f.is_relative_to(REPO):
                raise ValueError(f"Invalid evidence path for {key}")
    pair_ids = [pair["id"] for pair in progress["pairs"]]
    if len(set(pair_ids)) != len(pair_ids) or not all(re.fullmatch(r"[a-z0-9-]+", k) for k in pair_ids):
        raise ValueError("Invalid or duplicate comparison")
    for record in progress["items"].values():
        if "pair" in record and record["pair"] not in pair_ids:
            raise ValueError("Missing linked comparison")
    for pair in progress["pairs"]:
        for metric in pair.get("stats", []):
            values = metric.get("values", [])
            digits = metric.get("digits", 0)
            if (not metric.get("name") or type(digits) is not int or not 0 <= digits <= 6 or
                    not isinstance(values, list) or len(values) != 2 or
                    not all(type(v) in (int, float) and math.isfinite(v) and v >= 0 for v in values)):
                raise ValueError(f"Invalid measurement in {pair['id']}")
        for part in pair.get("details", []):
            if (not isinstance(part, list) or len(part) != 4 or
                    not isinstance(part[0], str) or not part[0] or
                    not all(type(v) in (float, int) and 0 <= v <= 100 for v in part[1:]) or
                    not 1 < part[3] <= 12):
                raise ValueError(f"Bad close-up in {pair['id']}")
        if "film" in pair:
            frames = pair.get("frames", 1200)
            if (not re.fullmatch(r"[a-z0-9-]+", pair["film"]) or
                    type(frames) is not int or frames < 2 or not all(
                        type(pair.get(k)) is int and 0 <= pair[k] < frames for k in ("lamp", "cut"))):
                raise ValueError("Invalid comparison film")
            continue
        for side in ("a", "b"):
            if not re.fullmatch(r"[a-z0-9-]+", pair[side]):
                raise ValueError(f"Invalid comparison filename {side}")


def task_scope(group, key):
    """Distinguish reusable code from evidence for a particular scene."""
    if group == "01" or key in {"03.3", "05.5", "06.5", "09.5", "11.5", "12.4"}:
        return "Benchmark"
    if group == "13":
        return "Release"
    if group == "02" or key == "03.2":
        return "Importer"
    if key in {"05.1", "11.4"}:
        return "Scene"
    return "Engine"


def stages(plan, progress):
    content, checklist = [], ["# Schwartz rendering quality", "", progress["latest"], "",
                              f"[Live comparisons]({LIVE}extras/quality.html#pair)", ""]
    for g in plan["groups"]:
        num = g["number"]
        checklist += [f'## {num} · {g["head"]}', "", g["description"], ""]
        rows, states = [], []
        for t in g["tasks"]:
            rec = progress["items"].get(t["id"], {})
            state = rec.get("state", "Planned")
            states.append(state)
            checked = "x" if state == "Verified" else " "
            checklist += [f'- [{checked}] **{t["id"]} {t["name"]}** · {state}', f'  - {t["action"]}',
                          f'  - Pass when — {t["test"]}']
            observation = ""
            if rec:
                note = rec["note"]
                proof = SRC + rec["path"] if rec.get("path") else None
                more = link("Evidence", proof) if proof else ""
                if rec.get("pair"):
                    more += f' <a href="#pair/{rec["pair"]}">Compare</a>'
                observation = f'<p class="proofnote {state.lower()}"><b>{state}</b> {html.escape(note)} {more}</p>'
                checklist.append(f'  - {note}' + (f' [Evidence]({proof})' if proof else ''))
            scope = task_scope(num, t["id"])
            rows.append(f"""<div class="task" id="task-{t['id']}"><a href="#task-{t['id']}" class="code">{t['id']}</a>
<div><h4>{html.escape(t['name'])} <small class="scope">{scope}</small></h4><p>{html.escape(t['action'])}</p>
<p class="pass"><b>Pass</b> {html.escape(t['test'])}</p>{observation}</div></div>""")
        status = "Verified" if all(s == "Verified" for s in states) else (
            "Testing" if "Testing" in states or "Verified" in states else (
                "Limited" if "Limited" in states else "Local" if "Local" in states else "Planned"))
        evidence = "".join(link(shrink(f), SRC + f) for f in g["files"])
        for k in plan["labels"][str(int(num))]:
            title, path = plan["refs"][k]
            evidence += link("Epic · " + title, EPIC + path)
        content.append(f"""<details class="stage" data-areas="{' '.join(g['tags'])}" id="step-{num}">
<summary><span class="num">{num}</span><div class="stageheading"><h3>{html.escape(g['head'])}</h3>
<small>{html.escape(g['scene'])}</small></div><span class="state {status}">{status}</span><span class="sign"></span></summary>
<div class="body"><p class="intent">{html.escape(g['description'])}</p>{''.join(rows)}
<div class="links">{evidence}</div></div></details>""")
        checklist.append("")
    return "".join(content), "\n".join(checklist)


def performance():
    """Package verified timing series only. Keep the standalone page offline-capable."""
    source = REPO / "benchmarks/Parity"

    def data(name):
        return json.loads((source / name).read_bytes())

    def require(ok, label):
        if not ok:
            raise ValueError(f"Inconsistent benchmark data in {label}")

    def trace(samples, stats, unit):
        require(len(samples) == 1200 // unit and all(math.isfinite(x) and x >= 0 for x in samples),
                "timing series")
        return dict(median=stats["median"], p95=stats["p95"], worst=max(samples),
                    samples=samples)

    def top(rows):
        ranked = sorted(rows, key=lambda row: row[1]["median"], reverse=True)[:6]
        return [[name, row["median"], row["p95"]] for name, row in ranked]

    host = data("browser-host.json")
    samples = {row["file"]: row for row in host["samples"]}
    results = {}
    for route in VIEWS:
        ue = data(f"{route}-ue-timing.json")
        gpu = data(f"{route}-passes.json")
        require(ue["interval"]["rows"] == ue["frameMs"]["reported"] == 1200 and
                ue["frameMs"]["hzTarget"] == 60 and not ue["warnings"], route)
        require(gpu["route"] == route and gpu["controlMatched"] and gpu["timestamps"]["active"]
                and gpu["start"] == 0 and gpu["stop"] == 1200, route)
        counts, groups = gpu["passData"]["count"], gpu["passData"]["groups"]
        require(counts["frames"] == 1200 and all(g["missingTimestamps"] == 0 for g in groups), route)
        runs, memory = {}, []
        for mode in ("queued", "raf"):
            name = f"{route}-{mode}.json"
            run = runs[mode] = data(name)
            meta, observation = run["meta"], samples[name]
            require(hashlib.sha256((source / name).read_bytes()).hexdigest() == observation["rawSHA256"], name)
            require(run["verifiedFrames"] == meta["frames"] == 1200 and meta["fps"] == 60 and
                    meta["name"] == route and meta["size"] == [1920, 1080] and meta["quality"] == 3 and
                    meta["backend"] == "webgpu" and run["mode"] == mode and not run["headed"] and
                    run["canvasAttached"] == (mode == "raf") and all(meta[key] == gpu[key]
                    for key in ("indexSha256", "routeSha256", "adapter", "browser", "quality", "taa")), name)
            memory.append(observation["minimumAvailableGiB"])
        queued, raf = runs["queued"], runs["raf"]
        require(queued["batchSize"] == 8 and
                all(first == i*8 and n == 8 for i, (first, n, *_) in enumerate(queued["batches"])), route)
        avg = [(done-start)/n for _, n, start, _, done in queued["batches"]]
        q, r, frame = queued["summary"], raf["summary"], ue["frameMs"]
        results[route] = {
            "queued": dict(trace(avg, q["batchMeanMsPerFrame"], 8),
                           rate=q["queuedFramesPerSecond"], mean=q["queuedMsPerFrame"]),
            "raf": dict(trace(raf["callbackIntervalsMs"], r["callbackIntervalMs"], 1),
                        rate=r["callbackHz"], stalls=r["callbackIntervalsAbove50Ms"]),
            "ue": dict(trace(ue["traceMs"]["FrameTime"], frame, 1),
                       rate=frame["throughputFps"], over=frame["overBudget"]),
            "webPasses": top((g["label"], g["activeFrameMs"]) for g in groups),
            "ueScopes": top((k.removeprefix("GPU/"), v) for k, v in ue["gpuMs"].items()),
            "webCounts": counts, "gpuMedian": ue["timersMs"]["GPUTime"]["median"],
            "memory": memory,
        }
    return json.dumps(results, allow_nan=False, separators=(",", ":")).replace("<", "\\u003c")


def build(site, verify_media=True):
    plan, progress, upgrades = read("plan.json"), read("progress.json"), read("../upgrades.json")
    validate(plan, progress)
    if verify_media:
        for item in progress["pairs"]:
            if "film" in item:
                movie = site / "films" / (item["film"] + ".mp4")
                if not movie.is_file() or movie.stat().st_size < 4096:
                    raise ValueError(f"Missing comparison film {movie}")
                continue
            for side in ("a", "b"):
                img = site / "media" / (item[side] + ".webp")
                if not img.is_file() or img.stat().st_size == 0:
                    raise ValueError(f"Missing comparison image {img}")
    content, md = stages(plan, progress)
    systems, gallery = [], []
    for key, scene, slug, n, f, now, gap, number in plan["systems"]:
        url = LIVE + "#upgrades/" + str(n)
        ref, path = plan["refs"][key]
        systems.append(f"""<article class="system"><a target="_blank" rel="noopener" class="pic" href="{url}" aria-label="View comparison {n}"><img alt="" loading="lazy" src="../media/{slug}-thumb.webp"></a><div>
<h3>{plan['titles'][key]}</h3><p>{now}</p><p><strong>Open work</strong> {gap}</p><p>{number}</p>
<div class="links">{link('Comparison '+str(n),url)}{link('Evidence',SRC+f)}{link('Epic · '+ref,EPIC+path)}</div></div></article>""")
    for row in reversed(upgrades):
        n = len(row["views"])
        label = "view" if n == 1 else "views"
        gallery.append(f"""<a href="{LIVE}#upgrades/{row['id']}" target="_blank" rel="noopener" class="compare"><span class="num">{row['id']:02d}</span>
<span><b>{html.escape(row['title'])}</b><small>{html.escape(row['scene'])} · {n} {label}</small></span><i>↗</i></a>""")
    count = sum(x["state"] == "Verified" for x in progress["items"].values())
    for pair_info in progress["pairs"]:
        if pair_info.get("scaleTest"):
            proof = json.loads((REPO / "benchmarks/Hierarchy/scale-web.json").read_bytes())
            series = proof["series"]
            names = {(s["profile"], s["seriesName"]) for s in series}
            expected = {(p, k) for p in ("constrained", "balanced", "quality") for k in ("district", "repeated")}
            if (names != expected or len(series) != 6 or proof["launches"] < 3
                    or (proof["width"], proof["height"]) != (960, 540)):
                raise ValueError("Incomplete scale test")
            for s in series:
                numbers = [x["count"] for x in s["points"]]
                if not numbers or numbers != sorted(set(numbers)):
                    raise ValueError("Each step must increase the test set")
                for x in s["points"]:
                    if not (0 < x["visible"] <= x["count"] and 0 < x["medianMs"] <= x["worstMs"]
                            and x["rangeBytes"] > 0 and x["meshGPU"] > 0):
                        raise ValueError(f"Bad scale result at {s['profile']} {x['count']}")
            pair_info["scaleTest"] = series
        if pair_info.get("travel"):
            proof = json.loads((REPO / "benchmarks/Partition/causeway.json").read_bytes())
            steps = []
            if proof["offset"] != 786432 or proof["stepMetres"] != 1 / 128:
                raise ValueError("Unexpected Causeway scale")
            for mode in ("before", "after"):
                samples = proof[mode]["steps"]
                if len(samples) != 8 or proof[mode]["adapter"]["isFallback"]:
                    raise ValueError(f"{mode} requires eight hardware steps")
                readings = [[row[place]["mae"] for place in ("near", "far")] for row in samples]
                if any(not (0 <= v <= 255) for row in readings for v in row):
                    raise ValueError(f"Bad Causeway readback for {mode}")
                steps.append(readings)
            pair_info["travel"] = steps
        if pair_info.get("raster"):
            path = REPO / "benchmarks/Hierarchy/raster-amd.json"
            tests = json.loads(path.read_bytes())
            modes = ("indexed", "visibility", "hybrid")
            rows = []
            if not tests["hardware"] or tests["quick"] or tests["launches"] < 3:
                raise ValueError("The raster comparison requires three hardware launches")
            for name, result in tests["measured"].items():
                values = result["wallMs"]
                if result["mode"] not in values or any(t <= 0 or not math.isfinite(t) for t in values.values()):
                    raise ValueError(f"Bad raster timing for {name}")
                rows.append([name, modes.index(result["mode"]), *[values.get(m) for m in modes]])
            pair_info["raster"] = rows
        if pair_info.get("zoom"):
            path = REPO / "benchmarks/Hierarchy/bounded.json"
            samples = json.loads(path.read_bytes())["slots"]
            steps = {}
            for name, run in samples.items():
                steps[name] = []
                for mode in ("before", "after"):
                    raw = run[mode]
                    rows = raw["zoom"]
                    if (len(rows) != 241 or max(v[0] for v in rows) != raw["sample_peak_px"]
                            or sum(v[1] for v in rows) != raw["triangles_sum"]
                            or any(exact and (peak or n) for peak, _, n, exact in rows)):
                        raise ValueError(f"Inconsistent zoom trace for {name} in {path}")
                    steps[name].append([[round(peak, 5), triangles, 1 if exact else 0]
                                        for peak, triangles, n, exact in rows])
            pair_info["zoom"] = steps
        if "intervals" in pair_info:
            src = REPO / "benchmarks/Surface/async-results.json"
            series = json.loads(src.read_bytes())["runs"][pair_info["intervals"]]
            gaps = []
            for key in ("before", "after"):
                samples = series[key]["intervals_ms"]
                if not samples or len(samples) != series[key]["frames"] - 1 or any(
                        not math.isfinite(n) or n < 0 for n in samples):
                    raise ValueError(f"Bad frame interval data in {src}")
                gaps.append(samples)
            pair_info["intervals"] = gaps
        if pair_info.get("trace"):
            path = (REPO / pair_info["trace"]).resolve()
            if not path.is_relative_to(REPO / "benchmarks/Frame"):
                raise ValueError("Invalid trace path")
            trace_nodes = json.loads(path.read_bytes())["graph"]["prefix"]
            if not trace_nodes or any(type(d) is not int or d < 0 or d >= i
                                 for i, stage in enumerate(trace_nodes) for d in stage["deps"]):
                raise ValueError("Invalid stage dependency")
            pair_info["trace"] = [{k: n[k] for k in ("stage", "deps", "inputs", "outputs")} for n in trace_nodes]
    data = json.dumps(progress["pairs"], separators=(",", ":"), allow_nan=False).replace("<", "\\u003c")
    js = (HERE / "compare.js").read_text().replace("@@PAIRS@@", data)
    pair = (HERE / "compare.html").read_text().replace("@@RUN@@", LIVE + "#run/lower-sector/full/1/day")
    values = dict(
        HEAD="../fonts/barlow-condensed-latin-700-normal.woff2",
        BODY="../fonts/manrope-latin-wght-normal.woff2", COVER="../media/lower-sector-hero.webp",
        LOGO=(HERE.parent / "gallery/mark.svg").read_text(), STYLE=(HERE / "compare.css").read_text(),
        PERF=(HERE / "performance.html").read_text().replace("@@PARITY@@", SRC + "benchmarks/Parity/"),
        PERFSTYLE=(HERE / "performance.css").read_text(),
        PERFJS=(HERE / "performance.js").read_text().replace("@@TIMINGS@@", performance()),
        COMPARE=pair, JS=js, TOTAL=str(len(upgrades)), PAIRCOUNT=str(sum(len(x["views"]) for x in upgrades)),
        MD="data:text/markdown;base64,"+base64.b64encode(md.encode()).decode(),
        PROGRESS=f"{count} of 65 verified", LEDE=html.escape(progress["lede"]), LATEST=html.escape(progress["latest"]),
        LIST=content, NOW="".join(systems), PROOF="".join(gallery),
        MAIN=link(plan["main"][:7], GITHUB+"commit/"+plan["main"]),
        PAGES=link(plan["page"][:7], GITHUB+"commit/"+plan["page"]),
        LINKS="".join(link(title, EPIC + path) for title, path in plan["refs"].values()),
        CRITERIA="".join(f'<div class="explain"><h3>{html.escape(a)}</h3><p>{html.escape(b)}</p></div>' for a, b in plan["rules"]),
    )
    template = (HERE / "page.html").read_text()
    output = re.sub(r"@@([A-Z]+)@@", lambda m: values[m[1]], template)
    dest = site / "extras" / "quality.html"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(output, encoding="utf-8")
    print(dest, count, "verified", len(upgrades), "comparisons")
    return md


if __name__ == "__main__":
    opt = argparse.ArgumentParser(description=__doc__)
    opt.add_argument("site", type=Path)
    opt.add_argument("--captures", type=Path, help="Four local lossless reference frames")
    opt.add_argument("--checklist", type=Path)
    args = opt.parse_args()
    if args.captures:
        assets(args.site, args.captures)
    checklist = build(args.site)
    if args.checklist:
        args.checklist.write_text(checklist, encoding="utf-8")
