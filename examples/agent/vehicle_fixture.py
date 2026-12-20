"""Generate DriveLab with a local Unreal 5.9 Vehicle Advanced template.

    export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
    python3 examples/agent/vehicle_fixture.py ./DriveLab
    ./schwartz unreal export DriveLab/DriveLab.uproject --out DriveLabBundle

Use a fresh destination outside the repository. The generated project includes
local copies of template content. Only use and share it within your licence.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

MAP = "/Game/Maps/DriveLab"
BLUEPRINT = "/Game/VehicleTemplate/Blueprints/SportsCar/BP_VehicleAdvSportsCar"


def make_map(u):
    project = Path(u.Paths.convert_relative_path_to_full(u.Paths.project_dir())).resolve()
    result = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if result.parent != project or (project / "Content/Maps/DriveLab.umap").exists():
        raise ValueError("Use the generator with a fresh project")
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    if not levels.new_level(MAP, False):
        raise RuntimeError(f"Unable to create {MAP}")

    def spawn(cls, label, p, **turn):
        actor = actors.spawn_actor_from_class(cls, u.Vector(*p), u.Rotator(**turn))
        if not actor:
            raise RuntimeError(f"Unable to place {label}")
        actor.set_actor_label(label)
        return actor

    floor = spawn(u.StaticMeshActor, "Tarmac", (0, 0, -10))
    floor.static_mesh_component.set_static_mesh(u.load_asset("/Engine/BasicShapes/Cube"))
    floor.set_actor_scale3d(u.Vector(200, 100, .2))
    camera = spawn(u.CameraActor, "Hero", (615, 355, 190), pitch=-10, yaw=-150)
    camera.get_component_by_class(u.CameraComponent).set_field_of_view(54)
    sun = spawn(u.DirectionalLight, "Key", (-450, -300, 900), pitch=-51, yaw=-27)
    sun.get_component_by_class(u.DirectionalLightComponent).set_editor_property("intensity", 1.9)
    car = u.EditorAssetLibrary.load_blueprint_class(BLUEPRINT)
    if not car:
        raise RuntimeError("The sports car Blueprint failed to load")
    spawn(car, "SportsCar", (0, 0, 20))
    if not levels.save_current_level():
        raise RuntimeError("DriveLab map save failed")
    (result / "scene.json").write_text(json.dumps(dict(map=MAP, pawn=BLUEPRINT)))


def create(folder):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    try:
        from tools.agent import unreal_project
    finally:
        sys.path.pop(0)
    editor = Path(os.environ.get("UE_EDITOR", ""))
    if not editor.is_absolute() or not editor.is_file():
        raise ValueError("Set UE_EDITOR to the absolute path of UnrealEditor-Cmd")
    templates = editor.resolve().parents[3] / "Templates"
    if folder.is_relative_to(templates.parent):
        raise ValueError("Use a new folder outside the engine installation")
    resources = templates / "TemplateResources"
    parts = {
        "VehicleTemplate": templates / "TP_VehicleAdvBP/Content/VehicleTemplate",
        "Vehicles/SportsCar": resources / "Standard/Vehicles/Content/SportsCar",
        "Vehicles/PhysicsMaterials": resources / "Standard/Vehicles/Content/PhysicsMaterials",
        "Input": resources / "High/Input/Content",
    }
    for source in parts.values():
        if not source.is_dir():
            raise ValueError(f"Missing Vehicle Advanced template content at {source}")
    folder.mkdir(parents=True, exist_ok=False)
    for target, source in parts.items():
        shutil.copytree(source, folder / "Content" / target)
    (folder / "Config").mkdir()
    (folder / "Config/DefaultEngine.ini").write_text(
        f"[/Script/EngineSettings.GameMapsSettings]\nGameDefaultMap={MAP}\nEditorStartupMap={MAP}\n"
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n"
    )
    descriptor = folder / "DriveLab.uproject"
    plugins = ("ChaosVehiclesPlugin", *unreal_project.PLUGINS)
    descriptor.write_text(json.dumps(dict(
        FileVersion=3, Plugins=[dict(Name=p, Enabled=True) for p in plugins]
    )))
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        original = unreal_project.SCRIPT
        try:
            unreal_project.SCRIPT = Path(__file__).resolve()
            unreal_project._run_editor(str(editor), descriptor, MAP, Path(temp))
        finally:
            unreal_project.SCRIPT = original
    print(descriptor)


if os.getenv("SCHWARTZ_MAP") == MAP and os.getenv("SCHWARTZ_EXPORT"):
    import unreal

    make_map(unreal)
elif __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    create(parser.parse_args().folder.resolve())
