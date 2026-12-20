"""Cross-check a raw editor snapshot, CLI/MCP exports, editable scenes and web build inputs."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from ocean_probe import DRIVE, FLOAT, LEVEL, MAP, only

WEATHER = ("Clear", "Cloudy", "Rain", "Storm", "Heavy storm", "Fog")
TARGETS = ("FogDensity", "FogHeightFalloff", "SunIntensity", "SkyLightIntensity",
           "CloudCoverage", "RainIntensity", "StormCloudAmount")
RANGES = dict(GlobalWaveStrength="amplitude", GlobalWaveSpeed="speed",
              GlobalWaveSteepness="steepness", GlobalFoamStrength="foam",
              WaterRoughness="roughness", WaterClarity="clarity")
ROLES = dict(hull="BP_Boat_C", grid="BP_OceanSurface_C", bed="Landscape")


def require(ok, label):
    if not ok:
        raise ValueError(label)


def digest(value):
    text = json.dumps(value, sort_keys=True, allow_nan=False, separators=(",", ":"))
    return hashlib.sha256(text.encode()).hexdigest()


def file_sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def unique(pairs):
    data = {}
    for key, value in pairs:
        require(key not in data, f"Repeated field {key}")
        data[key] = value
    return data


def number(value):
    if isinstance(value, str):
        require(bool(re.fullmatch(r"[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?", value)),
                "Malformed number")
        value = float(value)
    require(type(value) in (float, int) and math.isfinite(value), "Expected a finite number")
    return value


def read(path):
    require(path.stat().st_size <= 32 << 20, "Excessive metadata")
    return json.loads(path.read_bytes(), object_pairs_hook=unique, parse_constant=number,
                      parse_float=number)


def equal(want, got, label):
    # JSON equality alone treats booleans as integers. Hashes also bind shape and order.
    require(digest(want) == digest(got), label + " differs")


def lower(name):
    return name[0].lower() + name[1:]


def wave(text):
    """Parse only the raw six-field UDS layout from this map, in any field order."""
    require(isinstance(text, str) and text.startswith("(") and text.endswith(")"), "Wave syntax")
    fields = {}
    token = re.compile(r"(\w+?)(?:_\d+_[0-9A-Fa-f]{32})?=(\([^()]*\)|[^(),=]+)(?:,|$)")
    body, pos = text[1:-1], 0
    while pos < len(body):
        match = token.match(body, pos)
        require(match and match[1] not in fields, "Malformed or duplicate wave field")
        fields[match[1]] = match[2]
        pos = match.end()
    require(not body.endswith(",") and set(fields) == {
        "Direction", "Enabled", "Amplitude", "Wavelength", "Speed", "Steepness"
    }, "Wave fields")
    require(fields["Enabled"] == "True", "The reference map needs both waves enabled")
    direction = re.fullmatch(r"\(X=([^,]+),Y=([^,]+)\)", fields["Direction"])
    require(direction, "Wave direction")
    return dict(direction=list(map(number, direction.groups())),
                amplitude=number(fields["Amplitude"]) / 100,
                wavelength=number(fields["Wavelength"]) / 100,
                speed=number(fields["Speed"]), steepness=number(fields["Steepness"]))


def weather(graphs):
    """Walk forward from each enum output, independently of the importer's upstream walk."""
    rows = [{} for _ in WEATHER]

    def pin(node, key):
        return only((p for p in node if p["name"] == key), key)

    def link(node, key):
        return tuple(only(pin(node, key)["links"], key))

    def literal(node, key):
        entry = pin(node, key)
        require(entry["links"] == [], key + " must be literal")
        return number(entry["value"])

    for name, selection, targets in (
        ("GetIntensityForWeather", "Weather", {"Intensity": "intensity"}),
        ("SetTransitionValues", "TargetWeather", {"Target"+k: lower(k) for k in TARGETS}),
    ):
        graph = graphs[name]
        switch = only((k for k in graph if k.startswith("K2Node_SwitchEnum_")), name+" switch")
        parent, output = link(graph[switch], "Selection")
        require(parent in graph and output == selection, "Weather switch input")
        kind = "K2Node_FunctionResult_" if selection == "Weather" else "K2Node_VariableSet_"
        nodes = {k: v for k, v in graph.items()
                 if k.startswith(kind) and any(p["name"] in targets for p in v)}
        by_input = unique((link(v, "execute"), key) for key, v in nodes.items())
        visited = set()
        for i, row in enumerate(rows):
            edge = (switch, f"NewEnumerator{i}")
            for _ in targets:
                require(edge in by_input, f"Missing {name} assignment on branch {i}")
                key = by_input[edge]
                require(key not in visited, "Ambiguous weather execution")
                visited.add(key)
                node = nodes[key]
                field = only((p["name"] for p in node if p["name"] in targets), name+" assignment")
                require(targets[field] not in row, "Repeated weather assignment")
                row[targets[field]] = literal(node, field)
                edge = (key, "then")
        require(visited == set(nodes), "Unreachable weather assignment")

    graph = graphs["ApplyWeatherValues"]
    ranges = {}
    for field, attr in RANGES.items():
        node = only((v for k, v in graph.items() if k.startswith("K2Node_VariableSet_")
                     and any(p["name"] == field for p in v)), field)
        origin, output = link(node, field)
        require(origin.startswith("K2Node_CallFunction_") and output == "ReturnValue",
                "Unexpected driver for " + field)
        lerp = graph[origin]
        parent, output = link(lerp, "Alpha")
        require(parent in graph and output == "WeatherIntensity", "Wrong interpolation driver")
        ranges[attr] = [literal(lerp, "A"), literal(lerp, "B")]
    return rows, ranges


def vec(seq, n=3):
    require(type(seq) is list and len(seq) == n and all(type(x) in (float, int) for x in seq),
            "Malformed vector")
    return list(map(number, seq))


def axes(source):
    f, r, u = [vec(source[k]) for k in ("forward", "right", "up")]
    cross = [f[1]*r[2]-f[2]*r[1], f[2]*r[0]-f[0]*r[2], f[0]*r[1]-f[1]*r[0]]
    require(max(abs(math.hypot(*axis)-1) for axis in (f, r, u)) < 1e-8
            and math.dist(cross, u) < 1e-8, "Unexpected component basis")
    return r, u, [-v for v in f]


def expected(raw):
    require(type(raw["schema"]) is int and raw["schema"] == 1 and raw["project"] == "OceanResearch.uproject"
            and raw["map"] == LEVEL, "Unexpected editor source")
    h = raw["hull"]
    basis, origin = axes(h), vec(h["position"])

    def local(value):
        delta = [p-q for p, q in zip(vec(value), origin)]
        return [round(sum(x*y for x, y in zip(axis, delta))/100, 9) for axis in basis]

    points = [local(h["points"][k]) for k in sorted(h["points"])]
    require(len(set(map(tuple, points))) == 6 and len(points) == 6, "Buoyancy points")
    inertia = vec(h["inertia"])
    require(min(inertia) > 0 and h["mass"] > 0, "Hull physics unavailable")
    require(set(raw["drive"]) == set(DRIVE) and set(raw["buoyancy"]) == set(FLOAT),
            "Missing boat parameters")
    b = {lower(k): v for group in ("drive", "buoyancy") for k, v in raw[group].items()}
    b.update(points=points, propeller=local(h["propeller"]), centerOfMass=local(h["center"]),
             inertia=[inertia[i] / 10000 for i in (1, 2, 0)], mass=h["mass"],
             linearDamping=h["damping"]["linear_damping"], angularDamping=h["damping"]["angular_damping"])
    states, ranges = weather(raw["graphs"])
    require(set(raw["waves"]) == {"WaveA", "WaveB"}, "Expected both wave trains")
    return dict(version=1, seaLevel=raw["baseHeight"]/100, timeScale=raw["timeScale"],
                boat=b, wake=[local(h["wake"][k]) for k in ("Wake_Left", "Wake_Right")],
                waveA=wave(raw["waves"]["WaveA"]), waveB=wave(raw["waves"]["WaveB"]),
                weather=states, ranges=ranges, maxRainSpawnRate=raw["maxRain"])


def position(p):
    x, y, z = vec(p)
    return [x/100, z/100, y/100]


def camera(raw, exported, doc, report):
    source = raw["camera"]
    axes(source)
    entry = only((a for a in exported["actors"] if a["cls"] == "CameraActor"), "boat camera")
    require(entry["visible"] is True and entry["actor"] == raw["boat"]
            and entry["actor_cls"] == ROLES["hull"] and source["component"] == entry["component"],
            "Camera owner")
    for key, attr in (("position", "p"), ("forward", "forward"), ("up", "up")):
        equal(source[key], entry[attr], "Camera "+key)
    for key, attr in (("horizontalFov", "field_of_view"), ("aspect", "aspect_ratio")):
        equal(source[key], entry["settings"][attr], "Camera "+key)
    require(0 < source["horizontalFov"] < 180 and source["aspect"] > 0, "Invalid source lens")
    fov = math.degrees(2*math.atan(math.tan(math.radians(source["horizontalFov"])/2)/source["aspect"]))
    eye = position(source["position"])
    x, y, z = source["forward"]
    look = [x, z, y]
    target = [a + b/math.hypot(*look)*6 for a, b in zip(eye, look)]
    cfg = doc["camera"]
    require(math.dist(vec(cfg["position"]), eye) <= 1e-12
            and math.dist(vec(cfg["target"]), target) <= 1e-12
            and abs(number(cfg["fov"])-fov) <= 1e-12, "Derived camera")
    cameras = [dict(name=entry["name"], label=entry["label"], camera=cfg)]
    equal(cameras, doc["unreal"]["cameras"], "Editable camera")
    equal(cameras, report["cameras"], "Reported camera")
    return cfg


def check_scene(raw, want, exported, doc, report):
    src = exported["source"]
    for k in ("project", "map", "engine"):
        equal(raw[k], src[k], "Export "+k)
    require(src["units"] == "cm" and src["up"] == "Z", "Source axes")
    if "shot" in exported:
        equal(raw["mapSHA256"], exported["shot"]["source"]["mapSha256"], "Shot source")
    equal(want, exported["ocean"], "Editor to export")
    equal(want, doc["unreal"]["ocean"], "Export to editable record")
    equal(LEVEL, doc["unreal"]["level"], "Editable map")
    equal(LEVEL, report["level"], "Reported map")
    equal(raw["engine"], report["engine"], "Reported editor")
    for key, n in dict(waves=2, weather_presets=6, buoyancy_points=6, cameras=1).items():
        equal(n, report["stats"][key], "Reported "+key)
    roles = doc["unreal"]["oceanActors"]
    require(set(roles) == set(ROLES) and len(set(roles.values())) == 3, "Actor roles")
    for role, cls in ROLES.items():
        mesh = only((a for a in exported["actors"] if a.get("actor_cls") == cls and "mesh" in a), role)
        actor = only((a for a in doc["actors"] if a["name"] == roles[role]), role)
        require(doc["assets"][actor["asset"]]["unreal"] == mesh["mesh"], role+" asset")
        require(math.dist(position(mesh["p"]), vec(actor["at"])) <= 1e-12, role+" placement")
        if role == "hull":
            require(mesh["actor"] == raw["boat"], "Hull owner")
            for key, attr in (("position", "p"), ("forward", "forward"), ("up", "up")):
                equal(raw["hull"][key], mesh[attr], "Hull "+key)
        if role == "grid":
            equal(want["seaLevel"], actor["at"][1], "Water level")
    return camera(raw, exported, doc, report)


def pack(root, doc):
    from tools.agent.packager import cook
    with tempfile.TemporaryDirectory(prefix="ocean-pack-") as work:
        stage = Path(work)
        cook(root, doc, stage)
        scene = read(stage/"scene.json")
        equal(doc["unreal"]["ocean"], scene["ocean"], "Packed ocean")
        equal(doc["unreal"]["oceanActors"], scene["oceanActors"], "Packed roles")
        eye = doc["camera"]["position"]
        aim = doc["camera"]["target"]
        x, y, z = [a-b for a, b in zip(aim, eye)]
        expected_pose = eye + [math.atan2(x, -z), math.atan2(y, math.hypot(x, z)), doc["camera"]["fov"]]
        equal(expected_pose, scene["camera"], "Packed camera")
        equal(aim, scene["target"], "Packed aim")
        for role, name in scene["oceanActors"].items():
            actor = only((a for a in scene["actors"] if a["name"] == name), role)
            require(actor["triangles"] > 0, role+" lost geometry")
        return dict(packedScene=digest(scene), packedWorld=file_sha(stage/"stage.scw"),
                    seabedGrid=[scene["seabed"][k] for k in ("width", "depth")])


def graph_adapter(raw):
    """Provide the normal adapter's pin format using only the captured inputs."""
    def pins(node):
        return unique((p["name"], {"value": p["value"], "from": [".".join(e) for e in p["links"]]})
                      for p in node)

    return {name: {k: pins(node) for k, node in graph.items()} for name, graph in raw["graphs"].items()}


def checks(raw, want, exported, doc, report, root):
    """Exercise the real parser and validator with mutations of the real inputs."""
    from copy import deepcopy
    from tools.agent import unreal_ocean as adapter
    counts = {}

    def reject(category, func, *args):
        try:
            func(*args)
        except ValueError:
            counts[category] = counts.get(category, 0) + 1
        else:
            raise ValueError(f"{category} mutation accepted by {func.__name__}")

    def drop_one(value):
        if isinstance(value, dict):
            for key, child in value.items():
                yield {k: v for k, v in value.items() if k != key}
                for item in drop_one(child):
                    yield {**value, key: item}
        elif isinstance(value, list):
            for i, child in enumerate(value):
                yield value[:i]+value[i+1:]
                for item in drop_one(child):
                    yield value[:i]+[item]+value[i+1:]
        else:
            yield None

    for key in ("WaveA", "WaveB"):
        text = raw["waves"][key]
        equal(want[lower(key)], adapter.wave(text), key)
        for bad in (text[:-1], text.replace("Direction", "Wrong"),
                    text[:-1]+",Speed=1)", text.replace("X=", "X=NaN,Y="),
                    re.sub(r"Amplitude[^,]*", "Amplitude=NaN", text.replace("True", "False"))):
            reject("waves", adapter.wave, bad)
    graph = graph_adapter(raw)
    equal([want["weather"], want["ranges"]], adapter.weather(graph), "Weather replay")
    for section, prefix in (("GetIntensityForWeather", "K2Node_FunctionResult_"),
                            ("SetTransitionValues", "K2Node_VariableSet_"),
                            ("ApplyWeatherValues", "K2Node_VariableSet_")):
        name = next(k for k, v in graph[section].items()
                    if k.startswith(prefix) and (section != "SetTransitionValues"
                                                 or any(p.startswith("Target") for p in v)))
        broken = deepcopy(graph)
        node = broken[section].pop(name)
        reject("weather", adapter.weather, broken)
        broken[section][name] = node
        broken[section][prefix+"999999"] = node
        reject("weather", adapter.weather, broken)
    actors = exported["actors"]
    camera_name = adapter.boat_camera(actors)
    require(camera_name == doc["unreal"]["cameras"][0]["name"], "Camera choice")
    all_but_camera = [a for a in actors if a["name"] != camera_name]
    reject("camera", adapter.boat_camera, all_but_camera)
    original = only((a for a in actors if a["name"] == camera_name), "camera")
    reject("camera", adapter.boat_camera, actors+[original])
    for change in (dict(visible=False), dict(settings={}), dict(forward=[0, 0, 0]),
                   dict(actor="not_the_hull"), dict(p=[True, 1, 1]),
                   dict(settings={**original["settings"], "field_of_view": 0})):
        reject("camera", adapter.boat_camera, all_but_camera+[{**original, **change}])
    for row in drop_one(want):
        reject("missingOrNullFields", adapter.validate, row)
    for field, key, value in (("boat", "linearDamping", float("inf")),
                              ("boat", "angularDamping", -1), ("boat", "mass", False),
                              ("boat", "mass", 0), ("boat", "buoyancyDamping", 1e9),
                              ("waveA", "speed", float("nan")), ("waveB", "direction", [0, 0])):
        reject("invalidValues", adapter.validate, {**want, field: {**want[field], key: value}})
    reject("invalidValues", adapter.validate, {**want, "wake": [want["wake"][0]]*2})
    for i in range(len(WEATHER)):
        bad = deepcopy(doc)
        bad["unreal"]["ocean"]["weather"][i]["rainIntensity"] += 0.001
        reject("changedEditableValues", check_scene, raw, want, exported, bad, report)
    for field in ("waveA", "waveB", "boat", "wake", "ranges"):
        bad = deepcopy(doc)
        bad["unreal"]["ocean"].pop(field)
        reject("changedEditableValues", check_scene, raw, want, exported, bad, report)
    missing = deepcopy(doc)
    del missing["camera"]
    reject("missingPackedCamera", pack, root, missing)
    return counts


def verify(source, run, probe):
    import repeat
    from tools.agent.unreal_ocean import validate

    raw = read(probe)
    equal(file_sha(source.parent/MAP), raw["mapSHA256"], "Source map checksum")
    repeated = read(run/"repeat.json")
    require(repeated["equivalent"] is True and repeated["sourceTreeUnchanged"] is True
            and repeated["workflows"] == ["cli", "agent"], "Need a successful paired conversion")
    tree = repeat.source_tree(source.parent)
    equal(digest([row[:3] for row in tree]), repeated["sourceSHA256"], "Source tree")
    want = validate(expected(raw))
    workflows = {}
    for label in repeated["workflows"]:
        work = run/label
        project = work/"cooked"
        exported = read(work/"export/scene.json")
        doc = read(project/"schwartz.json")
        report = read(project/"conversion/report.json")
        validate(exported["ocean"])
        validate(doc["unreal"]["ocean"])
        cam = check_scene(raw, want, exported, doc, report)
        # Bind the measurements to the original paired run, even if both copies were edited.
        repeat.compare(repeated["result"], repeat.fingerprint(work))
        workflows[label] = dict(ocean=digest(doc["unreal"]["ocean"]), camera=digest(cam),
                                **pack(project, doc))
        if label == "cli":
            rejected = checks(raw, want, exported, doc, report, project)
            skipped = dict(unsupported=report["unsupported"], skipped=report["skipped"])
    equal(workflows["cli"], workflows["agent"], "Packed CLI and MCP")
    equal(tree, repeat.source_tree(source.parent), "Source tree after verification")
    return dict(schema=1, map=LEVEL, project=raw["project"], editor=raw["engine"],
                mapSHA256=raw["mapSHA256"], sourceSHA256=repeated["sourceSHA256"],
                independentProbeSHA256=file_sha(probe), normalizedOceanSHA256=digest(want),
                workflows=workflows, sourceTreeUnchanged=True,
                waveTrains=2, weather=list(WEATHER), weatherScalars=48, interpolationEndpoints=12,
                buoyancyPoints=len(want["boat"]["points"]), wakeAnchors=len(want["wake"]),
                hullMassKg=want["boat"]["mass"], linearDamping=want["boat"]["linearDamping"],
                angularDamping=want["boat"]["angularDamping"], boatCamera=cam,
                poseTolerance=1e-12, rejected=rejected, **skipped,
                scope="Editor properties and graph constants through packaged scene inputs. "
                      "No Blueprint execution, rendered frames or dynamics comparison.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="OceanResearch.uproject")
    parser.add_argument("--run", type=Path, required=True, help="Paired run directory")
    parser.add_argument("--probe", type=Path, help="Existing probe in verification mode")
    parser.add_argument("--out", type=Path, help="Fresh report path outside the source tree")
    parser.add_argument("--regenerate", action="store_true", help="Run both conversions and probe first")
    parser.add_argument("--trusted", action="store_true", help="Allow the Unreal editor and MCP export")
    args = parser.parse_args()
    source = args.source.expanduser().resolve(strict=True)
    require(source.name == "OceanResearch.uproject" and source.is_file(), "Choose OceanResearch.uproject")
    run = args.run.expanduser().resolve()
    engine = Path(os.getenv("SCHWARTZ_ROOT", Path(__file__).resolve().parents[2])).resolve(strict=True)
    here = Path(__file__).resolve().parent
    probe = args.probe.expanduser().resolve() if args.probe else run/"ocean-probe.json"
    if args.out:
        require(not args.out.exists() and not args.out.is_symlink()
                and not args.out.resolve().is_relative_to(source.parent), "Use a fresh report path")
    sys.path.insert(0, str(engine))
    import repeat

    if args.regenerate:
        require(args.trusted and not args.probe, "Use --trusted and omit --probe to regenerate")
        require(bool(os.getenv("UE_EDITOR")), "Set UE_EDITOR to the trusted editor commandlet")
        before = repeat.source_tree(source.parent)
        env = dict(os.environ, SCHWARTZ_ROOT=str(engine))
        try:
            subprocess.run([sys.executable, str(here/"repeat.py"), "--trusted", "--source", str(source),
                            "--map", LEVEL, "--out", str(run), "--engine", str(engine),
                            "--ocean-research", "--landscapes", "--size", "256"], check=True, env=env)
            subprocess.run([sys.executable, str(here/"ocean_probe.py"), "--trusted",
                            "--source", str(source), "--out", str(probe)], check=True, env=env)
        finally:
            equal(before, repeat.source_tree(source.parent), "Source changed during regeneration")
    try:
        result = verify(source, run, probe)
    except (KeyError, TypeError, IndexError, OverflowError) as exc:
        raise ValueError(f"Malformed OceanResearch input: {exc}") from exc
    text = json.dumps(result, indent=2, allow_nan=False)
    if args.out:
        with args.out.open("x", encoding="utf-8") as file:
            file.write(text+"\n")
    else:
        print(text)


if __name__ == "__main__":
    main()
