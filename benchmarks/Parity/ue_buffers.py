#!/usr/bin/env python3
"""Dump High-setting material buffers with an isolated UnrealEditor -game session.

The packaged test excludes these debug shaders. The files are diagnostic
observations only, separate from the packaged UnrealGame performance test.
"""
import argparse
from contextlib import redirect_stdout
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

import ue_cook as game
from manifest import CVARS, TARGET, diagnostic_log


TARGETS = ("BaseColor", "WorldNormal", "Roughness", "Metallic", "SceneDepthWorldUnits")


SPECTATOR = "?SpectatorOnly=1"


def commands(stable=False, spectator=False):
    cmd = ["DisableAllScreenMessages", *(f"sg.{name}Quality 2" for name in game.QUALITY),
           "r.ScreenPercentage 100", "EnableCheats", "viewactor CineCameraActor_1",
           "defer camera Default"]
    if stable:
        cmd.append("r.AntiAliasingMethod 0")
    if spectator:
        cmd += ["defer " * 25 + "getall PlayerController Pawn",
                "defer " * 26 + "getall PlayerController SpectatorPawn"]
    cmd += ["defer defer " + x for x in (*game.PROBE, "r.BufferVisualizationOverviewTargets",
                                        "r.BufferVisualizationDumpFramesAsHDR", "r.BufferVisualizationDumpFrames")]
    for n, command in (
        (92, "getall PlayerCameraManager CameraCachePrivate"), (96, "shot"),
        (108, "viewactor CineCameraActor_0"), (109, "camera Default"),
        (200, "getall PlayerCameraManager CameraCachePrivate"), (204, "shot"), (230, "quit"),
    ):
        cmd.append("defer " * n + command)
    return cmd


def stage(engine, root, source, seed):
    game.version(engine)
    game.require((engine / "Binaries/Linux/UnrealEditor").is_file(), "Missing UnrealEditor")
    game.require(not (source / "Content/LS_Mod").is_symlink(), "Use a real source directory")
    items = game.inventory(source)
    game.require(not root.is_relative_to(engine) and not root.is_relative_to(source)
                 and not source.is_relative_to(root), "Use disjoint private scratch")
    game.require(not root.exists() or not any(root.iterdir()), "Expected fresh scratch")
    game.require(not any(s in str(root) for s in ('"', '\n', '\r', ',')), "Use a simple path")
    if seed:
        game.require(not root.is_relative_to(seed.resolve()) and seed.is_dir(),
                     "Use a separate, trusted file-based cache")
    repo = root / game.NAME
    (repo / "Content").mkdir(parents=True)
    (root / "logs").mkdir()
    # Only the trusted source LS_Mod assets. Never link the whole project,
    # its scripts, configuration, plug-ins or scratch. No package saves.
    (repo / "Content/LS_Mod").symlink_to(source / "Content/LS_Mod", target_is_directory=True)
    ddc = root / "ddc"
    if seed:
        shutil.copytree(seed, ddc)
    else:
        ddc.mkdir()
    game.write(repo / game.DESCRIPTOR, {
        "FileVersion": 3, "EngineAssociation": "5.9",
        "Plugins": [{"Name": p, "Enabled": False} for p in game.DISABLED],
    })
    settings = ("r.BufferVisualizationOverviewTargets=" + ",".join(TARGETS) +
                "\nr.BufferVisualizationDumpFramesAsHDR=1\nr.BufferVisualizationDumpFrames=1\n")
    game.write(repo / "Config/DefaultEngine.ini", game.ENGINE + settings + game.COOK.format(ddc=ddc))
    game.write(repo / "Config/DefaultInput.ini", game.INPUT)
    game.write(repo / "Config/DefaultGameUserSettings.ini", "[ScalabilityGroups]\nsg.ResolutionQuality=100\n"
               + "".join(f"sg.{name}Quality=2\n" for name in game.QUALITY))
    print("Validated", len(items), "packages", file=sys.stderr, flush=True)


def capture(engine, root, timeout, stable=False, spectator=False):
    desc = root / game.NAME / game.DESCRIPTOR
    url = game.LEVEL + (SPECTATOR if spectator else "")
    args = [engine / "Binaries/Linux/UnrealEditor", desc, url, "-game",
            "-RenderOffscreen", "-vulkan", "-sm6", "-NoScreenMessages",
            "-NoVSync", "-Windowed", "-ForceRes", "-NoSteam", "-NoTextureStreaming",
            "-NoLoadingScreen", "-NoAssetRegistryCache", "-DDC=LocalParity",
            "-NoDataValidation", "-NoAsyncLoadingThread", "-NoThreadTimeout",
            "-NoWatchdog", "-DisableAllScreenMessages", "-ResX=1920", "-ResY=1080",
            "-CoreLimit=4", "-CoreLimitPhysical=4", "-ExecCmds=" + ",".join(commands(stable, spectator))]
    with redirect_stdout(sys.stderr):
        game.run(root, "buffers", args, timeout)
    folder = desc.parent / "Saved/Screenshots/LinuxEditor"
    for target in TARGETS:
        files = sorted(folder.glob("*_" + target + ".exr"))
        game.require(len(files) == 2, f"Expected two EXRs for {target}, found {len(files)}")
    print("Captured", folder, file=sys.stderr)


def validate_spectator(log, spectator):
    """Check the loaded map URL and controller state, independent of the requested commands."""
    maps = re.findall(r"LogLoad: LoadMap:\s*(\S+)", log)
    options = maps[-1].split("?") if maps else [""]
    values = [s for s in options[1:] if s.lower().startswith("spectatoronly=")]
    game.require(values == ([SPECTATOR[1:]] if spectator else []), "Unexpected spectator setting")
    if not spectator:
        return
    game.require(options[0] == game.LEVEL, "Unexpected spectator level")
    pattern = (r"(?:^|\])\d+\)\s+\w*PlayerController\s+" + re.escape(game.LEVEL)
               + r"\.\w+:PersistentLevel\.(\w+)\.(Pawn|SpectatorPawn)\s*=\s*([^\r\n]+)")
    observations = re.findall(pattern, log, flags=re.M)
    owners = {key[0] for key in observations}
    game.require(len(owners) == 1, "Missing or ambiguous spectator controller")
    body = [v.strip() for _, key, v in observations if key == "Pawn"]
    view = [v.strip() for _, key, v in observations if key == "SpectatorPawn"]
    game.require(body == ["None"], "Controller has a player body or was not observed")
    game.require(len(view) == 1 and ".SpectatorPawn_" in view[0], "Missing spectator pawn")


def validate_settings(log, stable=False, spectator=False):
    record = diagnostic_log(log)
    validate_spectator(log, spectator)
    game.require(record["editor"] and not record["unrealGame"]
                 and record["loadedOriginalLevel"] and record["configuration"] == "Development",
                 "Expected a diagnostic UnrealEditor Development game log")
    game.require(record["requestedOutput"] == TARGET["output"]
                 and record["shaderPlatform"] == TARGET["platform"]
                 and record["groupsObserved"] == TARGET["groups"],
                 "Expected High, 1920 × 1080 Vulkan SM6")
    # Keep every mip resident for material inspection. Never use these
    # diagnostic shots for a timed streaming comparison.
    configured = CVARS | {"r.TextureStreaming": 0}
    if stable:
        configured["r.AntiAliasingMethod"] = 0
    for key, value in configured.items():
        game.require(record["cvarsQueried"].get(key) == value, f"Missing or different {key}")
    settings = {
        "r.BufferVisualizationOverviewTargets": ",".join(TARGETS),
        "r.BufferVisualizationDumpFramesAsHDR": "1",
        "r.BufferVisualizationDumpFrames": "1",
    }
    for key, value in settings.items():
        queries = re.findall(r'(?:^|\])' + re.escape(key) + r'\s*=\s*"([^"]+)"', log, flags=re.M)
        game.require(queries and queries[-1] == value, f"Expected {key} = {value}")
    return record


def check_stream(stream, exr):
    game.require((stream["width"], stream["height"]) == (1920, 1080),
                 "Expected a 1920 × 1080 image")
    expected = "exr" if exr else "png"
    game.require(stream["codec_name"] == expected, "Unexpected file format")
    if exr:
        game.require(stream["pix_fmt"] in ("gbrapf16le", "gbrpf16le", "gbrapf32le", "gbrpf32le"),
                     "Expected float EXR")


def validate(root, inputs, stable=False, spectator=False):
    from lower_inputs import observations

    source = root / "logs/buffers.stdout"
    record = validate_settings(source.read_text(encoding="utf-8", errors="replace"), stable, spectator)
    known = json.loads(inputs.read_text(encoding="utf-8"))["cameras"]
    views = ("street", "bridge")
    poses = observations(source)
    game.require(poses == [known[k]["logged_pose"] for k in views],
                 "Observed camera order, pose or FOV changed")
    folder = root / game.NAME / "Saved/Screenshots/LinuxEditor"
    images = {}
    for i, view in enumerate(views):
        images[view] = {}
        for target in ("image", *TARGETS):
            suffix = ".png" if target == "image" else "_" + target + ".exr"
            path = folder / f"ScreenShot{i:05d}{suffix}"
            game.require(path.is_file() and not path.is_symlink(), f"Missing capture {path.name}")
            info = subprocess.check_output([
                "ffprobe", "-loglevel", "error", "-select_streams", "v:0", "-show_entries",
                "stream=codec_name,pix_fmt,width,height", "-of", "json", str(path),
            ])
            stream, = json.loads(info)["streams"]
            check_stream(stream, target != "image")
            images[view][target] = {"filename": path.name, "sha256": game.sha(path), **stream}
    for target in ("image", *TARGETS):
        game.require(images["street"][target]["sha256"] != images["bridge"][target]["sha256"],
                     f"Both views have the same {target} data")
    return {
        "schema": 1,
        "scope": "Offscreen editor -game diagnostics. Separate packaged UnrealGame frame timings.",
        "mode": ("No anti-aliasing (diagnostic)" if stable else "High, TSR at 100%")
                + (" with spectator" if spectator else ""),
        "runtime": record,
        "views": {k: {"pose": poses[i], "files": images[k]} for i, k in enumerate(views)},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--source", type=Path)
    parser.add_argument("--seed", type=Path, help="Optional trusted DDC for this map")
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--stable", action="store_true", help="Disable anti-aliasing for registration")
    parser.add_argument("--spectator", action="store_true", help="Use a spectator instead of spawning the player body")
    parser.add_argument("--verify", action="store_true", help="Audit saved captures without launching UE")
    parser.add_argument("--inputs", type=Path, default=Path(__file__).with_name("lower-inputs.json"))
    args = parser.parse_args()
    root = args.work.resolve()
    if not shutil.which("ffprobe"):
        parser.error("The image check needs ffprobe on PATH")
    if not args.verify:
        if not (args.engine and args.source):
            parser.error("Set --engine and --source or use --verify")
        engine = args.engine.resolve()
        stage(engine, root, args.source.resolve(), args.seed)
        try:
            capture(engine, root, args.timeout, args.stable, args.spectator)
        finally:
            link = root / game.NAME / "Content/LS_Mod"
            if link.is_symlink():
                link.unlink()
    print(json.dumps(validate(root, args.inputs, args.stable, args.spectator), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
