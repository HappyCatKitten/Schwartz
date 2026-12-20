#!/usr/bin/env python3
"""Prepare a private Linux cook and run a real standalone Development UnrealGame.

All engine and level inputs are local. Only human-written settings and commands
belong in this repository. Keep the staging area outside the repository.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

NAME = "SectorRef"
DESCRIPTOR = NAME + ".uproject"
LEVEL = "/Game/LS_Mod/MA_Mod03"
MAP_FILE = Path("Content/LS_Mod/MA_Mod03.umap")
MAP_SHA = "9191a4b18a4d5ddc352f001470a6fbd3e6617a5fceed52c6a1611c442ff0e673"
DISABLED = ("AndroidFileServer", "UdpMessaging", "TcpMessaging", "WebBrowser",
            "OpenXR", "PythonScriptPlugin")
COMMON = ("-unattended -NoSound -nosplash -nop4 -NoLiveCoding -NoZenAutoLaunch "
          "-NoCrashReports -NoCrashReportClient -NoCrashDialog -NoPythonPipInstall "
          "-NoAnalytics -NoTrace -NoTraceServer -NoAutoConnect -NoTraceThread "
          "-stdout -FullStdOutLogOutput -NoHMD -nomessaging").split()
ENGINE = """[/Script/EngineSettings.GameMapsSettings]
GameDefaultMap=/Game/LS_Mod/MA_Mod03
EditorStartupMap=/Game/LS_Mod/MA_Mod03

[/Script/Engine.RendererSettings]
r.RayTracing=False
r.GenerateMeshDistanceFields=True
r.DynamicGlobalIlluminationMethod=1
r.ReflectionMethod=1
r.Shadow.Virtual.Enable=1
r.DefaultFeature.AutoExposure.ExtendDefaultLuminanceRange=True
r.AntiAliasingMethod=4
r.Nanite.ProjectEnabled=True

[/Script/LinuxTargetPlatform.LinuxTargetSettings]
!TargetedRHIs=ClearArray
+TargetedRHIs=SF_VULKAN_SM6

[/Script/Engine.Engine]
bSmoothFrameRate=False

[SystemSettings]
r.Lumen.HardwareRayTracing=0
r.Nanite=1
r.ScreenPercentage=100
r.DynamicRes.OperationMode=0
r.VSync=0
"""
INPUT = """[/Script/Engine.InputSettings]
DefaultPlayerInputClass=/Script/EnhancedInput.EnhancedPlayerInput
DefaultInputComponentClass=/Script/EnhancedInput.EnhancedInputComponent
"""
GAME = """[/Script/UnrealEd.ProjectPackagingSettings]
UsePakFile=False
bUseIoStore=False
bUseZenStore=False
bCookAll=False
bCookMapsOnly=True
bShareMaterialShaderCode=True
bSharedMaterialNativeLibraries=False
InternationalizationPreset=English
+CulturesToStage=en
"""
COOK = """
[DevOptions.Shaders]
NumUnusedShaderCompilingThreads=2
NumUnusedShaderCompilingThreadsDuringGame=2

[DerivedDataCacheGraphs]
LocalParity=(InstalledEnginePak,ParityDisk)

[DerivedDataCacheStores]
ParityDisk=(Type=FileSystem, Path="{ddc}", Clean=false, DeleteUnused=false)
"""
QUALITY = ("ViewDistance", "AntiAliasing", "Shadow", "GlobalIllumination",
           "Reflection", "PostProcess", "Texture", "Effects", "Foliage",
           "Shading", "Landscape")
PROBE = ("r.VSync", "t.MaxFPS", "r.TextureStreaming", "r.DynamicGlobalIlluminationMethod", "r.ReflectionMethod",
         "r.Lumen.HardwareRayTracing", "r.Lumen.DiffuseIndirect.Allow",
         "r.Lumen.Reflections.Allow", "r.Nanite", "r.Nanite.ProjectEnabled",
         "r.Shadow.Virtual.Enable", "r.AntiAliasingMethod", "r.ScreenPercentage",
         "r.DynamicRes.OperationMode", "r.GenerateMeshDistanceFields", "r.RayTracing")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not isinstance(data, str):
        data = json.dumps(data, sort_keys=True, indent=2) + "\n"
    path.write_text(data, encoding="utf-8")


def version(engine):
    info = json.loads((engine / "Build/Build.version").read_text())
    require([info[k + "Version"] for k in ("Major", "Minor", "Patch")] == [5, 9, 0],
            "This recipe targets Unreal Engine 5.9.0")
    binary = engine / "Binaries/Linux"
    receipt = json.loads((binary / "UnrealGame.target").read_text())
    require(receipt["Version"]["Changelist"] == info["Changelist"]
            and receipt["Configuration"] == "Development"
            and receipt["Platform"] == "Linux", "Mismatched UnrealGame receipt")
    for f in ("UnrealGame", "UnrealEditor-Cmd", "ShaderCompileWorker"):
        require(os.access(binary / f, os.X_OK), f"Missing executable {f}")
    return info


def inventory(source):
    content = source / "Content"
    require(content.is_dir() and not content.is_symlink(),
            "Use the project directory containing the extracted Lower Sector Content")
    files = []
    for path in sorted((content / "LS_Mod").rglob("*")):
        require(not path.is_symlink() and path.resolve().is_relative_to(content),
                f"Unexpected linked content {path.name}")
        if path.is_file() and path.suffix.lower() in (".umap", ".uasset", ".ubulk", ".uexp"):
            files.append((path.relative_to(source), path.stat().st_size))
    require(sha(source / MAP_FILE) == MAP_SHA, "Unexpected MA_Mod03 map digest")
    return files


def prepare(engine, root, source, copy):
    info = version(engine)
    items = inventory(source)
    require(not root.is_relative_to(source) and not source.is_relative_to(root),
            "Use separate source and private scratch directories")
    require(not copy or not root.exists() or not any(root.iterdir()),
            "Prepare needs an empty scratch root")
    print(f"UE 5.9.0 build {info['Changelist']}, {len(items)} input packages, "
          f"{sum(size for _, size in items) / 2**20:.1f} MiB", flush=True)
    if not copy:
        return
    project = root / NAME
    ddc = root / "ddc"
    ddc.mkdir(parents=True)
    (root / "logs").mkdir()
    write(root / ".parity", {"engine": info["Changelist"], "map_sha256": MAP_SHA})
    for path, _ in items:
        (project / path).parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(source / path, project / path)
    write(project / DESCRIPTOR, {
        "FileVersion": 3, "EngineAssociation": "5.9",
        "Plugins": [{"Name": p, "Enabled": False} for p in DISABLED],
    })
    write(project / "Config/DefaultEngine.ini", ENGINE + COOK.format(ddc=ddc))
    write(project / "Config/DefaultGame.ini", GAME)
    write(project / "Config/DefaultEditor.ini", "[CookSettings]\nCookProcessCount=1\n")
    write(project / "Config/DefaultGameUserSettings.ini",
          "[ScalabilityGroups]\nsg.ResolutionQuality=100\n" +
          "".join(f"sg.{name}Quality=2\n" for name in QUALITY))
    print("Copied the trusted content into a fresh isolated project.", flush=True)


def isolated_env(root):
    env = os.environ.copy()
    for k in ("PYTHONHOME", "PYTHONSTARTUP", "PYTHONPATH", "UE_PYTHONPATH",
              "UE-SharedDataCachePath", "UE-LocalDataCachePath"):
        env.pop(k, None)
    for k, s in (("HOME", "home"), ("TMP", "tmp"), ("TEMP", "tmp"), ("TMPDIR", "tmp"),
                 ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data"),
                 ("XDG_CONFIG_HOME", "config"), ("XDG_STATE_HOME", "state"),
                 ("MESA_SHADER_CACHE_DIR", "mesa"), ("UE-LocalDataCachePath", "ddc")):
        path = root / s
        path.mkdir(parents=True, exist_ok=True)
        env[k] = str(path)
    return env


def run(root, label, args, timeout):
    log = root / "logs" / f"{label}.log"
    console = log.with_name(f"{label}.stdout")
    args = [str(x) for x in args] + COMMON + [f"-AbsLog={log}"]
    write(log.with_suffix(".args.json"), args)
    print("Launching", label, "→", console, flush=True)
    t = time.monotonic()
    with console.open("wb") as file:
        p = subprocess.run(args, cwd=root, env=isolated_env(root), timeout=timeout,
                           stdin=subprocess.DEVNULL, stdout=file, stderr=subprocess.STDOUT)
    print(f"{label} exited with {p.returncode} after {time.monotonic()-t:.1f} s", flush=True)
    if p.returncode:
        with console.open("rb") as file:
            file.seek(max(0, console.stat().st_size - 10000))
            print(file.read().decode("utf-8", "replace")[-3300:], file=sys.stderr)
        raise SystemExit(1)
    return log


def cook(engine, root, opt):
    desc = root / NAME / DESCRIPTOR
    levels = [LEVEL]
    if opt.routes:
        for title in ("Street", "Bridge"):
            for suffix in (".umap", "Run.uasset"):
                src = desc.parent / "Content/Parity" / (title + suffix)
                require(src.is_file() and not src.is_symlink(),
                        "Run make_sequences.py into the prepared Content/Parity first")
            levels.append("/Game/Parity/" + title)
    args = [engine / "Binaries/Linux/UnrealEditor-Cmd", desc, "-run=Cook",
            "-targetplatform=Linux", "-map=" + "+".join(levels), "-CookCultures=en",
            "-NoZenStore", "-NoAssetRegistryCache", "-nullrhi",
            "-SkipCookingEditorContent", "-CookProcessCount=1", "-DDC=LocalParity",
            f"-CoreLimit={opt.cores}", f"-CoreLimitPhysical={opt.cores}"]
    if opt.iterate:
        args.append("-iterate")
    run(root, "cook-routes" if opt.routes else "cook", args, opt.timeout)
    require((root / NAME / "Saved/Cooked/Linux" / NAME / MAP_FILE).is_file(),
            "Expected loose cooked map is absent. Inspect cook.log and Zen settings")


def stage(engine, root, routes=False, stage_name=None):
    cooked = root / NAME / "Saved/Cooked/Linux"
    require((cooked / NAME / MAP_FILE).is_file()
            and (cooked / NAME / "AssetRegistry.bin").is_file(), "No successful Linux cook")
    if stage_name is not None:
        require(re.fullmatch(r"film-[a-z0-9-]+", stage_name), "Use a fresh movie stage name")
    game = root / (stage_name or ("stage-routes" if routes else "stage"))
    if routes:
        for title in ("Street", "Bridge"):
            for suffix in (".umap", "Run.uasset"):
                require((cooked / NAME / "Content/Parity" / (title + suffix)).is_file(),
                        "The cook is missing sequence packages. Use cook --routes")
    require(not game.exists(), "Use a fresh stage directory or keep using the existing links")
    stage_ue = game / "Engine"
    stage_project = game / NAME
    binary = engine / "Binaries/Linux/UnrealGame"
    staged = stage_ue / "Binaries/Linux/UnrealGame"
    staged.parent.mkdir(parents=True)
    require(binary.stat().st_dev == game.stat().st_dev,
            "Put scratch on the same filesystem as UE to avoid copying the runtime")
    # Keep one executable inode. /proc/self/exe will still name the correct stage.
    os.link(binary, staged)
    receipt = binary.with_suffix(".target")
    runtime = json.loads(receipt.read_text())

    def mount(path, dest):
        require(path.is_file(), f"Missing required file {path}")
        dest.parent.mkdir(parents=True, exist_ok=True)
        if not dest.exists():
            dest.symlink_to(path)

    # Everything written by the launched process goes to a private, real directory,
    # never to a symlinked Content, Saved, Config or Engine directory.
    for top in (cooked / NAME, cooked / "Engine"):
        for path in top.rglob("*"):
            if path.is_file() and "Metadata" not in path.relative_to(top).parts[:1]:
                mount(path, game / path.relative_to(cooked))
    for f in runtime["RuntimeDependencies"]:
        if f["Type"] in ("UFS", "NonUFS"):
            prefix, rel = f["Path"].split("/", 1)
            require(
                prefix == "$(EngineDir)" and ".." not in Path(rel).parts
                and not Path(rel).is_absolute(), f"Unexpected receipt entry {rel}"
            )
            mount(engine / rel, stage_ue / rel)
    mount(receipt, staged.with_suffix(".target"))
    mount(engine / "Build/Build.version", stage_ue / "Build/Build.version")
    # English ICU data belongs directly below Internationalization at runtime.
    intl = Path("Content/Internationalization")
    english = engine / intl / "English"
    for folder in (english / "icudt78l", engine / "Content/Localization/Engine/en"):
        for path in folder.rglob("*"):
            if path.is_file():
                dest = (stage_ue / intl / path.relative_to(english)
                        if path.is_relative_to(english) else stage_ue / path.relative_to(engine))
                mount(path, dest)
    shutil.copytree(engine / "Config", stage_ue / "Config")
    shutil.copyfile(root / NAME / DESCRIPTOR, stage_project / DESCRIPTOR)
    write(stage_project / "Config/DefaultEngine.ini", ENGINE)
    write(stage_project / "Config/DefaultInput.ini", INPUT)
    for ini in ("DefaultGame.ini", "DefaultGameUserSettings.ini"):
        shutil.copyfile(root / NAME / "Config" / ini, stage_project / "Config" / ini)
    print("Private linked Development runtime at", staged)


def smoke(root, opt):
    require(re.fullmatch(r"[A-Za-z0-9_]+", opt.camera), "Use a map actor name")
    game = root / ("stage-routes" if opt.routes else "stage")
    binary = game / "Engine/Binaries/Linux/UnrealGame"
    require(binary.is_file(), "Run stage first")
    settings = [f"sg.{name}Quality 2" for name in QUALITY]
    commands = ["DisableAllScreenMessages", *settings, "r.ScreenPercentage 100",
                "EnableCheats", f"viewactor {opt.camera}", "defer camera Default"]
    commands += ["defer defer " + var for var in (*PROBE, *(f"sg.{name}Quality" for name in QUALITY))]
    commands += ["defer " * 92 + "getall PlayerCameraManager CameraCachePrivate",
                 "defer " * 96 + "shot", "defer " * 112 + "quit"]
    if opt.exec_file:
        commands = [s.strip() for s in opt.exec_file.read_text().splitlines() if s.strip()]
        require(any(s.lower().endswith("quit") for s in commands), "Include a quit command")
    require(re.fullmatch(r"[a-z0-9_-]+", opt.label), "Use a simple log label")
    require(re.fullmatch(r"/Game/(?:[A-Za-z0-9_]+/)*[A-Za-z0-9_]+", opt.level),
            "Use a simple game map package name")
    level = opt.level + ("?SpectatorOnly=1" if opt.spectator else "")
    args = [binary, game / NAME / DESCRIPTOR, level,
            "-RenderOffscreen", "-vulkan", "-sm6", "-NoScreenMessages",
            "-NoVSync", "-Windowed", "-ForceRes", "-NoSteam",
            "-NoLoadingScreen", f"-ResX={opt.width}", f"-ResY={opt.height}",
            "-ExecCmds=" + ",".join(commands)]
    if not opt.stream:
        args.append("-NoTextureStreaming")
    if opt.fps:
        args += ["-UseFixedTimeStep", "-FixedSeed", f"-fps={opt.fps}"]
    started = time.time_ns()
    run(root, opt.label, args, opt.timeout)
    shots = sorted(p for p in (game / NAME / "Saved/Screenshots").rglob("*.png")
                   if p.stat().st_mtime_ns >= started)
    require(shots or opt.exec_file, "The run returned without a new screenshot. Inspect runtime log.")
    if shots:
        print("Runtime screenshot", shots[-1])



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("check", "prepare", "cook", "stage", "smoke"))
    parser.add_argument("--engine", type=Path, required=True, help="Local Engine directory")
    parser.add_argument("--work", type=Path, required=True, help="Private disposable working area")
    parser.add_argument("--source", type=Path, help="Staged Lower Sector project, input only")
    parser.add_argument("--cores", type=int, default=4, choices=range(3, 9))
    parser.add_argument("--timeout", type=int, default=1800)
    parser.add_argument("--iterate", action="store_true")
    parser.add_argument("--routes", action="store_true", help="Include both sequenced maps and use a separate stage")
    parser.add_argument("--spectator", action="store_true", help="Start without a visible default player")
    parser.add_argument("--camera", default="CineCameraActor_1")
    parser.add_argument("--stream", action="store_true", help="Enable runtime texture streaming")
    parser.add_argument("--level", default=LEVEL, help="Override the cooked map for playback")
    parser.add_argument("--label", default="smoke", help="Log name for a runtime capture")
    parser.add_argument("--fps", type=int, help="Fixed simulation rate, separate from throughput")
    parser.add_argument("--exec-file", type=Path, help="Trusted local console commands, one per line")
    parser.add_argument("--width", type=int, default=1920)
    parser.add_argument("--height", type=int, default=1080)
    args = parser.parse_args()
    engine, root = args.engine.resolve(), args.work.resolve()
    require(not root.is_relative_to(engine) and not engine.is_relative_to(root),
            "Use a scratch directory separate from the UE installation")
    require(not any(c in str(root) for c in ('"', '\n', '\r', ',')),
            "Use a plain path without quotes, commas or newlines")
    if args.action in ("prepare", "check"):
        require(args.source is not None, "Supply --source")
        prepare(engine, root, args.source.resolve(), args.action == "prepare")
        return
    info = version(engine)
    guard = json.loads((root / ".parity").read_text())
    require(guard["engine"] == info["Changelist"] and guard["map_sha256"] == MAP_SHA,
            "The prepared project has changed engines or input maps")
    if args.action == "cook":
        cook(engine, root, args)
    elif args.action == "stage":
        stage(engine, root, args.routes)
    else:
        smoke(root, args)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        sys.exit(str(exc))
