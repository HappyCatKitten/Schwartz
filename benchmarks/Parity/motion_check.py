"""Compare live UnrealGame camera cache queries to a fixed Schwartz WebGPU replay."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import struct
import zlib

import numpy as np

import route

HERE = Path(route.__file__).resolve().parent
SIZE = (1920, 1080)
NUMBER = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?"
STAMP = re.compile(r"^(?:\[[\d.:-]+\])?\[\s*(\d+)\]\s*(.*)")
EVENT = re.compile(r'LogCsvProfiler: Display: CSVEvent "CsvExecCommand : getall '
                   r'(PlayerCameraManager CameraCachePrivate|PointLightComponent Intensity)" \[Frame (\d+)\]')
LIMITS = dict(positionMm=1, angleDeg=.001, lensDeg=.0001, projectionPx=1,
              clipElement=.002, simulationMs=.5)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return sha256(data).hexdigest()


def number(key, text):
    item = re.search(r"\b" + key + r"=(" + NUMBER + r")(?=[,\)]|$)", text, re.I)
    require(item and math.isfinite(float(item[1])), "Missing or invalid " + key)
    return float(item[1])


def camera(text):
    """Parse only the measured POV, excluding DesiredFOV and post-process overrides."""
    head = text.partition("PostProcessSettings=")[0]
    require("POV=(" in head and "ProjectionMode=Perspective" in head, "Expected perspective POV")

    def vector(field, keys, data=head):
        match = re.search(r"\b" + field + r"=\(([^()]*)\)", data)
        require(match, "Missing " + field)
        return [number(k, match[1]) for k in keys]

    fov = number("FOV", head)
    require(0 < fov < 180, "Invalid horizontal FOV")
    require(vector("OffCenterProjectionOffset", "XY", text) == [0, 0] and
            vector("AsymmetricCropFraction", "XYZW", text) == [1]*4 and
            number("CropFraction", text) == number("OverscanResolutionFraction", text) == 1,
            "Unsupported off-centre, cropped or overscanned view")
    return dict(timestamp=number("Timestamp", head), positionCm=vector("Location", "XYZ"),
                rotationDeg=vector("Rotation", ["Pitch", "Yaw", "Roll"]),
                hfovDeg=fov, aspect=number("AspectRatio", head),
                constrainAspect="bConstrainAspectRatio=True" in head)


def read_log(log, track):
    """Pair command events and measured objects on the same engine tick, including wrap at 1000."""
    package = track["map"]
    level = re.escape(package + "." + package.split("/")[-1] + ":PersistentLevel.")
    cam = re.compile(r"^\d+\) PlayerCameraManager " + level + r"PlayerCameraManager_\d+\.CameraCachePrivate\s*=\s*(.+)")
    lamp = re.compile(r"^\d+\) PointLightComponent " + level +
                      re.escape(track["lamp"] + "." + track["component"]) +
                      r"\.Intensity\s*=\s*(" + NUMBER + r")\s*$")
    poses, lights, events = {}, {}, {}
    viewport, scale, dynamic, options, resolution = None, None, None, set(), {}
    for line in log.splitlines():
        if line.startswith("LogInit: Command Line:"):
            options = set(s.casefold() for s in line.split() if s.startswith("-"))
        hit = re.search(r"Resizing viewport due to setres change, (\d+) x (\d+)", line)
        if hit:
            viewport = [int(hit[1]), int(hit[2])]
        stamp = STAMP.match(line)
        if not stamp:
            continue
        tick, text = int(stamp[1]), stamp[2]
        size = re.fullmatch(r'LogCsvProfiler: Display: Metadata set : systemresolution.res([xy])="(\d+)"', text)
        if size:
            resolution[size[1]] = int(size[2])
        screen = re.match(r'r\.ScreenPercentage\s*=\s*"?(' + NUMBER + r')"?(?:\s|$)', text)
        if screen:
            scale = float(screen[1])
        mode = re.match(r'r\.DynamicRes\.OperationMode\s*=\s*"?(\d+)"?(?:\s|$)', text)
        if mode:
            dynamic = int(mode[1])
        event = EVENT.match(text)
        if event:
            events[event[1].split()[0]] = (tick, int(event[2]))
        pose, power = cam.match(text), lamp.match(text)
        if not (pose or power):
            continue
        kind = "PlayerCameraManager" if pose else "PointLightComponent"
        current, frame = events.get(kind, (None, None))
        require(current == tick, "Unpaired runtime query for " + kind)
        target = poses if pose else lights
        require(frame not in target, "Duplicate runtime query for " + kind)
        target[frame] = camera(pose[1]) if pose else float(power[1])
    require(poses, "No live camera records for this map")
    system = [resolution.get("x"), resolution.get("y")]
    return dict(poses=poses, lights=lights, systemSize=system, viewport=viewport,
                screenPercentage=scale, dynamicResolutionMode=dynamic,
                fixedSeedRequested="-fixedseed" in options,
                fixed60Requested={"-usefixedtimestep", "-fps=60"} <= options)


def browser_seed(site, index_digest):
    """Read the actual SCWORLD header addressed by the player's content manifest."""
    source = (site / "index.html").read_bytes()
    require(digest(source) == index_digest, "Player differs from the recorded replay")
    node = re.search(rb'<script[^>]+id="stage"[^>]*>(.+?)</script>', source, re.S)
    require(node, "No hosted stage manifest")
    network = json.loads(node[1])["network"]
    key = network["sdk"]["project"]
    length = network["lengths"][key]
    require(0 < length < 16 << 20, "Unexpected project size")
    world = bytearray(length)
    for token, count, spans in network["shared"]:
        if not any(i == key for i, _, _ in spans):
            continue
        require(re.fullmatch("[0-9a-f]{64}", token), "Invalid chunk token")
        data = (site / "chunks" / (token + ".bin")).read_bytes()
        require(len(data) == count and digest(data) == token, "Chunk checksum mismatch")
        start = 0
        for i, offset, n in spans:
            if i == key:
                require(0 <= offset < offset+n <= length and start+n <= count, "Bad project span")
                world[offset:offset+n] = data[start:start+n]
            start += n
    dec = zlib.decompressobj(31)
    stage = dec.decompress(world, 32 << 20)
    require(dec.eof and stage.startswith(b"SCWORLD\x01"), "Expected compressed SCWORLD v1")
    seed = struct.unpack_from("<f", stage, 24)[0]
    require(seed.is_integer(), "Invalid stage seed")
    return {"stageSha256": digest(stage), "worldSeedFromAsset": int(seed)}


def eye(pose):
    return np.array(pose["positionCm"])[[0, 2, 1]] / 100


def equivalent(pose, size=SIZE):
    """UE camera in Schwartz world axes and depth range, forward-positive view space."""
    pitch, yaw, roll = np.radians(pose["rotationDeg"])
    p, y, r = np.sin([pitch, yaw, roll])
    P, Y, R = np.cos([pitch, yaw, roll])
    # Rows of the view rotation in UE world XYZ, then convert Y and Z.
    axes = np.array([[-y*R + Y*p*r, Y*R + y*p*r, -P*r],
                     [-y*r - Y*p*R, Y*r - y*p*R, P*R],
                     [Y*P, y*P, p]])[:, [0, 2, 1]]
    view = np.eye(4)
    view[:3, :3], view[:3, 3] = axes, -axes @ eye(pose)
    fx = 1 / math.tan(math.radians(pose["hfovDeg"]) / 2)
    near, far = .115, 4150.
    proj = np.array([[fx, 0, 0, 0], [0, fx*size[0]/size[1], 0, 0],
                     [0, 0, (far+near)/(far-near), -2*far*near/(far-near)],
                     [0, 0, 1, 0]])
    return proj @ view


def screen_errors(matrix, actual, size):
    """Reproject rays from a 3×3 grid through the browser's real camera matrix."""
    x = np.tile([-1, 0, 1], 3)
    y = np.repeat([-1, 0, 1], 3)
    ndc = np.stack((x, y, np.zeros(9), np.ones(9)))
    world = np.linalg.solve(matrix, ndc)
    origin = np.linalg.solve(matrix, [0, 0, 1, 0])
    origin = origin[:3] / origin[3]
    rays = world[:3] / world[3] - origin[:, None]
    rays /= np.linalg.norm(rays, axis=0)

    def peak(distance):
        pts = origin[:, None] + rays * distance
        projected = actual[:, :3] @ pts + actual[:, 3:4]
        require((projected[3] > 0).all(), "Projection passed behind the browser camera")
        delta = (projected[:2] / projected[3] - ndc[:2]) * np.array(size)[:, None] / 2
        return float(np.linalg.norm(delta, axis=0).max())

    return max(peak(1), peak(100)), peak(.27)


def measure(pose, sample, relative_time, size=SIZE):
    cam = sample["camera"]
    require(struct.pack("<6f", *cam).hex() == sample["cameraLE"], "Camera byte mismatch")
    clip = np.array(sample["clip"], float).reshape(4, 4).T
    require(np.isfinite(clip).all(), "Nonfinite browser projection")
    matrix = equivalent(pose, size)
    px, close_px = screen_errors(matrix, clip, size)
    pitch, yaw, roll = pose["rotationDeg"]
    deltas = [pitch - math.degrees(cam[4]), yaw + 90 - math.degrees(cam[3]), roll]
    hfov = math.degrees(2*math.atan(math.tan(math.radians(cam[5])/2) * size[0] / size[1]))
    t = sample["frame"] / route.FPS
    clocks = [relative_time, sample["simulation"], t]
    error = dict(positionMm=math.dist(eye(pose), cam[:3])*1000,
                 angleDeg=max(abs(math.remainder(angle, 360)) for angle in deltas),
                 lensDeg=abs(pose["hfovDeg"]-hfov), projectionPx=px,
                 clipElement=float(abs(matrix-clip).max()), simulationMs=(max(clocks)-min(clocks))*1000)
    return dict(error={k: round(v, 9) for k, v in error.items()}, nearStressPx=round(close_px, 9),
                equivalentClip=matrix.T.reshape(-1).round(12).tolist())


def probe(name, lead, runtime):
    """Find a launch offset once, using a distinct short probe, never the scored run."""
    results = []
    for shift in range(-5, 6):
        errors = []
        for evt, pose in runtime["poses"].items():
            f = min(route.FRAMES-1, max(0, evt - lead - shift))
            errors.append(math.dist(eye(pose), route.sample(f, name)["camera"][:3]))
        results.append(dict(shift=shift, rmsMm=round(1000*math.sqrt(np.mean(np.square(errors))), 6)))
    results.sort(key=lambda s: s["rmsMm"])
    require(len(runtime["poses"]) >= 3 and results[0]["rmsMm"] < 1 and
            results[1]["rmsMm"] > 5, "Probe is off-route or ambiguous")
    return dict(route=name, events=sorted(runtime["poses"]), shift=results[0]["shift"], candidates=results)


def compare(name, track, data, runtime, shift, stage):
    """No registration by nearest pose or tuning of the offset using the scored frames."""
    meta, samples = data["meta"], data["samples"]
    require(meta["name"] == name and meta["backend"] == "webgpu" and meta["quality"] == 3,
            "Expected the Full WebGPU route")
    require(meta["fps"] == track["fps"] == route.FPS and
            meta["frames"] == track["samples"] == route.FRAMES, "Unexpected route length or rate")
    require(len(track["cutFrames"]) == 3 and len(track["cameras"]) == 2, "Unexpected edit layout")
    edit = track["cutFrames"][1] - track["lead"]
    origin = track["lead"] + shift
    marks = [s["frame"] for s in samples]
    require(len(marks) == 48 and marks == sorted(set(marks)) and
            {0, 1, edit-1, edit, route.FRAMES-1} <= set(marks), "Incomplete browser stamps")
    require(sorted(runtime["poses"]) == [origin+f for f in marks],
            "Unreal command numbers differ from expected browser stamps")
    require(meta["size"] == runtime["systemSize"] == runtime["viewport"] == list(SIZE),
            "Expected matching measured 1920 × 1080 viewports")
    require(runtime["screenPercentage"] == 100 and runtime["dynamicResolutionMode"] == 0,
            "Missing or unexpected screen percentage or dynamic resolution mode")
    stamp0 = runtime["poses"][origin]["timestamp"]
    require(abs(stamp0 - (origin-1)/route.FPS) < .0005, "Unexpected launch clock")
    rows = []
    lamp = meta["lamp"]
    require(not lamp["disabled"] and lamp["position"] == list(route.LAMP)
            and lamp["cd"] == .055 and lamp["rgb"] == [.09, .65, 1]
            and lamp["radius"] == 3.85 and abs(lamp["power"] - .055*16.5/.013689816424814375) < 1e-6,
            "Different browser lamp settings")
    lamp_checks = []
    for s in samples:
        frame = s["frame"]
        expected = route.sample(frame, name)
        require(s["cameraLE"] == struct.pack("<6f", *expected["camera"]).hex()
                and s["cut"] == expected["cut"] == (frame in (0, edit))
                and s["lamp"] == bool(expected["light"])
                and abs(s["seconds"] - frame/route.FPS) < 1e-9, "Unexpected browser sample")
        event = origin + frame
        pose = runtime["poses"][event]
        require(abs(pose["aspect"]-SIZE[0]/SIZE[1]) < 1e-5, "Unexpected lens aspect")
        row = measure(pose, s, pose["timestamp"]-stamp0, meta["size"])
        rows.append(dict(frame=frame, csvEvent=event, cache=pose, **row))
        if event in runtime["lights"]:
            cd = runtime["lights"][event]
            lamp_checks.append(dict(frame=frame, measuredCd=cd, browserOn=s["lamp"],
                                    absoluteErrorCd=round(abs(cd - expected["light"]*.055), 9)))
    flips = [f for f in range(1, route.FRAMES)
             if route.sample(f, name)["light"] != route.sample(f-1, name)["light"]]
    required = {0, route.FRAMES-1, *flips, *(f-1 for f in flips)}
    seen = {s["frame"] for s in lamp_checks}
    peak_cd = max((s["absoluteErrorCd"] for s in lamp_checks), default=None)
    lamp_ok = required <= seen and peak_cd is not None and peak_cd <= .00001
    before, after = [eye(runtime["poses"][origin+frame]) for frame in [edit-1, edit]]
    jump = math.dist(before, after)
    peaks = {k: max(row["error"][k] for row in rows) for k in LIMITS}
    bad = [row["frame"] for row in rows if any(row["error"][k] > v for k, v in LIMITS.items())]
    cadence_ok = runtime["fixed60Requested"] and runtime["fixedSeedRequested"]
    matched = not bad and jump > 10 and lamp_ok and cadence_ok
    return dict(schema=1, route=name, matchedAtSampledFrames=matched,
                limits=LIMITS, maximum=peaks, outsideLimits=bad,
                maxNearStressPx=max(row["nearStressPx"] for row in rows),
                timing=dict(csvFrameZero=origin, lead=track["lead"], shift=shift,
                            fps=route.FPS, ueZeroSeconds=stamp0,
                            fixed60Requested=runtime["fixed60Requested"]),
                seeds=dict(**stage, ueFixedSeedRequested=runtime["fixedSeedRequested"],
                           ueObservedValue=None, browserRuntimeRngState=None,
                           cameraRandomness=False),
                resolution=dict(browser=meta["size"], ueViewport=runtime["viewport"],
                                ueSystem=runtime["systemSize"], ueScreenPercentage=runtime["screenPercentage"],
                                ueDynamicMode=runtime["dynamicResolutionMode"]),
                cut=dict(frame=edit, measuredJumpM=round(jump, 6), inferredFromPoses=True),
                lamp=dict(ueComponentProperty="Intensity", missingFrames=sorted(required - seen),
                          checks=lamp_checks, maxAbsoluteErrorCd=peak_cd, toleranceCd=.00001,
                          matched=lamp_ok),
                matrices=dict(order="column-major", browser="clip from post-draw telemetry",
                              ue="reconstructed from live CameraCachePrivate with Schwartz clip conventions",
                              nativeUeGpuMatrixObserved=False),
                samples=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("route", choices=("street", "bridge"))
    parser.add_argument("--ue-log", required=True, type=Path)
    parser.add_argument("--generated", required=True, type=Path, help="make_sequences.py JSON")
    parser.add_argument("--site", type=Path, help="Trusted local Lower Sector player directory")
    parser.add_argument("--replay", type=Path, help="replay.mjs JSON, defaults to the committed replay")
    parser.add_argument("--probe", action="store_true", help="Estimate shift on a separate short run")
    parser.add_argument("--shift", type=int, choices=range(-5, 6), help="Confirmed CSV offset minus lead")
    opt = parser.parse_args()
    log = opt.ue_log.read_bytes()
    generated = opt.generated.read_bytes()
    package = "/Game/Parity/" + opt.route.title()
    import make_sequences
    spec = json.loads(generated)
    expected = json.dumps([make_sequences.track(n) for n in make_sequences.NAMES], allow_nan=False)
    require(spec["inputSha256"] == digest(expected.encode()), "Sequence generation inputs differ")
    text = log.decode(errors="replace")
    require("LogInit: ExecutableName: UnrealGame" in text and "LogExit: Exiting." in text
            and "LogInit: Engine Version: " + spec["engine"] in text, "Expected completed matching UnrealGame log")
    tracks = [r for r in spec["routes"] if r["map"] == package]
    require(len(tracks) == 1, "Missing or duplicate generated route")
    track = tracks[0]
    runtime = read_log(text, track)
    if opt.probe:
        result = probe(opt.route, track["lead"], runtime)
    else:
        if opt.shift is None or opt.site is None:
            parser.error("Verification needs --shift from a separate probe and --site")
        replay = (opt.replay or HERE / f"{opt.route}-replay.json").read_bytes()
        data = json.loads(replay)
        world = browser_seed(opt.site, data["meta"]["indexSha256"])
        result = compare(opt.route, track, data, runtime, opt.shift, world)
        result["replaySha256"] = digest(replay)
    warnings = re.findall(r"LogVulkanRHI: Warning: [^\n]*has unfreed Buffer resources", text)
    result.update(logSha256=digest(log), generatedSha256=digest(generated),
                  unfreedBufferWarnings=len(warnings))
    print(json.dumps(result, indent=2, allow_nan=False))
    return 0 if opt.probe or result["matchedAtSampledFrames"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
