"""Convert a project as isolated levels, with a launcher and per-map diagnostics."""

import copy
import json
import re
import shutil
import subprocess
import tempfile
import webbrowser
from html import escape
from pathlib import Path

from .project import read, write


def _page(template, title, rows):
    content = (Path(__file__).with_name(template)).read_text(encoding="utf-8")
    payload = json.dumps(rows, ensure_ascii=True, allow_nan=False).replace(
        "<", r"\u003c"
    )
    # A name may contain a placeholder. Substitute only in the template itself.
    fields = {"%LEVELS%": payload, "%TITLE%": escape(title)}
    return re.sub(r"%(?:TITLE|LEVELS)%", lambda match: fields[match[0]], content)


def _link_levels(summary, launches):
    # Resolve against all source maps, so a failed sibling cannot make an
    # ambiguous short name silently point at the wrong surviving map.
    by_name = {}
    for item in summary["maps"]:
        package = item["map"].casefold()
        for name in (package, package.rsplit("/", 1)[-1]):
            by_name.setdefault(name, []).append(item)
    routes = {}
    for item in summary["maps"]:
        if not item.get("travel"):
            continue
        routes[item["id"]] = edges = {}
        for destination in item["travel"]:
            matches = by_name.get(destination.casefold(), [])
            if len(matches) == 1 and "error" not in matches[0]:
                edges[destination] = matches[0]["id"]
            else:
                summary["warnings"].append(
                    f"{item['map']} cannot open {destination}. The map is missing, ambiguous or failed conversion."
                )
        item["routes"] = edges
    for row in launches:
        if row["id"] in routes:
            row["routes"] = routes[row["id"]]


def _report(root, summary):
    rows = []
    for item in summary["maps"]:
        level = escape(item["map"])
        if "error" in item:
            rows.append(
                f'<tr><td>{level}</td><td>Failed</td><td colspan="3">{escape(item["error"])}</td></tr>'
            )
            continue
        key = item["id"]
        play = (
            f'<a href="../dist/index.html#{key}">Play</a>' if summary["built"] else ""
        )
        stats = item["stats"]
        label = "Partial" if stats.get("skipped") or stats.get("blueprint_unbound") else "Converted"
        if summary["built"] and stats.get("gameplay_variables"):
            play += f' · <a href="../dist/index.html?variables=1#{key}">Inspect variables</a>'
        if stats.get("blueprint_instances"):
            label += f' · {stats["blueprint_bound"]}/{stats["blueprint_events"]} actor events'
        rows.append(
            f"<tr><td>{level}</td><td>{label}</td><td>{item['stats'].get('actors', 0)}</td>"
            f'<td><a href="../levels/{key}/conversion/index.html">Report ({item["warning_count"]} warnings)</a></td><td>{play}</td></tr>'
        )
    title = escape(summary["project"])
    return f"""<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>{title} / Project import</title>
<style>body{{margin:6vw auto;padding:0 4vw;max-width:1020px;color:#eef1f7;background:#15191f;font:16px/1.5 system-ui}}
h1{{letter-spacing:-.04em}}a{{color:#ffae82}}table{{border-collapse:collapse;width:100%;text-align:left}}
td,th{{border-bottom:1px solid #444d58;padding:.9em .5em;overflow-wrap:anywhere}}th,p{{color:#acb8c5}}
div{{overflow:auto}}</style><small>SCHWARTZ / UNREAL PROJECT</small><h1>{title}</h1>
<p>{summary["converted"]} of {len(rows)} maps converted. Starting map is {escape(summary["entry_map"] or "unavailable")}.</p>
<p>Travel loads a fresh copy of the destination level. Review each report for missing actors and unsupported gameplay.</p>
{"".join("<p>" + escape(w) + "</p>" for w in summary["warnings"])}
<div><table><thead><tr><th>Map</th><th>Status</th><th>Actors</th><th>Details</th><th></th></tr></thead>
<tbody>{"".join(rows)}</tbody></table></div><p><a href="report.json">Project JSON</a></p></html>"""


def convert_maps(root, opt, sandbox, src, dest):
    from .unreal import unreal
    from .unreal_project import _package, scan

    if opt.sub != "convert" or src.suffix.casefold() != ".uproject":
        raise ValueError("--all-maps requires a source .uproject")
    if opt.camera or getattr(opt, "ocean_research", False):
        raise ValueError(
            "Choose a single map for named cameras or the OceanResearch preset."
        )
    info = scan(src)
    if not info["dependencies"]["editor"]:
        raise ValueError(
            "Set UE_EDITOR to a compatible UnrealEditor-Cmd for project conversion."
        )
    maps = list(info["maps"])
    if not maps:
        raise ValueError("No unpacked .umap files found in Content.")
    chosen = _package(opt.map) if opt.map else info["default_map"] or maps[0]
    if chosen not in maps:
        raise ValueError("Choose a starting map from the project scan.")
    maps.remove(chosen)
    maps.insert(0, chosen)
    summary = dict(
        project=info["name"],
        requested_map=chosen,
        entry_map=None,
        built=False,
        converted=0,
        failed=0,
        maps=[],
        warnings=list(info["warnings"]),
    )
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        stage = Path(tmp) / "project"
        reports = stage / "conversion"
        reports.mkdir(parents=True)
        distribution = stage / "dist"
        launches = []
        for i, level in enumerate(maps):
            key = f"level-{i + 1:04d}"
            directory = stage / "levels" / key
            child = copy.copy(opt)
            child.all_maps, child.open, child.map, child.out = (
                False,
                False,
                level,
                str(directory),
            )
            item = dict(id=key, map=level)
            summary["maps"].append(item)
            try:
                # The single-map path enforces the same security and scene budgets.
                unreal(root, child, sandbox, project_scan=info)
            except (
                ValueError,
                TypeError,
                KeyError,
                IndexError,
                FileNotFoundError,
                RuntimeError,
                subprocess.TimeoutExpired,
            ) as exc:
                # Broken export records affect this map. Let other I/O errors,
                # such as a full output disk, stop publication of the project.
                message = (
                    f"Missing export field {exc}"
                    if isinstance(exc, KeyError)
                    else str(exc)
                )
                item["error"] = message[:2400]
                summary["failed"] += 1
                continue
            report = read(directory / "conversion/report.json")
            item.update(
                stats=report["stats"],
                report=f"levels/{key}/conversion/report.json",
                warning_count=len(report["warnings"]),
                startup=report.get("startup"),
            )
            if report.get("gameplay"):
                from .unreal_flow import walk_actions

                item["travel"] = sorted({
                    a["level"] for rule in report["gameplay"] for a in walk_actions(rule["actions"])
                    if a["kind"] == "open_level"
                })
            summary["converted"] += 1
            if summary["entry_map"] is None:
                summary["entry_map"] = level
            if opt.build:
                distribution.mkdir(exist_ok=True)
                shutil.copyfile(
                    directory / "dist/index.html", distribution / (key + ".html")
                )
                item["html"] = f"dist/{key}.html"
                launches.append(dict(id=key, level=level))
        if any(m.get("stats", {}).get("blueprint_instances") for m in summary["maps"]):
            summary["actor_blueprints"] = {
                k: sum(m.get("stats", {}).get(k, 0) for m in summary["maps"])
                for k in ("blueprint_instances", "blueprint_events", "blueprint_bound", "blueprint_unbound")
            }
        if summary["failed"]:
            summary["warnings"].append(
                f"{summary['failed']} maps failed. See conversion/report.json for individual errors."
            )
        if summary["entry_map"] != chosen:
            summary["warnings"].append(
                f"The selected starting map {chosen} did not convert."
            )
        _link_levels(summary, launches)
        if launches:
            summary["built"] = True
            write(
                distribution / "index.html",
                _page("unreal_levels.html", info["name"], launches),
            )
        write(reports / "report.json", summary)
        write(reports / "index.html", _report(stage, summary))
        if dest.exists():
            raise ValueError(
                "Output directory was created during conversion. Choose a new destination."
            )
        stage.rename(dest)
    summary.update(
        directory=str(dest),
        report=str(dest / "conversion/report.json"),
        gallery=str(dest / "conversion/index.html"),
    )
    if not summary["converted"]:
        raise ValueError(
            f"No map converted. See {summary['report']}. {summary['maps'][0]['error']}"
        )
    if launches:
        player = dest / "dist/index.html"
        summary["html"] = str(player)
        if getattr(opt, "open", False):
            try:
                summary["opened"] = webbrowser.open(player.as_uri())
            except (OSError, webbrowser.Error):
                summary["opened"] = False
            if not summary["opened"]:
                summary["warnings"].append(
                    "Open the generated dist/index.html manually."
                )
    return summary
