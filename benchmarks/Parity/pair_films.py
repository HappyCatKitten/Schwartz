"""Join the two native passes. One stream keeps both views on the same tick.

The optional public preview is intentionally smaller than the retained originals.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess

from film_report import read, require, sha, stream as probe_stream, decode


def repeat_metrics(folder, name):
    """Measure separate-source repeat error before movie compression."""
    folder = folder / "Unreal" / name
    replay = read(folder/"replay.json")
    require(replay["route"] == name and replay["first"] == 0 and replay["stop"] == 1200
            and replay["shift"] == 1, "The film does not cover the expected route")
    require(sha(folder/"replay.mp4") == replay["movieSha256"], "Unexpected game film")
    require(len(replay["rgbSha256"]) == 1200, "Incomplete game readbacks")
    repeats = sorted(read(folder/"repeat.json")["samples"], key=lambda r:r["frame"])
    controls = {"street": [0,430,431,510,718,719,720,721,1199],
                "bridge": [0,598,599,600,601,733,734,810,1199]}
    require([r["frame"] for r in repeats] == controls[name], "Unknown control selection")
    for item in repeats:
        i = item["frame"]
        require(item["actualRGB"] == replay["rgbSha256"][i], "Wrong reference pairing")
    errors = [item["rgbMAE"] for item in repeats]
    nearest = sum(r["rgbMAE"] < min(r["neighbors"].values()) for r in repeats)
    return dict(rawFrames=len(replay["rgbSha256"]), distinct=len(set(replay["rgbSha256"])),
                closestAmongNeighbors=nearest, rawRGBMeanAbsoluteError=sum(errors)/len(errors),
                worstControl=max(errors), samples=repeats)


def combine(folder, dest, name):
    """Preserve exactly the first and last frame, with neither interpolation nor duplication."""
    movies = [folder / part / name / "replay.mp4" for part in ("Unreal","Schwartz")]
    measurements = repeat_metrics(folder, name)
    for path in movies:
        probe_stream(path, 1200)
    dest.mkdir(parents=True, exist_ok=True)
    file = dest / ("quality-01-" + name + ".mp4")
    require(not file.exists(), "Use a fresh destination for compressed movies")
    scale = "scale=960:540:flags=lanczos:in_color_matrix=bt601:out_color_matrix=bt709,setsar=1"
    graph = f"[0:v]{scale}[a];[1:v]{scale}[b];[a][b]hstack=inputs=2:shortest=1[out]"
    subprocess.run(["ffmpeg","-v","error","-nostdin","-n",
                    "-threads","2","-i",movies[0],"-threads","2","-i",movies[1],
                    "-filter_complex_threads","2","-filter_complex",graph,
                    "-map","[out]","-an","-c:v","libx264","-preset","medium","-threads","3",
                    "-g","60","-bf","2","-crf","20","-maxrate","4100k","-bufsize","6000k",
                    "-colorspace","bt709","-color_trc","bt709","-color_primaries","bt709",
                    "-pix_fmt","yuv420p","-movflags","+faststart",file],check=True)
    stream = probe_stream(file, 1200, width=1920, height=540)
    decoded = decode(file, 1200)
    require(decoded["largestMeanChangeAt"] == (720 if name=="street" else 600), "Unexpected cut")
    return dict(route=name, referenceRepeat=measurements, stream=stream, decoded=decoded,
                bytes=file.stat().st_size, sha256=sha(file),
                sources=[sha(path) for path in movies])


if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root", required=True, type=Path)
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--route", required=True, choices=["street","bridge"])
    p.add_argument("--report", required=True, type=Path)
    o=p.parse_args()
    require(shutil.which("ffmpeg") and shutil.which("ffprobe"), "Install FFmpeg first")
    report = combine(o.root, o.out, o.route)
    o.report.write_text(json.dumps(report,indent=2)+"\n")
    print(o.route, report["stream"], report["bytes"], flush=True)
