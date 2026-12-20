"""Generate and reopen a real FlowLab Level Blueprint with Unreal Editor.

    export UE_EDITOR=/absolute/path/to/UnrealEditor-Cmd
    python3 examples/agent/blueprint_flow_fixture.py ./FlowLab
    ./schwartz unreal export FlowLab/FlowLab.uproject --out ./FlowExport --physics-bridges

Set SCHWARTZ_FRACTURE_PLUGIN to an absolute, trusted, compiled bridge to reuse
it for both commands and omit --physics-bridges. The reader lives in that
bridge. The generated Blueprint itself uses only stock Unreal nodes.

BeginPlay sends execution to Delay(1 s) then PrintString("Later") on the
first Sequence pin. Its second pin prints "Ready" immediately. Each K press
increments PressCount by one, branches on bArmed and prints "On" or "Off"
after flipping that flag. The saved map references installed basic shapes.
"""

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path

LEVEL = "/Game/Maps/FlowLab"


def verify_rules(data):
    """Check branch polarity and the Delay continuation after map serialization."""

    def message(text):
        return {"kind": "print_string", "text": text}

    def assign(name, value):
        return {"kind": "set_variable", "name": name, "value": value}

    actual = {(row["event"], row.get("key")): row["actions"] for row in data["rules"]}
    wait = {"kind": "delay", "seconds": 1.0, "then": [message("Later")]}
    # The optional latent action ID belongs to this map's editor-generated node.
    match actual.get(("begin_play", None)):
        case [{"steps": [[{"id": str(node_id)}], _]}] if node_id:
            wait["id"] = node_id
    sequence = {"kind": "sequence", "steps": [[wait], [message("Ready")]]}
    increment = {"op": "add", "args": [{"get": "PressCount"}, 1]}
    branch = {
        "kind": "branch",
        "condition": {"get": "bArmed"},
        "then": [assign("bArmed", False), message("Off")],
        "else": [assign("bArmed", True), message("On")],
    }
    expected = {
        ("begin_play", None): [sequence],
        ("key_pressed", "K"): [assign("PressCount", increment), branch],
    }
    defaults = {v["name"]: (v["type"], v["value"]) for v in data["variables"]}
    if (
        data["warnings"]
        or len(data["rules"]) != len(expected)
        or actual != expected
        or defaults != {"bArmed": ("bool", False), "PressCount": ("int", 0)}
    ):
        raise RuntimeError(f"FlowLab rules did not survive reloading: {data}")


def make_map(u):
    folder = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    dest = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if (
        dest.parent != folder
        or not (folder / "FlowLab.uproject").is_file()
        or (folder / "Content/Maps/FlowLab.umap").exists()
        or os.environ.get("SCHWARTZ_FLOW_FIXTURE") != "1"
    ):
        raise RuntimeError("Run the FlowLab generator in a fresh directory")
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    editor = u.get_editor_subsystem(u.UnrealEditorSubsystem)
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
        tools = u.AssetToolsHelpers.get_asset_tools()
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

    def part(label, shape, position, scale, material, **angles):
        actor = spawn(u.StaticMeshActor, label, position, **angles)
        comp = actor.static_mesh_component
        comp.set_static_mesh(u.load_asset("/Engine/BasicShapes/" + shape))
        actor.set_actor_scale3d(u.Vector(*scale))
        comp.set_material(0, material)

    # A fork in the circuit echoes the two output pins of a Branch.
    carbon = coating("Carbon", (0.03, 0.06, 0.105))
    blue = coating("Azure", (0.015, 0.52, 1))
    gold = coating("Amber", (1, 0.26, 0.013))
    pearl = coating("Pearl", (0.76, 0.87, 0.98))
    part("Floor", "Cube", (0, 0, -20), (14, 14, 0.4), carbon)
    part("Base", "Cylinder", (0, 0, 14), (3.4, 3.4, 0.28), pearl)
    part("Stem", "Cube", (0, 0, 67), (0.38, 0.38, 0.8), pearl)
    part("Branch", "Cube", (0, 0, 121), (0.78, 0.78, 0.78), blue, roll=45)
    for sign, label, mat in ((-1, "False", gold), (1, "True", blue)):
        part(
            label + "Wire",
            "Cube",
            (0, sign * 88, 209),
            (0.16, 0.16, 1.95),
            pearl,
            roll=sign * 45,
        )
        part(label + "Pin", "Sphere", (0, sign * 160, 281), (0.94, 0.94, 0.94), mat)
    spawn(u.CameraActor, "Front", (-510, 0, 213), pitch=-6)
    spawn(u.DirectionalLight, "Sun", (-300, -300, 770), pitch=-51, yaw=48)

    error = u.SchwartzFlowFixture.create_flow_rules(editor.get_editor_world())
    if error:
        raise RuntimeError(error)
    if not levels.save_current_level() or not levels.load_level(LEVEL):
        raise RuntimeError(f"Failed to save and reopen {LEVEL}")
    data = json.loads(
        u.SchwartzGameplayLibrary.read_level_rules(editor.get_editor_world())
    )
    verify_rules(data)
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
    project = folder / "FlowLab.uproject"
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
    env = {"SCHWARTZ_FLOW_FIXTURE": "1"}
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
