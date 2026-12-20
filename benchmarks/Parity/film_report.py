"""Verify complete browser renders and two independent forms of replay evidence."""
import argparse
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import re
import subprocess

import numpy as np


def require(value, message):
    if not value:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text())


def stream(path, frames, width=1920, height=1080):
    fields = ("stream=codec_name,width,height,pix_fmt,r_frame_rate,avg_frame_rate,"
              "nb_frames,duration,time_base:packet=pts,duration")
    args = ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
            fields, "-of", "json", path]
    probe = json.loads(subprocess.check_output(args))
    data = probe["streams"][0]
    require(data["codec_name"] == "h264" and data["pix_fmt"] == "yuv420p", "Video format")
    require((data["width"], data["height"]) == (width, height), "Video dimensions")
    require(data["r_frame_rate"] == data["avg_frame_rate"] == "60/1", "Unexpected video cadence")
    require(int(data["nb_frames"]) == frames and abs(float(data["duration"]) - frames/60) < 1e-5,
            "Incomplete stream")
    packets = sorted(probe["packets"], key=lambda p: p["pts"])
    require(len(packets) == frames, "Incomplete packet table")
    step = Fraction(1, 60) / Fraction(data["time_base"])
    for i, packet in enumerate(packets):
        require(packet["pts"] == i*step and packet["duration"] == step, "Presentation time mismatch")
    return data


def decode(path, frames):
    """Decode every frame and check 160×90 grayscale thumbnails in memory."""
    args = ["ffmpeg", "-v", "error", "-nostdin", "-xerror", "-threads", "2",
            "-filter_threads", "1", "-i", path, "-map", "0:v:0", "-fps_mode", "passthrough",
            "-vf", "scale=160:90:flags=area,format=gray", "-f", "rawvideo", "pipe:1"]
    raw = subprocess.check_output(args)
    require(len(raw) == frames * 160 * 90, "Video decode count mismatch")
    pixels = np.frombuffer(raw, np.uint8).reshape(frames, -1)
    ranges = np.ptp(pixels, axis=1)
    changes = [np.abs(a.astype(np.int16) - b).mean() for a, b in zip(pixels, pixels[1:])]
    require(min(ranges) > 10, "Blank or nearly uniform frame")
    return dict(frames=frames, minimumGrayRange=int(min(ranges)),
                repeatedAdjacentThumbnails=changes.count(0),
                largestMeanChangeAt=int(np.argmax(changes))+1)


def hashes(doc):
    records = doc["captures"]
    ids = [s["frame"] for s in records]
    require(ids == sorted(set(ids)), "Out of order or duplicate frames")
    require(all(re.fullmatch(r"[a-f0-9]{64}", s["sha256"]) for s in records), "Unexpected hash value")
    return {s["frame"]: s["sha256"] for s in records}


def compare(current, checked):
    a, b = hashes(current), hashes(checked)
    mismatches = [i for i in b if a.get(i) != b[i]]
    stamps = {s["frame"]: s for s in current["samples"]}
    differing = [s["frame"] for s in checked["samples"] if stamps.get(s["frame"]) != s]
    for key in ("backend", "quality", "taa", "origin", "fps", "size", "warmup",
                "lamp", "indexSha256", "routeSha256"):
        require(current["meta"][key] == checked["meta"][key], "Replay settings changed at " + key)
    return dict(comparedFrames=len(b), differentFrames=mismatches, matchedFrames=len(b)-len(mismatches),
                comparedTelemetry=len(checked["samples"]), differentTelemetry=differing)


def inspect(full, repeat, reference, name):
    video = full / name / "replay.mp4"
    source = full / name / "replay.json"
    initial = reference / (name + "-replay.json")
    shorter = repeat / name / "replay.json" if repeat else full / name / "repeat.json"
    main, archive, again = map(read, [source, initial, shorter])
    for doc, count in ((main, 1200), (again, 60)):
        require(doc["meta"]["frames"] == count and list(hashes(doc)) == list(range(count)),
                "Incomplete readback sequence")
        require(doc["meta"]["name"] == name and doc["meta"]["quality"] == 3 and
                doc["meta"]["backend"] == "webgpu", "Changed route or settings")
    require(len(main["samples"]) == len(archive["samples"]) == 48, "Unexpected telemetry count")
    expected = {"street": [0, 430, 431, 510, 719, 720, 1199],
                "bridge": [0, 599, 600, 733, 734, 785, 1199]}
    require(list(hashes(archive)) == expected[name], "Unexpected archive stamps")
    require([s["frame"] for s in again["samples"]] == [0, 1, 26], "Missing repeat stamps")
    info = stream(video, 1200)
    decoded = decode(video, 1200)
    old, second = compare(main, archive), compare(main, again)
    old["frameIndices"] = list(hashes(archive))
    old["recordSha256"] = sha(initial)
    second["frameRangeInclusive"] = [0, 59]
    second["recordSha256"] = sha(shorter)
    return dict(route=name, stream=info, decoded=decoded, bytes=video.stat().st_size,
                mp4Sha256=sha(video), replaySha256=sha(source),
                distinctRawFrames=len(set(hashes(main).values())),
                archivedReadbacks=old, repeatReadbacks=second)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", type=Path, required=True, help="directory with both full route films")
    parser.add_argument("--repeat", type=Path, help="repeat directory, defaults to repeat.json beside each film")
    parser.add_argument("--reference", type=Path, default=Path(__file__).parent)
    opt = parser.parse_args()
    reports = [inspect(opt.full, opt.repeat, opt.reference, name) for name in ("street", "bridge")]
    print(json.dumps(dict(schema=1, scope="SHA-256 matches use the original RGBA8 readbacks before H.264. "
                          "Each 60-frame prefix was rerun in a new browser and includes all frames 0 through 59.",
                          routes=reports), indent=2))
    if any(record[key] for run in reports for record in (run["archivedReadbacks"], run["repeatReadbacks"])
           for key in ("differentFrames", "differentTelemetry")):
        raise SystemExit(2)
