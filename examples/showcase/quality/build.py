"""Generate the live quality tracker from recorded evidence and the existing gallery."""
import argparse
import base64
import html
import json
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


def build(site, verify_media=True):
    plan, progress, upgrades = read("plan.json"), read("progress.json"), read("../upgrades.json")
    validate(plan, progress)
    if verify_media:
        for item in progress["pairs"]:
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
    js = (HERE / "compare.js").read_text().replace("@@PAIRS@@", json.dumps(progress["pairs"], allow_nan=False).replace("<", "\\u003c"))
    pair = (HERE / "compare.html").read_text().replace("@@RUN@@", LIVE + "#run/lower-sector/full/1/day")
    values = dict(
        HEAD="../fonts/barlow-condensed-latin-700-normal.woff2",
        BODY="../fonts/manrope-latin-wght-normal.woff2", COVER="../media/lower-sector-hero.webp",
        LOGO=(HERE.parent / "gallery/mark.svg").read_text(), STYLE=(HERE / "compare.css").read_text(),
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
