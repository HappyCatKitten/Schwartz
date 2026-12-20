"""Create the PulseLock mini-game as a fresh Unreal 5.9 project.

    export UE_EDITOR=/absolute/path/to/UnrealEditor-Cmd
    python3 examples/agent/pulse_lock_fixture.py ./PulseLock
    ./import-unreal.sh PulseLock/PulseLock.uproject --out ./PulseWeb

Press J once, then K while the cyan sphere overlaps its gate. R restarts.
The generator creates BP_Pulse using the ActorLab fixture writer. Only stock
Unreal nodes, engine primitives and local materials are used in the map.
"""

import argparse
import json
import os
import runpy
import sys
import tempfile
from pathlib import Path

LEVEL = "/Game/Maps/PulseLock"
PULSE = "/Game/Actors/BP_Pulse"


def verify_level(data, gate):
    """Check that the saved graph permits only one attempt until OpenLevel."""

    def message(text):
        return {"kind": "print_string", "text": text}

    def assign(name, value):
        return {"kind": "set_variable", "name": name, "value": value}

    def branch(name, yes, no):
        return {"kind": "branch", "condition": {"get": name}, "then": yes, "else": no}

    judge = branch("InGate", [message("Locked")], [message("Missed")])
    expected = {
        ("begin_play", None): [message("J launch · K lock · R restart")],
        ("begin_overlap", gate): [
            assign("InGate", True),
            branch("Finished", [], [message("Lock now · K")]),
        ],
        ("end_overlap", gate): [assign("InGate", False)],
        ("key_pressed", "K"): [
            branch("Finished", [], [assign("Finished", True), judge])
        ],
        ("key_pressed", "R"): [{"kind": "open_level", "level": "PulseLock"}],
    }
    rules = [r for r in data["rules"] if not r.get("owner")]
    actual = {(r["event"], r.get("key", r.get("actor"))): r["actions"] for r in rules}
    flags = {
        v["name"]: (v["type"], v["value"])
        for v in data["variables"]
        if not v.get("owner")
    }
    if (
        len(rules) != len(expected)
        or actual != expected
        or flags != {"InGate": ("bool", False), "Finished": ("bool", False)}
    ):
        raise RuntimeError(f"Unexpected PulseLock level graph: {data}")


def make_map(u):
    folder = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    dest = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if (
        dest.parent != folder
        or not (folder / "PulseLock.uproject").is_file()
        or (folder / "Content/Maps/PulseLock.umap").exists()
        or (folder / "Content/Actors/BP_Pulse.uasset").exists()
        or os.environ.get("SCHWARTZ_PULSE_FIXTURE") != "1"
    ):
        raise RuntimeError("Run the PulseLock generator in a fresh directory")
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

    def coating(name, rgb, glow=0, metallic=0.25, roughness=0.28):
        mat = tools.create_asset(
            name, "/Game/Materials", u.Material, u.MaterialFactoryNew()
        )
        edit = u.MaterialEditingLibrary
        node = edit.create_material_expression(
            mat, u.MaterialExpressionConstant3Vector, -200, 0
        )
        node.set_editor_property("constant", u.LinearColor(*rgb, 1))
        edit.connect_material_property(node, "", u.MaterialProperty.MP_BASE_COLOR)
        if glow:
            emit = edit.create_material_expression(
                mat, u.MaterialExpressionConstant3Vector, -200, 200
            )
            emit.set_editor_property(
                "constant", u.LinearColor(*(v * glow for v in rgb), 1)
            )
            edit.connect_material_property(
                emit, "", u.MaterialProperty.MP_EMISSIVE_COLOR
            )
        for key, value, y in (
            ("MP_METALLIC", metallic, 380),
            ("MP_ROUGHNESS", roughness, 520),
        ):
            scalar = edit.create_material_expression(
                mat, u.MaterialExpressionConstant, -200, y
            )
            scalar.set_editor_property("r", value)
            edit.connect_material_property(scalar, "", getattr(u.MaterialProperty, key))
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

    # All measurements are in centimetres. The floor is the only solid prop.
    slate = coating("Slate", (0.046, 0.073, 0.12), metallic=0.58, roughness=0.18)
    black = coating("Carbon", (0.013, 0.021, 0.043))
    silver = coating("Steel", (0.33, 0.45, 0.62), metallic=0.76)
    cyan = coating("CyanRail", (0.009, 0.68, 1), glow=3)
    orange = coating("AmberRail", (1, 0.17, 0.011), glow=2.1)
    white = coating("Target", (0.64, 0.96, 1), glow=3.5)

    def prop(label, at, size, material, shape="Cube", **rotation):
        actor = spawn(u.StaticMeshActor, label, at, **rotation)
        mesh = actor.static_mesh_component
        mesh.set_static_mesh(u.load_asset("/Engine/BasicShapes/" + shape))
        mesh.set_material(0, material)
        actor.set_actor_scale3d(u.Vector(*(v / 100 for v in size)))
        mesh.set_collision_profile_name(
            "BlockAll" if label == "Floor" else "NoCollision"
        )
        mesh.set_editor_property("generate_overlap_events", False)
        return actor

    prop("Floor", (0, 0, -15), (1150, 1440, 30), slate)
    prop("Backdrop", (246, 0, 250), (18, 1540, 720), black)
    prop("Arch", (182, 0, 419), (52, 1300, 29), silver)
    prop("Median", (162, 0, 207), (56, 38, 413), slate)
    prop("Divider", (131, 0, 209), (3, 3, 354), silver)
    prop("Spine", (-28, 0, 0.3), (440, 3, 0.5), silver)
    for sign, trim, tint in (
        (-1, cyan, (0.01, 0.64, 1)),
        (1, orange, (1, 0.18, 0.022)),
    ):
        y = 150 * sign
        prop("Bay", (215, y, 208), (30, 240, 404), slate)
        prop("Inset", (197, y, 208), (10, 204, 372), black)
        for side in (-1, 1):
            edge = y + side * 108
            prop("Post", (173, edge, 204), (39, 16, 408), silver)
            prop("Rail", (151, edge, 206), (5, 5, 378), trim)
            prop("Trace", (-53, edge, 0.4), (392, 3, 0.5), trim)
        for i in range(3):
            prop("Fin", (177, y, 45 + i * 27), (22, 160, 9), slate)
        prop("Apron", (0, y, 0.6), (182, 182, 1), trim, "Cylinder")
        prop("Pad", (0, y, 1.3), (164, 164, 1), black, "Cylinder")
        prop("Kick", (0, y, 2), (125, 125, 1), slate, "Cylinder")
        prop("Pylon", (200, sign * 383, 209), (65, 88, 436), slate)
        prop("PylonEdge", (164, sign * 383, 209), (8, 8, 388), trim)
        fill = spawn(u.PointLight, "Rim", (59, y, 198)).get_component_by_class(
            u.PointLightComponent
        )
        fill.set_light_color(u.LinearColor(*tint, 1))
        fill.set_editor_property("intensity", 0.48)
        fill.set_editor_property("attenuation_radius", 300.0)

    # Open-front brackets mark the actual trigger limits without occluding the ball.
    for sign in (-1, 1):
        edge = -150 + sign * 65
        prop("Jaw", (0, edge, 260), (140, 9, 38), slate)
        prop("Lock", (-72, edge, 260), (5, 10, 30), white)
        for z in (245, 275):
            prop("Sight", (-72, edge - sign * 10, z), (5, 24, 4), cyan)
            prop("Beam", (0, edge, z), (139, 11, 4), cyan)
    prop("Crossbar", (65, -150, 260), (5, 130, 4), white)

    gate = spawn(u.TriggerBox, "Gate", (0, -150, 260))
    box = gate.get_component_by_class(u.BoxComponent)
    box.set_box_extent(u.Vector(62, 62, 15), False)
    box.set_collision_profile_name("Trigger")
    box.set_collision_enabled(u.CollisionEnabled.QUERY_ONLY)
    box.set_collision_response_to_all_channels(u.CollisionResponseType.ECR_IGNORE)
    box.set_editor_property("generate_overlap_events", True)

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
        mesh.set_editor_property("generate_overlap_events", True)
        box.set_collision_response_to_channel(
            mesh.get_collision_object_type(), u.CollisionResponseType.ECR_OVERLAP
        )
    camera = spawn(u.CameraActor, "Front", (-575, 0, 247), pitch=-8)
    camera.get_component_by_class(u.CameraComponent).set_field_of_view(70.0)
    camera.set_editor_property("auto_activate_for_player", u.AutoReceiveInput.PLAYER0)
    sun = spawn(u.DirectionalLight, "Key", (-300, -330, 700), pitch=-48, yaw=34)
    sun.get_component_by_class(u.DirectionalLightComponent).set_editor_property(
        "intensity", 0.51
    )
    editor = u.get_editor_subsystem(u.UnrealEditorSubsystem)
    error = u.SchwartzPulseFixture.create_pulse_lock(editor.get_editor_world(), gate)
    if error:
        raise RuntimeError(error)
    gate_name = gate.get_name()
    if not levels.save_current_level() or not levels.load_level(LEVEL):
        raise RuntimeError(f"Failed to save and reopen {LEVEL}")
    actor_lab = runpy.run_path(
        str(Path(__file__).with_name("blueprint_actor_fixture.py"))
    )
    placed = actor_lab["verify_actors"](u, actors)
    data = json.loads(
        u.SchwartzGameplayLibrary.read_level_rules(editor.get_editor_world())
    )
    actor_lab["verify_rules"](
        {
            "rules": [r for r in data["rules"] if r.get("owner")],
            "variables": [v for v in data["variables"] if v.get("owner")],
            "warnings": data["warnings"],
        },
        placed,
    )
    verify_level(data, gate_name)
    (dest / "scene.json").write_text(json.dumps(data))


def create(folder):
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
    project = folder / "PulseLock.uproject"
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
        "SCHWARTZ_ACTOR_FUNCTION": "0",
        "SCHWARTZ_PULSE_FIXTURE": "1",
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
    create(parser.parse_args().folder.resolve())
