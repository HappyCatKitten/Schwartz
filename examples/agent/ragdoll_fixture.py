"""Generate a small Physics Asset map with the installed Unreal 5.9 tutorial mesh.

    export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
    python3 examples/agent/ragdoll_fixture.py ./RagdollLab

The project references the local tutorial assets. No Unreal content ships here.
"""

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path

MAP = "/Game/Maps/RagdollLab"
ASSET = "/Engine/Tutorial/SubEditors/TutorialAssets/Character/TutorialTPP"


def make_map(u):
    project = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    dest = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if project != dest.parent or (project / "Content/Maps/RagdollLab.umap").exists():
        raise ValueError("Run this generator from a shell in a new project directory")
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    mesh = u.load_asset(ASSET)
    asset = u.load_asset(ASSET + "_PhysicsAsset")
    if not mesh or not asset:
        raise ValueError(f"Install the editor tutorial character at {ASSET}")
    if not levels.new_level(MAP, False):
        raise RuntimeError(f"Could not create {MAP}")

    def spawn(cls, label, position, **angles):
        actor = actors.spawn_actor_from_class(
            cls, u.Vector(*position), u.Rotator(**angles)
        )
        if not actor:
            raise RuntimeError(f"Failed to place {label}")
        actor.set_actor_label(label)
        return actor

    floor = spawn(u.StaticMeshActor, "Mat", (0, 0, -10))
    floor.static_mesh_component.set_static_mesh(
        u.load_asset("/Engine/BasicShapes/Cube")
    )
    floor.set_actor_scale3d(u.Vector(10, 10, 0.2))
    dummy = spawn(u.SkeletalMeshActor, "Dummy", (0, 0, 90), roll=-18)
    part = dummy.get_component_by_class(u.SkeletalMeshComponent)
    part.set_skeletal_mesh_asset(mesh)
    part.set_physics_asset(asset, True)
    part.set_collision_profile_name("Ragdoll")
    part.set_collision_enabled(u.CollisionEnabled.QUERY_AND_PHYSICS)
    part.set_simulate_physics(True)
    part.set_enable_gravity(True)
    sun = spawn(u.DirectionalLight, "Key", (-450, -300, 900), pitch=-51, yaw=-27)
    sun.get_component_by_class(u.DirectionalLightComponent).set_editor_property(
        "intensity", 2
    )
    camera = spawn(u.CameraActor, "Hero", (500, -480, 268), pitch=-12, yaw=134)
    camera.get_component_by_class(u.CameraComponent).set_field_of_view(51)
    if not levels.save_current_level():
        raise RuntimeError("Could not save RagdollLab")
    (dest / "scene.json").write_text(json.dumps({"mesh": ASSET, "map": MAP}))


def create(folder):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    try:
        from tools.agent import unreal_project
    finally:
        sys.path.pop(0)
    editor = Path(os.environ.get("UE_EDITOR", ""))
    if not editor.is_absolute() or not editor.is_file():
        raise ValueError("Set UE_EDITOR to an absolute path to UnrealEditor-Cmd")
    if folder.is_relative_to(editor.resolve().parents[3]):
        raise ValueError("Use a fresh directory outside the Unreal installation")
    folder.mkdir(parents=True, exist_ok=False)
    (folder / "Config").mkdir()
    (folder / "Content").mkdir()
    (folder / "Config/DefaultEngine.ini").write_text(
        f"[/Script/EngineSettings.GameMapsSettings]\nGameDefaultMap={MAP}\nEditorStartupMap={MAP}\n"
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n"
    )
    descriptor = folder / "RagdollLab.uproject"
    descriptor.write_text(
        json.dumps(
            {
                "FileVersion": 3,
                "Plugins": [
                    {"Name": p, "Enabled": True} for p in unreal_project.PLUGINS
                ],
            }
        )
    )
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
