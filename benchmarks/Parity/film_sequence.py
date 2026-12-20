#!/usr/bin/env python3
"""Stream a private packaged camera run to an H.264 proof movie with frame digests.

This is an offline image capture. Never include screenshot runs in timing results.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import time
from io import BytesIO

from PIL import Image

from make_sequences import LEAD, NAMES, TAIL
import play_sequence
import route
import ue_cook as game


def command(name, first, stop, shift):
    game.require(0 <= first < stop <= route.FRAMES, "Invalid clip bounds")
    args = play_sequence.plan(name, "timed", shift, False)
    args = [v for v in args if not v.startswith(("-csvCaptureFrames=", "-csvCategories="))
            and v != "-csvGpuStats"]
    events = ",".join(f"{LEAD + shift + i - 1}:shot" for i in range(first, stop))
    args += [f"-csvCaptureFrames={LEAD+stop+TAIL-2}", "-csvExecCmds="+events]
    return args


def check_resources(folder):
    game.require(shutil.disk_usage(folder).free > 200 * 2**20, "Less than 200 MiB free, stopping capture")
    # Off-screen Vulkan and the OS can share RAM. Exit before starving the host.
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        for line in meminfo.read_text().splitlines():
            if line.startswith("MemAvailable:"):
                game.require(int(line.split()[1]) >= 2509 * 1024, "Less than 2.45 GiB available")
                break


def wait_frame(path, task, deadline):
    while time.monotonic() < deadline:
        check_resources(path.parent)
        if path.is_file() and not path.is_symlink() and path.stat().st_size > 32:
            with path.open("rb") as f:
                f.seek(-8, 2)
                if f.read() == b"IEND\xaeB\x60\x82":
                    return path.read_bytes()
        if task.poll() is not None:
            raise RuntimeError(f"Ended without a complete screenshot {path.name}")
        time.sleep(.025)
    raise RuntimeError(f"Timed out on {path.name}")


def inspect_png(data):
    with Image.open(BytesIO(data)) as img:
        game.require(img.format == "PNG" and img.size == (1920, 1080), "Unexpected screenshot")
        pixels = img.convert("RGB")
        game.require(any(hi-lo > 10 for lo, hi in pixels.getextrema()), "Blank frame")
        return hashlib.sha256(pixels.tobytes()).hexdigest()


def encode(out, folder, count, task, deadline, observer=None):
    stamps, consumed = [], []
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-n", "-threads", "1",
           "-f", "image2pipe", "-vcodec", "png", "-framerate", "60", "-i", "pipe:0",
           "-an", "-c:v", "libx264", "-threads", "3", "-preset", "veryfast",
           "-pix_fmt", "yuv420p", "-crf", "17", "-movflags", "+faststart", str(out)]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE) as encoder:
        try:
            for i in range(count):
                path = folder / f"ScreenShot{i:05d}.png"
                # First frame can include a deliberate, long pre-roll.
                data = wait_frame(path, task, min(deadline, time.monotonic() + (180 if i == 0 else 45)))
                digest = inspect_png(data)
                if observer:
                    observer(i, data)
                encoder.stdin.write(data)
                encoder.stdin.flush()
                stamps.append(digest)
                # Retain this run's names until exit to avoid sequence number reuse.
                # Other runs, original assets and user captures are never consumed.
                game.require(not path.is_symlink(),
                             "Unsafe screenshot path")
                with path.open("r+b") as f:
                    game.require(hashlib.sha256(f.read()).digest() == hashlib.sha256(data).digest(),
                                 "Concurrent writer in the private screenshot folder")
                    f.truncate(0)
                consumed.append(path)
                if i % 60 == 0:
                    print(i+1, "of", count, "frames", flush=True)
        finally:
            encoder.stdin.close()
        game.require(encoder.wait() == 0, "Movie encoder failed")
    game.require(task.wait(timeout=max(1., deadline-time.monotonic())) == 0,
                 "UnrealGame did not exit cleanly")
    for path in consumed:
        if not path.is_symlink() and path.is_file() and not path.stat().st_size:
            path.unlink()
    return stamps


def capture(work, engine, out, name, first, stop, shift, label, timeout, reference=None):
    root, dest = work.resolve(), out.resolve()
    game.require(re.fullmatch(r"[a-z0-9-]+", label), "Use simple lowercase log names")
    info = game.version(engine.resolve())
    guard = json.loads((root / ".parity").read_text())
    game.require(guard["engine"] == info["Changelist"] and guard["map_sha256"] == game.MAP_SHA,
                 "Cooked project metadata mismatch")
    stage = root / ("film-" + label)
    binary = stage / "Engine/Binaries/Linux/UnrealGame"
    game.require(not (root / "logs" / (label+".stdout")).exists(), "Choose a fresh run label")
    args = [binary, stage/game.NAME/game.DESCRIPTOR, *command(name, first, stop, shift)]
    game.require(sum(len(str(s).encode())+3 for s in args + game.COMMON) + len(str(root)) + 128 < 16200,
                 "Movie command too long. Render shorter sections with --first and --stop.")
    game.require(shutil.which("ffmpeg") and shutil.which("ffprobe"), "Install ffmpeg with libx264")
    game.stage(engine.resolve(), root, routes=True, stage_name=stage.name)
    folder = stage/"Engine/Saved/Screenshots/Linux"
    folder.mkdir(exist_ok=False, parents=True)
    game.require(folder.resolve().is_relative_to(stage) and not folder.is_symlink(),
                 "Use an isolated screenshot directory")
    dest.mkdir(parents=True, exist_ok=False)
    movie = dest/"replay.mp4"
    check_resources(folder)
    deadline = time.monotonic()+timeout
    log = root / "logs" / (label + ".log")
    observer = None
    if reference is not None:
        from frame_repeat import Reference
        observer = Reference(reference, first, stop)
    args = [str(x) for x in args] + game.COMMON + [f"-AbsLog={log}"]
    game.write(log.with_suffix(".args.json"), args)
    with log.with_suffix(".stdout").open("xb") as outlog:
        with subprocess.Popen(args, cwd=root, env=game.isolated_env(root), stdin=subprocess.DEVNULL,
                              stdout=outlog, stderr=subprocess.STDOUT) as task:
            try:
                hashes = encode(movie, folder, stop-first, task, deadline, observer)
            finally:
                # A failed encoder must not leave the runtime producing screenshots.
                if task.poll() is None:
                    task.terminate()
                    try:
                        task.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        task.kill()
                        task.wait()
    measured = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-of", "json", "-select_streams", "v:0", "-show_entries",
        "stream=width,height,nb_frames,r_frame_rate,codec_name,duration", movie]))["streams"][0]
    game.require(int(measured["nb_frames"]) == stop-first and measured["r_frame_rate"]=="60/1",
                 "Unexpected movie duration")
    game.require(len(set(hashes)) > (stop-first)//2 or stop-first == 1, "Excessive duplicate frames")
    info = dict(schema=1, route=name, first=first, stop=stop, shift=shift, stream=measured,
                rgbSha256=hashes, movieSha256=game.sha(movie),
                scope="Packaged Linux game. Offline screenshot sequence. No real-time rate inferred.")
    (dest/"replay.json").write_text(json.dumps(info, indent=2)+"\n")
    if observer:
        (dest/"repeat.json").write_text(json.dumps(observer.report(), indent=2)+"\n")
    print(measured, flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--engine", type=Path, required=True)
    p.add_argument("--route", choices=NAMES, required=True)
    p.add_argument("--first", type=int, default=0)
    p.add_argument("--stop", type=int, default=route.FRAMES)
    p.add_argument("--shift", type=int, default=1)
    p.add_argument("--label", required=True)
    p.add_argument("--timeout", type=int, default=2400)
    p.add_argument("--reference", type=Path, help="Compare against a folder of earlier frame-numbered PNGs")
    o = p.parse_args()
    capture(o.work, o.engine, o.out, o.route, o.first, o.stop, o.shift, o.label, o.timeout, o.reference)
