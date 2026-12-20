#!/usr/bin/env python3
"""Replay the private Lower Sector Level Sequences in a staged UnrealGame."""
import argparse
import json
from pathlib import Path
import re
import time

import ue_cook as game
from make_sequences import HERE, NAMES, LEAD, TAIL
import route

POSE = "getall PlayerCameraManager CameraCachePrivate"
LIGHT = "getall PointLightComponent Intensity"


def sample_frames(name):
    samples = json.loads((HERE / (name+"-replay.json")).read_text())["samples"]
    return [s["frame"] for s in samples]


def plan(name, mode, shift, resident, shots=()):
    game.require(name in NAMES, "Unknown route")
    settings = ["DisableAllScreenMessages", *[f"sg.{q}Quality 2" for q in game.QUALITY],
                "r.ScreenPercentage 100", "r.VSync 0", "t.MaxFPS 0", "EnableCheats"]
    csv = []
    end = LEAD + route.FRAMES + TAIL - 2
    game.require(len(set(shots)) == len(shots), "Duplicate shot request")
    if mode != "timed":
        settings.extend(["defer defer " + x for x in (*game.PROBE, *[f"sg.{q}Quality" for q in game.QUALITY])])
        csv += ["46:getall PlayerController Pawn", "47:getall PlayerController SpectatorPawn"]
        stamps = sample_frames(name)
        if mode == "probe":
            end = 150
            game.require(not shots, "Use verify for screenshots")
            stamps = [-3, -2, -1, 0, 1, 2, 10, 26, 45]
            csv.extend(["64:getall LevelSequenceActor PlaybackSettings",
                        "65:getall CameraActor CameraComponent", "70:getall PointLightComponent Intensity",
                        "110:getall CameraActor bHidden"])
        for frame in stamps:
            i = LEAD + shift + frame
            csv.append(f"{i}:{POSE}")
            if frame in (0, 430, 431, 510, 588, 589, 600, 720, 733, 734, 919, 920, 1199):
                csv.append(f"{i}:{LIGHT}")
        for frame in shots:
            game.require(0 <= frame < route.FRAMES, "Invalid screenshot stamp")
            # Dispatch before the world tick. CameraCachePrivate still reflects the preceding draw.
            csv.append(f"{LEAD + shift + frame - 1}:shot")
    else:
        game.require(not shots, "Capture screenshots separately from timing")
    args = ["/Game/Parity/" + name.title() + "?SpectatorOnly=1",
            "-RenderOffscreen", "-vulkan", "-sm6", "-NoScreenMessages", "-NoVSync",
            "-ForceRes", "-Windowed", "-NoSteam", "-NoLoadingScreen", "-ResX=1920", "-ResY=1080",
            "-ExecCmds=" + ",".join(settings), "-UseFixedTimeStep", "-FixedSeed", "-fps=60",
            "-csvGpuStats", "-csvCompression=0", "-csvCategories=RHI,DrawCall",
            "-csvCaptureFrames=" + str(end), "-ExitAfterCsvProfiling"]
    if resident:
        args.append("-NoTextureStreaming")
    if csv:
        args.append("-csvExecCmds=" + ",".join(csv))
    return args


def replay(work, name, label, mode, shift, resident, shots, timeout):
    root = work.resolve()
    stage = root / "stage-routes"
    binary = stage / "Engine/Binaries/Linux/UnrealGame"
    game.require(binary.is_file() and (root / ".parity").is_file(), "Stage both routes first")
    game.require(re.fullmatch(r"[a-z0-9-]+", label), "Use simple lowercase log names")
    game.require(not (root / "logs" / (label+".stdout")).exists(), "Choose a fresh run label")
    args = [binary, stage/game.NAME/game.DESCRIPTOR, *plan(name, mode, shift, resident, shots)]
    launch = [str(x) for x in args] + game.COMMON + [str(root/"logs"/(label+".log"))]
    game.require(sum(len(x.encode())+3 for x in launch) < 16200,
                 "Too many capture commands. Use fewer shots per run")
    start = time.time_ns()
    game.run(root, label, args, timeout)
    profiles = [p for p in (stage/"Engine/Saved/Profiling/CSV").glob("*.csv")
                if p.stat().st_size and p.stat().st_mtime_ns >= start]
    game.require(len(profiles) == 1, "Missing or ambiguous profile")
    print("Capture file", profiles[0])
    paths = [shot for pkg in (game.NAME, "Engine")
             for shot in (stage/pkg/"Saved/Screenshots").rglob("*.png")
             if shot.stat().st_mtime_ns >= start]
    game.require(len(paths) == len(shots), "Not all requested frames were captured")
    for frame, shot in zip(sorted(shots), sorted(paths, key=lambda x:x.stat().st_mtime_ns)):
        print("Screenshot", frame, shot)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, required=True, help="Local UE cook work area")
    parser.add_argument("--route", choices=NAMES, required=True)
    parser.add_argument("--mode", choices=("probe", "verify", "timed"), required=True)
    parser.add_argument("--label", required=True, help="Fresh local log prefix")
    parser.add_argument("--shift", type=int, default=1, choices=range(-5, 6))
    parser.add_argument("--resident", action="store_true", help="Disable texture streaming")
    parser.add_argument("--shots", type=int, nargs="*", default=[])
    parser.add_argument("--timeout", type=int, default=600)
    opt = parser.parse_args()
    replay(opt.work, opt.route, opt.label, opt.mode, opt.shift, opt.resident, opt.shots, opt.timeout)
