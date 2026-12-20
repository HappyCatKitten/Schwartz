"""Independent, read-only snapshot of OceanResearch editor properties and input pins."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

LEVEL = "/Game/Maps/L_Dev_Ocean"
MAP = Path("Content/Maps/L_Dev_Ocean.umap")
GRAPHS = ("GetIntensityForWeather", "SetTransitionValues", "ApplyWeatherValues")
DRIVE = ("EngineForce", "MaxForwardSpeed", "MaxReverseSpeed", "MinSteeringSpeed",
         "FullSteeringSpeed", "SteeringTorque", "YawDragStrength")
FLOAT = ("BuoyancyStrength", "BuoyancyDamping", "UprightStrength",
         "UprightDamping", "WaterDrag", "FloatHeightOffset")


def only(values, label):
    values = list(values)
    if len(values) != 1:
        raise ValueError(f"Expected one {label}, found {len(values)}")
    return values[0]


def vec(v):
    return [v.x, v.y, v.z]


def graph_inputs(u):
    api = u.BlueprintEditorLibrary
    bp = u.EditorAssetLibrary.load_asset("/Game/Blueprints/Managers/BP_WeatherManager")
    graphs = list(api.list_graphs(bp))
    paths = {only((g for g in graphs if g.get_name() == key), key).get_path_name(): key
             for key in GRAPHS}
    result = {key: {} for key in GRAPHS}
    for node in u.ObjectIterator(u.K2Node):
        graph = paths.get(node.get_outer().get_path_name())
        if graph is None:
            continue
        name = node.get_name()
        if name in result[graph]:
            raise ValueError("Repeated node " + name)
        pins = []
        for pin in api.list_input_pins(node):
            links = [[other.get_owning_node().get_name(), str(other.get_pin_name())]
                     for other in pin.list_connected_pins()]
            pins.append(dict(name=str(pin.get_pin_name()), value=str(pin.get_pin_value()), links=links))
        result[graph][name] = pins
    return result


def snapshot(u):
    if os.environ["SCHWARTZ_MAP"] != LEVEL:
        raise ValueError("Unexpected map request")
    if not u.get_editor_subsystem(u.LevelEditorSubsystem).load_level(LEVEL):
        raise RuntimeError("Cannot load " + LEVEL)
    actors = list(u.get_editor_subsystem(u.EditorActorSubsystem).get_all_level_actors())

    def actor(name):
        return only((a for a in actors if a.get_class().get_name() == name), name)

    ocean = actor("BP_OceanManager_C").get_editor_property
    weather = actor("BP_WeatherManager_C")
    boat = actor("BP_Boat_C")
    parts = list(boat.get_components_by_class(u.ActorComponent))

    def part(name):
        return only((p for p in parts if p.get_name() == name), name)

    def geometry(p):
        return dict(position=vec(p.get_world_location()), forward=vec(p.get_forward_vector()),
                    up=vec(p.get_up_vector()), right=vec(p.get_right_vector()))

    hull = part("SM_Boat")
    # Loading a level may return before its static mesh and collision body are
    # ready. The same synchronous LOD export that precedes the normal adapter
    # flushes mesh compilation. Discard its bytes with the temporary project.
    if hull.get_mass() <= 0 or min(vec(hull.get_inertia_tensor())) <= 0:
        options = u.GLTFExportOptions()
        options.bake_material_inputs = u.GLTFMaterialBakeMode.DISABLED
        options.texture_image_format = u.GLTFTextureImageFormat.NONE
        path = Path(os.environ["SCHWARTZ_EXPORT"]) / "hull.glb"
        u.GLTFExporter.export_to_gltf(hull.get_editor_property("static_mesh"), str(path), options, set())
    body = hull.get_editor_property("body_instance")
    camera = part("Camera")
    anchors = {p.get_name(): vec(p.get_world_location()) for p in parts
               if p.get_class().get_name() == "BPC_BuoyancyPoint_C"}
    if len(anchors) != 6:
        raise ValueError("Expected six distinct buoyancy components")
    graphs = graph_inputs(u)
    if hull.get_mass() <= 0 or min(vec(hull.get_inertia_tensor())) <= 0:
        raise RuntimeError("The editor has not created a valid hull physics body")
    result = dict(
        schema=1, map=LEVEL, project=Path(u.Paths.get_project_file_path()).name,
        engine=u.SystemLibrary.get_engine_version(),
        boat=boat.get_name(), camera=dict(
            **geometry(camera), component=camera.get_name(),
            aspect=camera.get_editor_property("aspect_ratio"),
            horizontalFov=camera.get_editor_property("field_of_view")),
        hull=dict(**geometry(hull), mass=hull.get_mass(), inertia=vec(hull.get_inertia_tensor()),
                  center=vec(hull.get_center_of_mass()), points=anchors,
                  propeller=vec(part("PropellerPoint").get_world_location()),
                  wake={k: vec(part(k).get_world_location()) for k in ("Wake_Left", "Wake_Right")},
                  damping={k: body.get_editor_property(k) for k in ("linear_damping", "angular_damping")}),
        drive={k: boat.get_editor_property(k) for k in DRIVE},
        buoyancy={k: part("BPC_Buoyancy").get_editor_property(k) for k in FLOAT},
        waves={k: ocean(k).export_text() for k in ("WaveA", "WaveB")},
        baseHeight=ocean("OceanBaseHeight"), timeScale=ocean("OceanTimeScale"),
        maxRain=weather.get_editor_property("MaxRainSpawnRate"), graphs=graphs)
    # The commandlet launcher expects scene.json. The file is private probe data.
    dest = Path(os.environ["SCHWARTZ_EXPORT"]) / "scene.json"
    with dest.open("x", encoding="utf-8") as file:
        json.dump(result, file, allow_nan=False, sort_keys=True, indent=2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--trusted", action="store_true", required=True,
                        help="Allow the Unreal editor to read these trusted packages")
    args = parser.parse_args()
    source = args.source.expanduser().resolve(strict=True)
    target = args.out.expanduser()
    if source.name != "OceanResearch.uproject" or not source.is_file():
        parser.error("Choose the original OceanResearch.uproject file")
    if target.is_symlink() or target.exists() or target.resolve().is_relative_to(source.parent):
        parser.error("Use a fresh JSON file outside the source project")
    root = Path(os.environ["SCHWARTZ_ROOT"]).expanduser().resolve(strict=True)
    if not (root/"tools/agent/unreal_project.py").is_file() or not os.environ.get("UE_EDITOR"):
        parser.error("Set SCHWARTZ_ROOT and UE_EDITOR")
    sys.path.insert(0, str(root))
    from tools.agent import unreal_project as toolkit
    scan = toolkit.scan(source)
    editor = scan["dependencies"]["editor"]
    if not editor or LEVEL not in scan["maps"] or scan["packages"]["lfs_pointers"]:
        parser.error("Need a runnable editor and fully unpacked L_Dev_Ocean source")
    target = target.resolve()
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="ocean-probe-", dir=target.parent) as temp:
        stage = Path(temp)
        project = toolkit._stage_content(source, stage, scan["plugins"])
        dest = stage / "probe"
        dest.mkdir()
        # Launch only this collector, using the existing isolated content-only runner.
        toolkit.SCRIPT = stage / "ocean_probe.py"
        shutil.copyfile(__file__, toolkit.SCRIPT)
        toolkit._run_editor(editor, project, LEVEL, dest, original_project=source)
        data = json.loads((dest / "scene.json").read_bytes())
        if data.get("map") != LEVEL or data.get("project") != source.name:
            raise ValueError("Wrong project or map")
        for path in (source.parent / MAP, stage / MAP):
            with path.open("rb") as file:
                checksum = hashlib.file_digest(file, "sha256").hexdigest()
            if data.setdefault("mapSHA256", checksum) != checksum:
                raise ValueError("Staged map differs from source map")
        with target.open("x", encoding="utf-8") as file:
            json.dump(data, file, indent=2, allow_nan=False, sort_keys=True)
            file.write("\n")
    print("Saved editor probe to", target)


if os.environ.get("SCHWARTZ_EXPORT") and os.environ.get("SCHWARTZ_MAP"):
    import unreal
    snapshot(unreal)
elif __name__ == "__main__":
    main()
