"""Data adapter for Avery Lanier's OceanResearch project.

Runs inside the editor without playing the level. Pull the actual UDS, component
and graph constants into plain data for the Schwartz swell and buoyancy modules.
No Blueprint VM, project binaries or executable strings in the web build.
"""

import math
import re

WEATHER = ("Clear", "Cloudy", "Rain", "Storm", "Heavy storm", "Fog")
TARGETS = (
    "FogDensity",
    "FogHeightFalloff",
    "SunIntensity",
    "SkyLightIntensity",
    "CloudCoverage",
    "RainIntensity",
    "StormCloudAmount",
)
RANGES = {
    "GlobalWaveStrength": "amplitude",
    "GlobalWaveSpeed": "speed",
    "GlobalWaveSteepness": "steepness",
    "GlobalFoamStrength": "foam",
    "WaterRoughness": "roughness",
    "WaterClarity": "clarity",
}
DRIVE = (
    "EngineForce",
    "MaxForwardSpeed",
    "MaxReverseSpeed",
    "MinSteeringSpeed",
    "FullSteeringSpeed",
    "SteeringTorque",
    "YawDragStrength",
)
FLOAT = (
    "BuoyancyStrength",
    "BuoyancyDamping",
    "UprightStrength",
    "UprightDamping",
    "WaterDrag",
    "FloatHeightOffset",
)


def lower(name):
    return name[0].lower() + name[1:]


def wave(text):
    """Unreal user-defined struct fields end in an index and a stable GUID."""
    text = re.sub(r"_\d+_[0-9A-Fa-f]{32}=", "=", text)
    fields = dict(re.findall(r"(\w+)=([^(),]+)", text))
    try:
        if fields["Enabled"] not in ("True", "False"):
            raise ValueError("Invalid Enabled flag")
        return dict(
            direction=[float(fields["X"]), float(fields["Y"])],
            amplitude=float(fields["Amplitude"]) / 100 if fields["Enabled"] == "True" else 0,
            wavelength=float(fields["Wavelength"]) / 100,
            speed=float(fields["Speed"]),
            steepness=float(fields["Steepness"]),
        )
    except (ValueError, KeyError) as exc:
        raise ValueError("Unexpected OceanResearch wave struct") from exc


def weather(graphs):
    """Follow actual execution pins. Node names and order can change on save."""
    rows = [dict() for _ in WEATHER]
    ranges = {}

    def source(pin):
        if len(pin["from"]) != 1:
            raise ValueError("Expected one connected weather pin")
        return pin["from"][0].split(".", 1)

    def number(pin):
        if pin["from"]:
            raise ValueError("Expected a literal weather pin")
        return float(pin["value"])

    def branch(key, graph):
        seen = set()
        while key not in seen:
            seen.add(key)
            key, pin = source(graph[key]["execute"])
            if key.startswith("K2Node_SwitchEnum_"):
                match = re.fullmatch(r"NewEnumerator([0-5])", pin)
                if match:
                    return int(match[1])
                break
        raise ValueError("Cannot trace a weather branch to E_WeatherType")

    try:
        for name in ("GetIntensityForWeather", "SetTransitionValues", "ApplyWeatherValues"):
            graph = graphs[name]
            for key, node in graph.items():
                if name == "GetIntensityForWeather" and key.startswith("K2Node_FunctionResult_"):
                    rows[branch(key, graph)]["intensity"] = number(node["Intensity"])
                if not key.startswith("K2Node_VariableSet_"):
                    continue
                if name == "SetTransitionValues":
                    for field in TARGETS:
                        if "Target" + field in node:
                            rows[branch(key, graph)][lower(field)] = number(node["Target" + field])
                if name == "ApplyWeatherValues":
                    for field, attr in RANGES.items():
                        if field in node:
                            origin, _ = source(node[field])
                            lerp = graph[origin]
                            if source(lerp["Alpha"])[1] != "WeatherIntensity":
                                raise ValueError("Expected weather-driven interpolation")
                            ranges[attr] = [number(lerp[k]) for k in ("A", "B")]
    except (KeyError, TypeError, IndexError) as exc:
        raise ValueError("Unexpected BP_WeatherManager graph layout") from exc
    if len(ranges) != len(RANGES) or any(len(row) != 1 + len(TARGETS) for row in rows):
        raise ValueError("Missing OceanResearch weather branches or interpolation constants")
    return rows, ranges


def validate(record):
    """Validate again on offline conversion and build, including edited schwartz.json."""

    def obj(value, keys):
        if not isinstance(value, dict) or set(value) != set(keys):
            raise ValueError("Invalid OceanResearch fields: expected " + ", ".join(sorted(keys)))
        return value

    def seq(value, n):
        if not isinstance(value, list) or len(value) != n:
            raise ValueError(f"Expected {n} OceanResearch parameters")
        return value

    def scalar(value, low=0, high=1e9):
        if type(value) not in (int, float) or not low <= value <= high:
            raise ValueError(f"OceanResearch value must be finite and in [{low}, {high}]")

    def vector(value, n=3, low=-100, high=100):
        for v in seq(value, n):
            scalar(v, low, high)

    obj(
        record,
        (
            "version",
            "seaLevel",
            "timeScale",
            "maxRainSpawnRate",
            "boat",
            "waveA",
            "waveB",
            "weather",
            "ranges",
            "wake",
        ),
    )
    scalar(record["version"], 1, 1)
    scalar(record["seaLevel"], -1e5, 1e5)
    scalar(record["timeScale"], 0, 100)
    scalar(record["maxRainSpawnRate"], 0, 1e7)
    for k in ("waveA", "waveB"):
        w = obj(record[k], ("direction", "amplitude", "speed", "steepness", "wavelength"))
        vector(w["direction"], 2)
        if math.hypot(*w["direction"]) < 1e-5:
            raise ValueError("Expected a nonzero wave direction")
        scalar(w["amplitude"], 0, 8)
        scalar(w["wavelength"], 2, 163.82)
        scalar(w["speed"], 0, 12)
        scalar(w["steepness"], 0, 1)
    for row in seq(record["weather"], len(WEATHER)):
        obj(row, ["intensity", *map(lower, TARGETS)])
        for k, v in row.items():
            scalar(
                v,
                -1 if k == "cloudCoverage" else 0,
                1e5 if k in ("sunIntensity", "skyLightIntensity") else 1,
            )
    limits = dict(speed=8, amplitude=8, steepness=8, foam=2.54, roughness=1, clarity=1)
    ranges = obj(record["ranges"], RANGES.values())
    for name, interval in ranges.items():
        vector(interval, 2, 0, limits[name])
    # Bound the entire transition, even if a preset is selected mid-blend.
    amp, tilt = max(ranges["amplitude"]), max(ranges["steepness"])
    slope = strain = 0
    for w in (record["waveA"], record["waveB"]):
        scalar(amp * w["amplitude"], 0, 4.095)
        scalar(tilt * w["steepness"], 0, 1)
        steep = math.tau * amp * w["amplitude"] / w["wavelength"]
        slope += steep
        strain += steep * tilt * w["steepness"]
    if slope > 1 or strain > 0.44:
        raise ValueError("OceanResearch swell can fold at the requested settings")
    for anchor in seq(record["wake"], 2):
        vector(anchor)
    scalar(abs(record["wake"][1][2] - record["wake"][0][2]) * 0.5, 0.05, 32)
    b = record["boat"]
    parameters = [*map(lower, DRIVE + FLOAT), "linearDamping", "angularDamping"]
    obj(b, [*parameters, "mass", "centerOfMass", "propeller", "inertia", "points"])
    for k in parameters:
        scalar(b[k], -1e4 if k == "floatHeightOffset" else 0)
    scalar(b["mass"], 0.1)
    vector(b["inertia"], 3, 1e-4, 1e12)
    vector(b["propeller"])
    vector(b["centerOfMass"])
    for k in ("maxForwardSpeed", "maxReverseSpeed", "minSteeringSpeed", "fullSteeringSpeed"):
        scalar(b[k], 0, 50000)
    if b["minSteeringSpeed"] >= b["fullSteeringSpeed"]:
        raise ValueError("Full steering speed must exceed minimum steering speed")
    for k in (
        "steeringTorque",
        "yawDragStrength",
        "uprightStrength",
        "uprightDamping",
        "waterDrag",
        "linearDamping",
        "angularDamping",
    ):
        scalar(b[k], 0, 100)
    inertia = min(b["inertia"])
    thrust = b["engineForce"] / 100
    scalar(thrust / b["mass"], 0, 500)
    scalar(thrust * math.dist(b["propeller"][1:], b["centerOfMass"][1:]) / inertia, 0, 500)
    lever = 0
    for point in seq(b["points"], 6):
        vector(point)
        lever += math.dist(point, b["centerOfMass"]) ** 2
    inverse = 1 / b["mass"] + lever / len(b["points"]) / inertia
    if (b["buoyancyDamping"] + b["buoyancyStrength"] / 120) * inverse / 120 >= 1.5:
        raise ValueError("OceanResearch buoyancy is too stiff for 120 Hz")
    return record


def graph_data(u):
    api = u.BlueprintEditorLibrary
    bp = u.EditorAssetLibrary.load_asset("/Game/Blueprints/Managers/BP_WeatherManager")
    graphs = {
        g.get_path_name(): g.get_name()
        for g in api.list_graphs(bp)
        if g.get_name() in ("GetIntensityForWeather", "SetTransitionValues", "ApplyWeatherValues")
    }
    result = {k: {} for k in graphs.values()}
    for node in u.ObjectIterator(u.K2Node):
        graph = graphs.get(node.get_outer().get_path_name())
        if not graph:
            continue
        pins = {}
        for p in api.list_input_pins(node):
            key = str(p.get_pin_name())
            links = [
                q.get_owning_node().get_name() + "." + str(q.get_pin_name())
                for q in p.list_connected_pins()
            ]
            pins[key] = {"value": str(p.get_pin_value()), "from": links}
        result[graph][node.get_name()] = pins
    return result


def collect(actors):
    import unreal as u

    by_class = {a.get_class().get_name(): a for a in actors}
    required = ("BP_Boat_C", "BP_OceanManager_C", "BP_OceanSurface_C", "BP_WeatherManager_C")
    if not all(name in by_class for name in required):
        raise ValueError("OceanResearch needs the boat, ocean and weather actors in L_Dev_Ocean")
    ocean = by_class["BP_OceanManager_C"].get_editor_property
    sky = by_class["BP_WeatherManager_C"].get_editor_property
    boat = by_class["BP_Boat_C"]
    parts = {c.get_name(): c for c in boat.get_components_by_class(u.ActorComponent)}
    hull = parts["SM_Boat"]
    body = hull.get_editor_property("body_instance")
    inertia = hull.get_inertia_tensor()
    origin = hull.get_world_location()
    # The source mesh points along local +Y. Use a heading-independent
    # (bow, up, starboard) basis, even for an edited vessel placement.
    forward, up, left = hull.get_right_vector(), hull.get_up_vector(), hull.get_forward_vector()

    def local(p):
        def dot(v):
            return ((p.x - origin.x) * v.x + (p.y - origin.y) * v.y + (p.z - origin.z) * v.z) / 100

        return [round(dot(forward), 9), round(dot(up), 9), round(-dot(left), 9)]

    def anchor(name):
        return local(parts[name].get_world_location())

    points = [
        anchor(n) for n in sorted(parts) if parts[n].get_class().get_name() == "BPC_BuoyancyPoint_C"
    ]
    physics = dict(
        mass=hull.get_mass(),
        centerOfMass=local(hull.get_center_of_mass()),
        inertia=[v / 10000 for v in [inertia.y, inertia.z, inertia.x]],
        linearDamping=body.get_editor_property("linear_damping"),
        angularDamping=body.get_editor_property("angular_damping"),
        points=points,
        propeller=anchor("PropellerPoint"),
    )
    for owner, fields in ((boat, DRIVE), (parts["BPC_Buoyancy"], FLOAT)):
        physics.update({lower(k): owner.get_editor_property(k) for k in fields})
    states, ranges = weather(graph_data(u))
    return validate(
        dict(
            version=1,
            seaLevel=ocean("OceanBaseHeight") / 100,
            timeScale=ocean("OceanTimeScale"),
            waveA=wave(ocean("WaveA").export_text()),
            waveB=wave(ocean("WaveB").export_text()),
            weather=states,
            ranges=ranges,
            maxRainSpawnRate=sky("MaxRainSpawnRate"),
            boat=physics,
            wake=[anchor("Wake_Left"), anchor("Wake_Right")],
        )
    )
