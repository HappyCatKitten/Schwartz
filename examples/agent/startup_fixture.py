"""Add two startup test maps to the installed Vehicle Advanced course in a fresh project.

    python3 examples/agent/startup_fixture.py ../StartupLab
    ./schwartz unreal convert ../StartupLab/DriveLab.uproject --out ../SpawnWeb --preview

The project uses locally installed template content. Keep that content local
unless you have permission to share it.
"""

import argparse
import hashlib
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

PRIMARY = "/Game/Maps/DriveLab"
OVERRIDE = "/Game/Maps/Override"
MODE = "/Game/VehicleTemplate/Blueprints/BP_VehicleAdvGameMode.BP_VehicleAdvGameMode_C"
# Verified ObjectRedirector to Lvl_VehicleBasic in the UE 5.9 template.
REDIRECTOR_SHA256 = "47c1f1e8b79e4e24f0881beaace4b6b8890140639c38e793846dba8cb4005d7c"


def copy_course_packages(template, content):
    # World Partition keeps the track actors outside the VehicleTemplate tree.
    for name in ("__ExternalActors__", "__ExternalObjects__"):
        shutil.copytree(template / name, content / name, dirs_exist_ok=True)
    maps = content / "VehicleTemplate/Maps"
    old = maps / "VehicleBasic.umap"
    if (
        (maps / "Lvl_VehicleBasic.umap").is_file()
        and old.is_file()
        and old.stat().st_size == 1400
        and hashlib.sha256(old.read_bytes()).hexdigest() == REDIRECTOR_SHA256
    ):
        if os.name == "nt":
            old.chmod(0o600)  # Template files can retain the read-only attribute.
        old.unlink()


def make_maps(u):
    project = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    result = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if result.parent != project or (project / "Content/Maps/Override.umap").exists():
        raise ValueError("Use the generator with a fresh project")
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    if not levels.load_level(PRIMARY):
        raise RuntimeError("The original DriveLab map did not load")
    cars = [
        a for a in actors.get_all_level_actors() if a.get_actor_label() == "SportsCar"
    ]
    for car in cars:
        if not actors.destroy_actor(car):
            raise RuntimeError("Could not remove the placed car")
    if not any(isinstance(a, u.PlayerStart) for a in actors.get_all_level_actors()):
        player = actors.spawn_actor_from_class(
            u.PlayerStart, u.Vector(0, 0, 85), u.Rotator(yaw=20)
        )
        player.set_actor_label("VehicleStart")
    if not levels.save_current_level() or not levels.new_level(OVERRIDE, False):
        raise RuntimeError("Could not save primary or create override map")
    start = actors.spawn_actor_from_class(
        u.PlayerStart, u.Vector(200, 140, 75), u.Rotator(yaw=-35)
    )
    start.set_actor_label("OverrideStart")
    mode = u.load_class(None, MODE)
    if not mode:
        raise RuntimeError("Could not load vehicle GameMode")
    start.get_world().get_world_settings().set_editor_property(
        "default_game_mode", mode
    )
    floor = actors.spawn_actor_from_class(
        u.StaticMeshActor, u.Vector(0, 0, -10), u.Rotator()
    )
    floor.static_mesh_component.set_static_mesh(
        u.load_asset("/Engine/BasicShapes/Cube")
    )
    floor.set_actor_scale3d(u.Vector(100, 100, 0.2))
    camera = actors.spawn_actor_from_class(
        u.CameraActor, u.Vector(835, 287, 207), u.Rotator(pitch=-10, yaw=-167)
    )
    camera.get_component_by_class(u.CameraComponent).set_field_of_view(54)
    if not levels.save_current_level():
        raise RuntimeError("Override map save failed")
    for level in (PRIMARY, OVERRIDE):
        if not levels.load_level(level):
            raise RuntimeError(f"Could not reopen {level}")
        objects = actors.get_all_level_actors()
        if any(isinstance(a, u.WheeledVehiclePawn) for a in objects):
            raise RuntimeError(f"Unexpected placed vehicle in {level}")
        if sum(isinstance(a, u.PlayerStart) for a in objects) != 1:
            raise RuntimeError(f"Expected exactly one PlayerStart in {level}")
    (result / "scene.json").write_text(json.dumps({"maps": [PRIMARY, OVERRIDE]}))


def create(folder):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    try:
        from examples.agent import vehicle_fixture
        from tools.agent import unreal_project
    finally:
        sys.path.pop(0)
    vehicle_fixture.create(folder)
    install = Path(os.environ["UE_EDITOR"]).resolve().parents[3]
    copy_course_packages(
        install / "Templates/TP_VehicleAdvBP/Content", folder / "Content"
    )
    config = folder / "Config/DefaultEngine.ini"
    with config.open("a", encoding="utf-8") as file:
        file.write(
            f"\n[/Script/EngineSettings.GameMapsSettings]\nGlobalDefaultGameMode={MODE}\n"
        )
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        original = unreal_project.SCRIPT
        try:
            unreal_project.SCRIPT = Path(__file__).resolve()
            unreal_project._run_editor(
                os.environ["UE_EDITOR"],
                folder / "DriveLab.uproject",
                OVERRIDE,
                Path(temp),
            )
        finally:
            unreal_project.SCRIPT = original


if os.getenv("SCHWARTZ_MAP") == OVERRIDE and os.getenv("SCHWARTZ_EXPORT"):
    import unreal

    make_maps(unreal)
elif __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    create(parser.parse_args().folder.resolve())
