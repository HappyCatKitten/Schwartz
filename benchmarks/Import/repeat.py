"""Two independent exports and cooks through CLI and MCP. Trusted source projects only.

Use a workspace with the source in one subfolder and the new experiment in another.
Scripts, configuration and source modules are excluded by content-only staging.
"""
import argparse
import asyncio
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import numpy as np


def require(value, message):
    if not value:
        raise ValueError(message)


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, allow_nan=False, separators=(",", ":"))
                          .encode()).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def source_tree(path):
    """Include new/removed files, mtimes and links when checking for writes."""
    entries = []
    for base, directories, files in os.walk(path, onerror=fail):
        for name in sorted(directories+files):
            node = Path(base)/name
            stats = node.lstat()
            if node.is_symlink():
                tag, checksum = "link", os.readlink(node)
            elif node.is_file():
                with node.open("rb") as f:
                    tag, checksum = "file", hashlib.file_digest(f, "sha256").hexdigest()
            elif node.is_dir():
                tag, checksum = "dir", ""
            else:
                raise ValueError(f"Unexpected special file {name}")
            entries.append((node.relative_to(path).as_posix(), tag, checksum, stats.st_mtime_ns))
    return sorted(entries)


def fail(error):
    raise error


def cooked_geometry(path):
    """NPZ header and zip timestamps are not part of rendered geometry."""
    items = {}
    for file in sorted((path/"assets").glob("*/mesh*.npz")):
        require(not file.is_symlink() and file.resolve().is_relative_to(path.resolve()),
                "Unexpected geometry link")
        with np.load(file, allow_pickle=False) as data:
            arrays = {}
            for name in sorted(data.files):
                value = np.ascontiguousarray(data[name])
                if value.dtype.kind in "fc":
                    require(np.isfinite(value).all(), "Nonfinite geometry")
                arrays[name] = (value.shape, value.dtype.str, hashlib.sha256(value).hexdigest())
            require(arrays, "Empty geometry file")
            items[file.relative_to(path).as_posix()] = digest(arrays)
    require(items, "No cooked geometry")
    return items


def fingerprint(folder):
    exported = read(folder/"export"/"scene.json")
    root = folder/"cooked"
    project = read(root/"schwartz.json")
    report = read(root/"conversion"/"report.json")
    audit = exported["source"]["audit"]
    require(report.get("source_audit") == audit and project["unreal"].get("sourceAudit") == audit,
            "The conversion dropped source coverage")
    files = cooked_geometry(root)
    require(report["level"] == exported["source"]["map"], "Source map changed during cook")
    diagnostics = {k: digest(v) for k,v in sorted(exported.items())}
    return dict(schema=1, map=report["level"], editor=report["engine"],
                packages=audit["packages"], enabledPlugins=audit["enabled"],
                stagedPlugins=audit["staged"], omittedPlugins=audit["omitted"],
                notFound=audit["plugins"]["not_found"], modules=audit["modules"],
                partition=audit["partition"], stats=report["stats"],
                supportedActors=len(exported["actors"]), meshes=len(exported["meshes"]),
                materials=len(exported["materials"]), unsupported=report["unsupported"],
                skipped=report["skipped"], warnings=len(report["warnings"]),
                exportSections=diagnostics, sceneDigest=digest(project),
                cookedGeometry=digest(files), geometryFiles=len(files))


def compare(a, b):
    require(set(a) == set(b), "Different report formats")
    keys = sorted(k for k in a if a[k]!=b[k])
    if keys:
        changes = sorted(k for k in set(a["exportSections"]) | set(b["exportSections"])
                         if a["exportSections"].get(k)!=b["exportSections"].get(k))
        raise ValueError(f"Non-repeatable conversion in {keys}, export fields {changes}")


def cli(engine, folder, kind, options):
    args = [sys.executable, str(engine/"schwartz"), "--project", str(folder), "--json", "unreal",
            kind, options["source"]]
    for key, value in options.items():
        name = "--"+key.replace("_", "-")
        if key == "source":
            continue
        if key == "build":
            args.append("--build" if value else "--no-build")
        elif value is True:
            args.append(name)
        elif value is not None and value is not False:
            args.append(name+"="+str(value))
    result = subprocess.run(args, cwd=engine, stdout=subprocess.PIPE)
    payload = json.loads(result.stdout)
    require(result.returncode == 0 and payload.get("ok"), payload.get("error", "CLI error"))
    return payload


async def agent_calls(engine, folder, calls):
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client
    # The user opts in here, for this child only. All arguments remain typed MCP inputs.
    server = StdioServerParameters(command=sys.executable,
                                  args=[str(engine/"schwartz"), "mcp", "--project", str(folder)],
                                  cwd=engine, env=dict(os.environ, SCHWARTZ_MCP_UE="1"))
    async with stdio_client(server) as streams, ClientSession(*streams) as client:
        await client.initialize()
        tools = {t.name:t.inputSchema["properties"] for t in (await client.list_tools()).tools}
        for kind, args in calls:
            name = "schwartz_unreal_"+kind
            require({"content_only","region_cm","map"} <= set(tools[name]), "Incomplete MCP schema")
            response = await client.call_tool(name, args)
            require(not response.isError, response.content[0].text[:2000])
            require(json.loads(response.content[0].text).get("ok"), "MCP command failed")


def run(opts):
    src = opts.source.expanduser().resolve(strict=True)
    require(src.suffix.lower() == ".uproject" and src.is_file(), "Expected an unpacked UE project")
    workspace = src.parent.parent
    out = opts.out.expanduser().resolve()
    require(workspace != workspace.parent and out.is_relative_to(workspace)
            and not out.is_relative_to(src.parent), "Use a fresh sibling of the source project")
    require(not out.exists(), "Use a fresh output directory")
    engine = opts.engine.expanduser().resolve(strict=True)
    require((engine/"schwartz").is_file(), "Select the Schwartz checkout")
    before = source_tree(src.parent)
    labels = ["cli", "agent"]
    for label in labels:
        folder = out/label
        folder.mkdir(parents=True, exist_ok=False)
        dest = folder.relative_to(workspace).as_posix()
        config = dict(source=src.relative_to(workspace).as_posix(), out=dest+"/export",
                      content_only=True, map=opts.map)
        if opts.region_cm:
            config["region_cm"] = opts.region_cm
        if opts.ocean_research:
            config["ocean_research"] = True
        if opts.landscapes:
            config["landscapes"] = True
        calls = [("export", config),
                 ("convert", dict(source=dest+"/export/scene.json", out=dest+"/cooked",
                                  size=opts.size, build=False))]
        print("Exporting and cooking", label, flush=True)
        try:
            if label == "cli":
                for kind, args in calls:
                    cli(engine, workspace, kind, args)
            else:
                asyncio.run(agent_calls(engine, workspace, calls))
        finally:
            require(before == source_tree(src.parent), "Source changed during "+label)
        report = fingerprint(folder)
        require(report["map"] == opts.map, "Wrong selected map")
        (folder/"fingerprint.json").write_text(json.dumps(report,indent=2)+"\n")
    results = [read(out/name/"fingerprint.json") for name in labels]
    compare(*results)
    final = dict(workflows=labels, sourceTreeUnchanged=True,
                 sourceEntries=len(before), sourceSHA256=digest([r[:3] for r in before]),
                 equivalent=True, result=results[0])
    (out/"repeat.json").write_text(json.dumps(final,indent=2)+"\n")
    print("Matched", final["result"]["geometryFiles"], "geometry files in", opts.map)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path, required=True)
    p.add_argument("--map", required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--engine", type=Path, default=Path(__file__).resolve().parents[2])
    p.add_argument("--region-cm")
    p.add_argument("--ocean-research", action="store_true")
    p.add_argument("--landscapes", action="store_true")
    p.add_argument("--size", type=int, default=256)
    p.add_argument("--trusted", action="store_true", required=True,
                   help="Allow the local Unreal editor and MCP child to read this trusted project")
    run(p.parse_args())
