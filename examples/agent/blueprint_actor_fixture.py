"""Generate two placed instances of a real Actor Blueprint in Unreal Editor.

    export UE_EDITOR=/absolute/path/to/UnrealEditor-Cmd
    python3 examples/agent/blueprint_actor_fixture.py ./ActorLab
    ./schwartz unreal export ActorLab/ActorLab.uproject --out ./ActorExport --physics-bridges

Set SCHWARTZ_FRACTURE_PLUGIN to an absolute, trusted, compiled bridge to reuse
it for both commands and omit --physics-bridges. The generated Blueprint
uses stock nodes and the installed basic sphere mesh. No level script is used.

Add --function when generating a second project to implement Launch as a
parameterless Blueprint function instead of the default custom event.

Press J to call Launch on both BP_Pulse instances. Each increments its own
LaunchCount, enables simulation on its mesh and branches on bHeavy. The cyan
sphere gets a 650 cm/s velocity boost, the heavier amber sphere gets 420 cm/s.
"""

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path

LEVEL = "/Game/Maps/ActorLab"
PULSE = "/Game/Actors/BP_Pulse"


def verify_actors(u, actors):
    """Check persisted class defaults and instance overrides outside the reader."""
    cls = u.EditorAssetLibrary.load_blueprint_class(PULSE)
    defaults = u.get_default_object(cls)
    if (
        defaults.get_editor_property("bHeavy")
        or defaults.get_editor_property("LaunchCount") != 0
    ):
        raise RuntimeError("BP_Pulse defaults changed")
    placed = {}
    for actor in actors.get_all_level_actors():
        if actor.get_class() != cls:
            continue
        label = actor.get_actor_label()
        mesh = actor.static_mesh_component
        body = mesh.get_editor_property("body_instance")
        if (
            actor.get_editor_property("auto_receive_input")
            != u.AutoReceiveInput.PLAYER0
            or mesh.get_editor_property("mobility") != u.ComponentMobility.MOVABLE
            or body.get_editor_property("simulate_physics")
            or not body.get_editor_property("override_mass")
        ):
            raise RuntimeError(f"{label} lost input or body settings")
        placed[actor.get_name()] = {
            "label": label,
            "component": mesh.get_name(),
            "heavy": actor.get_editor_property("bHeavy"),
            "mass": body.get_editor_property("mass_in_kg_override"),
        }
    expected = {("Cyan", False, 2.0), ("Amber", True, 5.0)}
    if (
        len(placed) != 2
        or {(p["label"], p["heavy"], p["mass"]) for p in placed.values()} != expected
    ):
        raise RuntimeError(f"Instance overrides were not saved: {placed}")
    return placed


def verify_rules(data, placed):
    """Match each expanded self call against its own persisted component."""
    if data["warnings"] or len(data["rules"]) != 2 or len(data["variables"]) != 4:
        raise RuntimeError(f"ActorLab reader diagnostics: {data}")
    members = {(row["owner"], row["name"]): row["value"] for row in data["variables"]}
    for owner, settings in placed.items():
        rules = [r for r in data["rules"] if r.get("owner") == owner]
        count, heavy = owner + ".LaunchCount", owner + ".bHeavy"
        if (
            len(rules) != 1
            or members.get((owner, count)) != 0
            or members.get((owner, heavy)) is not settings["heavy"]
        ):
            raise RuntimeError(f"Invalid actor scopes in {data}")
        component = {"actor": owner, "component": settings["component"]}
        impulse = {"kind": "add_impulse", **component, "velocity_change": True}
        actions = [
            {
                "kind": "set_variable",
                "name": count,
                "value": {"op": "add", "args": [{"get": count}, 1]},
            },
            {"kind": "set_simulate_physics", **component, "simulate": True},
            {
                "kind": "branch",
                "condition": {"get": heavy},
                "then": [{**impulse, "impulse": [0, 0, 420]}],
                "else": [{**impulse, "impulse": [0, 0, 650]}],
            },
        ]
        rule = rules[0]
        if (
            rule.get("event") != "key_pressed"
            or rule.get("key") != "J"
            or rule.get("consume_input", False) is not False
            or rule.get("input_priority", 0) != 0
            or rule["actions"] != actions
        ):
            raise RuntimeError(f"Invalid actor event on {owner}: {rule}")


def make_map(u):
    folder = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    dest = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if (
        dest.parent != folder
        or not (folder / "ActorLab.uproject").is_file()
        or (folder / "Content/Maps/ActorLab.umap").exists()
        or (folder / "Content/Actors/BP_Pulse.uasset").exists()
        or os.environ.get("SCHWARTZ_ACTOR_FIXTURE") != "1"
    ):
        raise RuntimeError("Run the ActorLab generator in a fresh directory")
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    tools = u.AssetToolsHelpers.get_asset_tools()
    if not levels.new_level(LEVEL, False):
        raise RuntimeError(f"Could not create {LEVEL}")

    def spawn(kind, label, position, **angles):
        actor = actors.spawn_actor_from_class(
            kind, u.Vector(*position), u.Rotator(**angles)
        )
        if not actor:
            raise RuntimeError(f"Cannot create {label}")
        actor.set_actor_label(label)
        return actor

    def coating(name, rgb):
        mat = tools.create_asset(
            name, "/Game/Materials", u.Material, u.MaterialFactoryNew()
        )
        edit = u.MaterialEditingLibrary
        node = edit.create_material_expression(
            mat, u.MaterialExpressionConstant3Vector, -200, 0
        )
        node.set_editor_property("constant", u.LinearColor(*rgb, 1))
        edit.connect_material_property(node, "", u.MaterialProperty.MP_BASE_COLOR)
        if not u.EditorAssetLibrary.save_loaded_asset(mat, False):
            raise RuntimeError(f"Cannot save material {name}")
        return mat

    factory = u.BlueprintFactory()
    factory.set_editor_property("parent_class", u.StaticMeshActor.static_class())
    blueprint = tools.create_asset("BP_Pulse", "/Game/Actors", u.Blueprint, factory)
    if not blueprint:
        raise RuntimeError("Could not create BP_Pulse")
    error = u.SchwartzActorFixture.create_pulse_rules(blueprint)
    if error:
        raise RuntimeError(error)
    if not u.EditorAssetLibrary.save_loaded_asset(blueprint, False):
        raise RuntimeError("Could not save BP_Pulse")
    cls = u.EditorAssetLibrary.load_blueprint_class(PULSE)

    floor = spawn(u.StaticMeshActor, "Floor", (0, 0, -15))
    floor.static_mesh_component.set_static_mesh(
        u.load_asset("/Engine/BasicShapes/Cube")
    )
    floor.static_mesh_component.set_material(0, coating("Slate", (0.057, 0.091, 0.16)))
    floor.static_mesh_component.set_collision_profile_name("BlockAll")
    floor.set_actor_scale3d(u.Vector(9, 12, 0.3))

    for label, y, mass, rgb in (
        ("Cyan", -150, 2.0, (0.018, 0.56, 1.0)),
        ("Amber", 150, 5.0, (1.0, 0.25, 0.015)),
    ):
        actor = spawn(cls, label, (0, y, 56))
        actor.set_editor_property("auto_receive_input", u.AutoReceiveInput.PLAYER0)
        if label == "Amber":
            actor.set_editor_property("bHeavy", True)
        mesh = actor.static_mesh_component
        mesh.set_mobility(u.ComponentMobility.MOVABLE)
        mesh.set_static_mesh(u.load_asset("/Engine/BasicShapes/Sphere"))
        mesh.set_material(0, coating(label, rgb))
        mesh.set_collision_profile_name("PhysicsActor")
        mesh.set_collision_enabled(u.CollisionEnabled.QUERY_AND_PHYSICS)
        mesh.set_simulate_physics(False)
        mesh.set_mass_override_in_kg("None", mass, True)
        mesh.set_enable_gravity(True)

    camera = spawn(u.CameraActor, "LaunchView", (-535, 0, 225), pitch=-8)
    camera.set_editor_property("auto_activate_for_player", u.AutoReceiveInput.PLAYER0)
    spawn(u.DirectionalLight, "Sun", (-300, -300, 770), pitch=-51, yaw=48)
    if not levels.save_current_level() or not levels.load_level(LEVEL):
        raise RuntimeError(f"Failed to save and reopen {LEVEL}")
    placed = verify_actors(u, actors)
    as_function = os.environ.get("SCHWARTZ_ACTOR_FUNCTION") == "1"
    if (
        bool(u.BlueprintEditorLibrary.find_graph(u.load_asset(PULSE), "Launch"))
        != as_function
    ):
        raise RuntimeError("Unexpected Launch graph. Rebuild the editor bridge")
    world = u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
    data = json.loads(u.SchwartzGameplayLibrary.read_level_rules(world))
    verify_rules(data, placed)
    (dest / "scene.json").write_text(
        json.dumps(
            {
                "class": PULSE,
                "launch": "function" if as_function else "event",
                "instances": placed,
                "graph": data,
            }
        )
    )


def create(folder, as_function=False):
    from unittest.mock import patch

    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    try:
        from tools.agent import unreal_project
    finally:
        sys.path.pop(0)
    editor = os.environ.get("UE_EDITOR", "")
    if not Path(editor).is_absolute() or not Path(editor).is_file():
        raise ValueError("Set UE_EDITOR to the absolute path of UnrealEditor-Cmd")
    if folder.exists() and any(folder.iterdir()):
        raise ValueError("Choose an empty output directory")
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Content").mkdir()
    (folder / "Config").mkdir()
    project = folder / "ActorLab.uproject"
    project.write_text(
        json.dumps(
            {
                "FileVersion": 3,
                "Plugins": [
                    {"Name": plugin, "Enabled": True}
                    for plugin in unreal_project.PLUGINS
                ],
            },
            indent=2,
        )
    )
    (folder / "Config/DefaultEngine.ini").write_text(
        f"[/Script/EngineSettings.GameMapsSettings]\nGameDefaultMap={LEVEL}\nEditorStartupMap={LEVEL}\n"
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n"
    )
    env = {
        "SCHWARTZ_ACTOR_FIXTURE": "1",
        "SCHWARTZ_ACTOR_FUNCTION": "1" if as_function else "0",
    }
    if not os.environ.get("SCHWARTZ_FRACTURE_PLUGIN"):
        env["SCHWARTZ_FRACTURE_PLUGIN"] = str(
            unreal_project._build_bridge(editor, "Fracture", project)
        )
    with (
        patch.dict(os.environ, env),
        tempfile.TemporaryDirectory(dir=folder) as scratch,
    ):
        with patch.object(unreal_project, "SCRIPT", Path(__file__).resolve()):
            unreal_project._run_editor(editor, project, LEVEL, Path(scratch))
        print(Path(scratch, "scene.json").read_text())
    print(project)


if os.environ.get("SCHWARTZ_MAP") == LEVEL and os.environ.get("SCHWARTZ_EXPORT"):
    import unreal

    make_map(unreal)
elif __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--function",
        action="store_true",
        help="Implement Launch as a Blueprint function",
    )
    args = parser.parse_args()
    create(args.folder.resolve(), args.function)
