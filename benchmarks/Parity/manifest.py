"""Freeze and audit inputs for the Lower Sector live rendering comparison.

No editor launch, project code or UE dependencies. Browser execution is an explicit
opt-in for a trusted, locally packaged Schwartz player. Only named data fields
leave the engine configuration and logs.
"""

import argparse
from collections import Counter
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import platform
import re
import shutil
import subprocess
import threading
from urllib.parse import urlsplit


MAP = "/Game/LS_Mod/MA_Mod03"
ORIGINAL_MAP = "9191a4b18a4d5ddc352f001470a6fbd3e6617a5fceed52c6a1611c442ff0e673"
ORIGINAL_ZIP = "09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb"
SCALABILITY = (
    "ViewDistanceQuality", "AntiAliasingQuality", "ShadowQuality", "GlobalIlluminationQuality",
    "ReflectionQuality", "PostProcessQuality", "TextureQuality", "EffectsQuality",
    "FoliageQuality", "ShadingQuality", "LandscapeQuality",
)
CVARS = {
    "r.RayTracing": 0, "r.GenerateMeshDistanceFields": 1,
    "r.DynamicGlobalIlluminationMethod": 1, "r.ReflectionMethod": 1,
    "r.Lumen.DiffuseIndirect.Allow": 1, "r.Lumen.Reflections.Allow": 1,
    "r.Shadow.Virtual.Enable": 1, "r.AntiAliasingMethod": 4,
    "r.Nanite.ProjectEnabled": 1, "r.Nanite": 1,
    "r.Lumen.HardwareRayTracing": 0, "r.DynamicRes.OperationMode": 0, "r.TextureStreaming": 1,
    "r.ScreenPercentage": 100, "r.VSync": 0, "t.MaxFPS": 0,
}
TARGET = {
    "version": "5.9.0", "changelist": 61469031, "profile": "High",
    "groups": dict.fromkeys(SCALABILITY, 2), "map": MAP,
    "platform": "VULKAN_SM6", "output": [1920, 1080],
    "lighting": "software Lumen", "shadows": "virtual", "antiAliasing": "TSR",
    "nanite": "enabled on eligible assets, require per-mesh evidence", "cvars": CVARS,
    "browser": {"backend": "webgpu", "fallback": "webgl2", "pack": "full", "quality": 3},
}
PROBE = Path(__file__).with_name("probe.mjs")


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def inventory(root, files, verify_chunks=False):
    """Length-prefixed relative names and binary file digests in UTF-8 lexical order."""
    aggregate = hashlib.sha256()
    kinds = Counter()
    size = 0
    for p in sorted(files, key=lambda a: a.relative_to(root).as_posix().encode()):
        if not p.is_file() or p.is_symlink() or not p.resolve().is_relative_to(root.resolve()):
            raise ValueError("Expected regular files inside the selected root")
        content = digest(p)
        if verify_chunks and p.suffix == ".bin" and p.stem != content:
            raise ValueError("Hosted chunk differs from its address")
        name = p.relative_to(root).as_posix().encode()
        aggregate.update(len(name).to_bytes(4, "big") + name + bytes.fromhex(content))
        kinds[p.suffix.lower()] += 1
        size += p.stat().st_size
    return {"files": sum(kinds.values()), "types": dict(kinds), "bytes": size,
            "sha256": aggregate.hexdigest()}


def host():
    def read(path):
        return path.read_text().strip() if path.is_file() else None

    cpu = re.search(r"^model name\s*:\s*([^\n]+)", read(Path("/proc/cpuinfo")) or "", re.M)
    adapters = []
    for path in sorted(Path("/sys/class/drm").glob("card[0-9]*/device")):
        if not re.fullmatch(r"card\d+", path.parent.name):
            continue
        adapters.append({
            "vendor": read(path / "vendor"), "device": read(path / "device"),
            "kernelDriver": (path / "driver").resolve().name if (path / "driver").exists() else None,
            "reportedVramBytes": int(read(path / "mem_info_vram_total") or "0") or None,
        })
    try:
        release = platform.freedesktop_os_release().get("PRETTY_NAME")
    except OSError:
        release = None
    return {"os": release, "kernel": platform.release(), "architecture": platform.machine(),
            "cpu": cpu[1] if cpu else None, "drm": adapters}


def renderer_config(text, stanza="[/script/engine.renderersettings]"):
    """Read the explicit project stanza only, without interpreting the full INI hierarchy."""
    active = False
    values = {}
    for line in text.splitlines():
        line = line.partition(";")[0].strip()
        if line.startswith("["):
            active = line.casefold() == stanza.casefold()
        if active:
            key, _, v = line.partition("=")
            v = v.strip().casefold()
            if key.strip() in CVARS and re.fullmatch(r"(?:true|false|-?[0-9]+)", v):
                values[key.strip()] = int({"true": "1", "false": "0"}.get(v, v))
    return values


def diagnostic_log(text):
    """Extract evidence, never the command line, paths or arbitrary console output."""
    def last(pattern):
        results = re.findall(pattern, text, re.M | re.I)
        return results[-1].strip() if results else None

    values, groups, readings = {}, {}, {}
    for k in CVARS:
        # Keep last assignment. The normal log omits some defaults.
        v = last(r'(?:Set CVar \[\[|^|\s|\])' + re.escape(k)
                 + r'(?::|\s*=\s*")(-?[0-9]+(?:\.[0-9]+)?)(?:\]\]|")')
        if v is not None:
            values[k] = float(v)
        query = last(r'(?:^|\s|\])' + re.escape(k)
                     + r'\s*=\s*"(-?[0-9]+(?:\.[0-9]+)?)"')
        if query is not None:
            readings[k] = float(query)
    group_queries = {}
    for k in SCALABILITY:
        v = last(r"Applying CVar settings from Section \[" + k + r"@([0-4])\]")
        query = last(r'(?:^|\s|\])sg\.' + k + r'\s*=\s*"([0-4])"')
        if query is not None:
            group_queries[k] = int(query)
        if v is not None or query is not None:
            groups[k] = int(query if query is not None else v)
    command = last(r"LogInit: Command Line: (.*)") or ""
    def axis(k):
        v = re.search(r"(?i)(?:^|\s)-Res" + k + r"=(\d+)\b", command)
        return int(v[1]) if v else None
    return {
        "build": last(r"LogInit: Engine Version: ([\w\.\+\-]+)"),
        "configuration": last(r"LogInit: Build Configuration: (\w+)"),
        "cook": bool(re.search(r"(?:^|\s)-run=Cook\b", command, re.I)),
        "unrealGame": bool(re.search(r"LogInit: ExecutableName: UnrealGame\b", text, re.I)),
        "editor": bool(re.search(r"LogInit: ExecutableName: UnrealEditor", text, re.I)),
        "profile": last(r"Selected Device Profile: \[([\w-]+)\]"),
        "loadedOriginalLevel": bool(re.search(r"Load map complete " + MAP + r"(?=[?.\s]|$)", text)),
        "requestedOutput": [axis("X"), axis("Y")],
        "textureStreamingDisabled": bool(re.search(r"(?i)(?:^|\s)-NoTextureStreaming\b", command)),
        "adapter": last(r"LogVulkanRHI:.*?- DeviceName:\s*([A-Za-z0-9_().,+ \-]+)"),
        "driver": last(r"LogVulkanRHI:.*?- driverInfo:\s*([A-Za-z0-9_().,+ \-]+)"),
        "vulkan": last(r"LogVulkanRHI:\s+API Version:\s*([\d.]+)"),
        "shaderPlatform": last(r'shaderplatform="([A-Z0-9_]+)"'),
        "driverDisabledRayTracing": bool(re.search(
            r"LogVulkanRHI:.*?driver does not support .*?ray tracing disabled", text, re.I)),
        "groupsObserved": groups,
        "groupsQueried": group_queries,
        "cvarsObserved": values,
        "cvarsQueried": readings,
    }


def compare(target, observed):
    return {
        "different": {k: v for k, v in observed.items() if k in target and target[k] != v},
        "unreported": [k for k in target if k not in observed],
    }


def audit_log(log):
    kind = "runtime log, package status unverified"
    if log["cook"]:
        kind = "cook diagnostic"
    elif log["editor"]:
        kind = "editor diagnostic"
    elif log["unrealGame"]:
        kind = "standalone UnrealGame log"
    return {
        "source": kind,
        "targetDifferences": {
            "groups": compare(TARGET["groups"], log["groupsObserved"]),
            "cvars": compare(CVARS, log["cvarsObserved"]),
            "runtime": compare(
                {"requestedOutput": TARGET["output"], "shaderPlatform": TARGET["platform"],
                 "loadedOriginalLevel": True, "textureStreamingDisabled": False}, log),
        },
        "observations": log,
        "drawnFeatures": {
            "nanitePerMesh": None, "lumenPasses": None,
            "shadowPages": None, "internalResolution": None,
        },
        "scope": "Startup CVars and log messages cannot establish that the matching passes rendered.",
    }


def browser_probe(files):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            path = files.get(urlsplit(self.path).path)
            if path is None:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(path.stat().st_size))
            self.send_header("Content-Type", "text/html" if path.suffix == ".html"
                             else "application/octet-stream")
            self.end_headers()
            with path.open("rb") as f:
                shutil.copyfileobj(f, self.wfile)

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        server_thread = threading.Thread(target=server.serve_forever, daemon=True)
        server_thread.start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/index.html"
            result = subprocess.run(["node", str(PROBE), url], capture_output=True,
                                    text=True, timeout=220)
            if result.returncode:
                raise RuntimeError("Browser probe failed. Check CHROME_BIN and SCHWARTZ_PLAYWRIGHT.")
            return json.loads(result.stdout)
        finally:
            server.shutdown()
            server_thread.join()


def browser_issues(report):
    problems = []
    for api in ("webgpu", "webgl2"):
        run = next((r for r in report["runs"] if r["requested"] == api), {})
        if run.get("actual") != api or run.get("fallback"):
            problems.append(f"{api} backend unavailable or replaced")
        if run.get("software"):
            problems.append(f"{api} software fallback")
        if run.get("errors"):
            problems.append(f"{api} reported a runtime error")
        frame = run.get("frame", {})
        if not frame.get("nonuniform"):
            problems.append(f"{api} missing or uniform readback")
        if any(frame.get(k) != TARGET["output"] for k in ("internal", "output")):
            problems.append(f"{api} unexpected resolution")
        if run.get("quality") != TARGET["browser"]["quality"]:
            problems.append(f"{api} unexpected quality")
    return problems


def collect(opts):
    engine = opts.engine if opts.engine.name == "Engine" else opts.engine / "Engine"
    version = json.loads((engine / "Build/Build.version").read_text(encoding="utf-8-sig"))
    build = {
        "version": ".".join(str(int(version[k + "Version"])) for k in ("Major", "Minor", "Patch")),
        "changelist": int(version["Changelist"]),
    }
    installed = engine / "Binaries/Linux/UnrealGame-Linux-Shipping"
    development = installed.with_name("UnrealGame")
    root = opts.project.parent
    level = root / "Content/LS_Mod/MA_Mod03.umap"
    files = [p for p in level.parent.rglob("*")
             if p.suffix.lower() in (".umap", ".uasset", ".uexp", ".ubulk")]
    source = {
        "projectSha256": digest(opts.project), "level": MAP, "mapSha256": digest(level),
        "packages": inventory(root / "Content", files),
        "originalMap": digest(level) == ORIGINAL_MAP,
    }
    if opts.archive:
        source.update(archiveSha256=digest(opts.archive))
        source["originalArchive"] = source["archiveSha256"] == ORIGINAL_ZIP
    ini = (root / "Config/DefaultEngine.ini").read_text(encoding="utf-8-sig")
    out = {
        "schema": 1, "scope": "Input freeze and untimed capability audit only. No parity result.",
        "target": TARGET, "host": host(), "source": source,
        "unreal": {
            "installation": build,
            "matchesBuild": all(TARGET[k] == v for k, v in build.items()),
            "installedShippingExecutableSha256": digest(installed) if installed.exists() else None,
            "installedDevelopmentExecutableSha256": digest(development) if development.exists() else None,
            "explicitProjectRendererSettings": renderer_config(ini),
            "explicitSystemSettings": renderer_config(ini, "[SystemSettings]"),
            "log": audit_log(diagnostic_log(opts.log.read_text(errors="replace"))) if opts.log else None,
        },
    }
    if opts.cook_log:
        out["unreal"]["cook"] = audit_log(diagnostic_log(opts.cook_log.read_text(errors="replace")))
    if opts.site:
        paths = {"/index.html": opts.site / "index.html", "/sizes.json": opts.site / "sizes.json"}
        for chunk in sorted((opts.site / "chunks").glob("*.bin")):
            paths["/chunks/" + chunk.name] = chunk
        if len(paths) < 3:
            raise ValueError("Expected a hosted Lower Sector player and chunk files")
        report = {"site": inventory(opts.site, paths.values(), verify_chunks=True),
                  "indexSha256": digest(paths["/index.html"]),
                  "revision": opts.revision, "pagesRevision": opts.pages_revision}
        if opts.probe:
            report["probe"] = browser_probe(paths)
            report["issues"] = browser_issues(report["probe"])
        out["schwartz"] = report
    return out


def revision(value):
    if not re.fullmatch(r"[a-f0-9]{40}", value):
        raise argparse.ArgumentTypeError("Use a full Git revision")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True, help="UE installation or its Engine directory")
    parser.add_argument("--project", type=Path, required=True, help="Staged Lower Sector .uproject")
    parser.add_argument("--archive", type=Path, help="Original LowerSector.zip")
    parser.add_argument("--log", type=Path, help="Existing Unreal runtime or editor diagnostic log")
    parser.add_argument("--cook-log", type=Path, help="Optional companion cook log")
    parser.add_argument("--site", type=Path, help="Hosted Lower Sector directory on local disk")
    parser.add_argument("--revision", type=revision, help="Source revision used to build the player")
    parser.add_argument("--pages-revision", type=revision, help="Pages revision served for this run")
    parser.add_argument("--probe", action="store_true", help="Run the trusted --site player in Chromium")
    opts = parser.parse_args()
    if opts.probe and not opts.site:
        parser.error("--probe requires a local --site")
    results = collect(opts)
    print(json.dumps(results, indent=2, allow_nan=False))
    if results.get("schwartz", {}).get("issues"):
        raise SystemExit(2)


if __name__ == "__main__":
    main()
