"""Generate the CollisionLab physics fixture with a local Unreal Editor.

Run these commands from the Schwartz checkout, using new output directories.

    export UE_EDITOR=/path/to/UnrealEditor-Cmd
    python examples/agent/chaos_fixture.py ./CollisionLab
    ./schwartz unreal export CollisionLab/CollisionLab.uproject --out ./CollisionLabExport

Add --gameplay for a saved Level Blueprint and a second map called NextLab.
The generator builds the editor reader on Linux or accepts an absolute
SCHWARTZ_FRACTURE_PLUGIN pointing at a trusted, compiled bridge. E fires
the radial impulse, I launches the sphere, holding K pauses physics on the
sphere until release and N opens NextLab.

The generator writes a project, four materials and /Game/Maps/CollisionLab.
It references the installed engine's cube and sphere meshes in place. The
commandlet saves and reopens the map to check its simulation flags, constraint
endpoints and break threshold. In play, gravity should release the cyan block
from the white support at left. The amber pendulum at right should stay hinged.
The ball should pass through the rotated box trigger and ignore Camera traces.
"""

import json
import os
import sys
import tempfile
from pathlib import Path

LEVEL = "/Game/Maps/CollisionLab"


def verify_rules(data, trigger, launcher, ball):
    """Match exact source object references and execution order after reloading."""

    def message(text):
        return dict(kind="print_string", text=text)

    expected = {
        ("begin_play", None): [message("CollisionLab ready")],
        ("begin_overlap", trigger): [message("Trigger entered")],
        ("end_overlap", trigger): [message("Trigger exited")],
        ("key_pressed", "E"): [
            dict(kind="fire_impulse", actor=launcher[0], component=launcher[1]),
            message("Launcher fired"),
        ],
        ("key_pressed", "I"): [
            dict(
                kind="add_impulse",
                actor=ball[0],
                component=ball[1],
                impulse=[0, 0, 500],
                velocity_change=True,
            ),
        ],
        ("key_pressed", "N"): [dict(kind="open_level", level="NextLab")],
        ("key_pressed", "K"): [
            dict(
                kind="set_simulate_physics",
                actor=ball[0],
                component=ball[1],
                simulate=False,
            ),
        ],
        ("key_released", "K"): [
            dict(
                kind="set_simulate_physics",
                actor=ball[0],
                component=ball[1],
                simulate=True,
            ),
        ],
    }
    actual = {
        (rule["event"], rule.get("key", rule.get("actor"))): rule["actions"]
        for rule in data["rules"]
    }
    if data["warnings"] or len(data["rules"]) != len(expected) or actual != expected:
        raise RuntimeError(f"Reopened Level Blueprint mismatch {data}")


def make_map(u):
    project = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    result = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    if (
        result.parent != project
        or (project / "Content/Maps/CollisionLab.umap").exists()
    ):
        raise RuntimeError(
            "Run the generator from a shell with a fresh project directory"
        )
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    if not levels.new_level(LEVEL, False):
        raise RuntimeError(f"Cannot create {LEVEL}")

    def spawn(kind, label, at, **angles):
        actor = actors.spawn_actor_from_class(kind, u.Vector(*at), u.Rotator(**angles))
        if not actor:
            raise RuntimeError(f"Cannot spawn {label}")
        actor.set_actor_label(label)
        return actor

    def coating(name, color):
        tools = u.AssetToolsHelpers.get_asset_tools()
        mat = tools.create_asset(
            name, "/Game/Materials", u.Material, u.MaterialFactoryNew()
        )
        edit = u.MaterialEditingLibrary
        node = edit.create_material_expression(
            mat, u.MaterialExpressionConstant3Vector, -240, 0
        )
        node.set_editor_property("constant", u.LinearColor(*color, 1))
        edit.connect_material_property(node, "", u.MaterialProperty.MP_BASE_COLOR)
        if not u.EditorAssetLibrary.save_loaded_asset(mat, False):
            raise RuntimeError(f"Could not save material {name}")
        return mat

    surface = coating("Slate", (0.105, 0.145, 0.21))
    amber = coating("Amber", (1.0, 0.21, 0.024))
    cyan = coating("Azure", (0.018, 0.54, 0.96))
    pearl = coating("Pearl", (0.81, 0.88, 0.96))

    def solid(label, mesh, location, scale, material, mass=None, **angles):
        actor = spawn(u.StaticMeshActor, label, location, **angles)
        comp = actor.static_mesh_component
        comp.set_mobility(
            u.ComponentMobility.MOVABLE if mass else u.ComponentMobility.STATIC
        )
        shape = u.load_asset("/Engine/BasicShapes/" + mesh)
        if not shape:
            raise RuntimeError(f"Cannot load the engine {mesh} mesh")
        comp.set_static_mesh(shape)
        actor.set_actor_scale3d(u.Vector(*scale))
        comp.set_material(0, material)
        comp.set_collision_profile_name("PhysicsActor" if mass else "BlockAll")
        comp.set_collision_enabled(u.CollisionEnabled.QUERY_AND_PHYSICS)
        comp.set_simulate_physics(bool(mass))
        if mass:
            comp.set_linear_damping(0.08)
            comp.set_angular_damping(0.23)
            comp.set_mass_override_in_kg("None", mass, True)
            comp.set_enable_gravity(True)
        body = comp.get_editor_property("body_instance")
        if body.get_editor_property("simulate_physics") != bool(mass):
            raise RuntimeError(f"Unexpected simulation flag on {label}")
        return comp

    # Unreal coordinates are centimetres, +Z up. The top of the floor is at zero.
    solid("Floor", "Cube", (0, 0, -15), (10, 13, 0.3), surface)
    solid(
        "DropBox",
        "Cube",
        (0, -210, 305),
        (1.13, 1.13, 1.13),
        amber,
        mass=11.5,
        pitch=12,
        roll=-14,
        yaw=17,
    )
    sphere = solid(
        "DropSphere", "Sphere", (0, -24, 397), (1.23, 1.23, 1.23), cyan, mass=4.25
    )
    sphere.set_editor_property("generate_overlap_events", True)
    sphere.set_collision_response_to_channel(
        u.CollisionChannel.ECC_CAMERA, u.CollisionResponseType.ECR_IGNORE
    )
    trigger = spawn(u.TriggerBox, "Trigger", (0, -24, 225), yaw=20)
    box = trigger.get_component_by_class(u.BoxComponent)
    box.set_box_extent(u.Vector(85, 85, 40), False)
    box.set_editor_property("generate_overlap_events", True)
    solid("StopBlock", "Cube", (100, -40, 35), (0.7, 1.62, 0.7), pearl)
    anchor = solid("Pivot", "Cube", (0, 168, 355), (0.57, 0.57, 0.57), pearl)
    bob = solid("Pendulum", "Cube", (0, 246, 202), (0.76, 0.76, 0.76), amber, mass=3.0)

    # A pulse under the sphere. The editor stores impulse strength in cm/s
    # when ImpulseVelChange is enabled. Nothing fires automatically.
    pulse = spawn(u.RadialForceActor, "Launcher", (0, -24, -10))
    force = pulse.get_component_by_class(u.RadialForceComponent)
    force.set_editor_property("radius", 145.0)
    force.set_editor_property("force_strength", 0.0)
    force.set_editor_property("impulse_strength", 1000.0)
    force.set_editor_property("impulse_vel_change", True)
    force.set_editor_property("falloff", u.RadialImpulseFalloff.RIF_LINEAR)

    def connect(label, point, fixed, moving, twist):
        joint = spawn(u.PhysicsConstraintActor, label, point).constraint_comp
        # A runtime component override alone is transient. Persist the owners
        # so the joint endpoints survive reopening the level.
        joint.set_editor_property("constraint_actor1", fixed.get_owner())
        joint.set_editor_property("constraint_actor2", moving.get_owner())
        joint.set_disable_collision(True)
        locked = u.LinearConstraintMotion.LCM_LOCKED
        joint.set_linear_x_limit(locked, 0)
        joint.set_linear_y_limit(locked, 0)
        joint.set_linear_z_limit(locked, 0)
        joint.set_angular_swing1_limit(u.AngularConstraintMotion.ACM_LOCKED, 0)
        joint.set_angular_swing2_limit(u.AngularConstraintMotion.ACM_LOCKED, 0)
        joint.set_angular_twist_limit(twist, 0)
        return joint

    connect("Hinge", (0, 168, 355), anchor, bob, u.AngularConstraintMotion.ACM_FREE)

    # The faces meet at z = 347 cm. The 5 kg block's weight (~4900 kg cm/s²)
    # exceeds the weak weld threshold without a scripted impulse or timer.
    support = solid("WeldSupport", "Cube", (0, -375, 358), (0.92, 0.99, 0.22), pearl)
    load = solid(
        "BreakBlock", "Cube", (0, -375, 310), (0.74, 0.74, 0.74), cyan, mass=5.0
    )
    weld = connect(
        "WeakWeld", (0, -375, 347), support, load, u.AngularConstraintMotion.ACM_LOCKED
    )
    weld.set_linear_breakable(True, 40.0)

    camera = spawn(u.CameraActor, "Overview", (-935, -413, 516), pitch=-18, yaw=24)
    camera.get_component_by_class(u.CameraComponent).set_field_of_view(54)
    sun = spawn(u.DirectionalLight, "Key", (-300, -300, 770), pitch=-51, yaw=48)
    sun.get_component_by_class(u.DirectionalLightComponent).set_editor_property(
        "intensity", 1.7
    )
    lamp = spawn(u.PointLight, "Fill", (-35, 327, 400))
    light = lamp.get_component_by_class(u.PointLightComponent)
    light.set_editor_property("intensity", 4.0)
    light.set_editor_property("attenuation_radius", 740.0)

    gameplay = os.environ.get("SCHWARTZ_DEMO_GAMEPLAY") == "1"
    if gameplay:
        bindings = (
            trigger.get_name(),
            (pulse.get_name(), force.get_name()),
            (sphere.get_owner().get_name(), sphere.get_name()),
        )
        world = u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
        error = u.SchwartzGameplayLibrary.create_demo_rules(
            world, trigger, pulse, sphere.get_owner()
        )
        if error:
            raise RuntimeError(error)
    if not levels.save_current_level():
        raise RuntimeError(f"Could not save {LEVEL}")
    if gameplay:
        if not levels.new_level("/Game/Maps/NextLab", False):
            raise RuntimeError("Could not create NextLab")
        solid(
            "Landing",
            "Cube",
            (0, 0, -15),
            (9, 9, 0.3),
            u.load_asset("/Game/Materials/Slate"),
        )
        solid(
            "Orb",
            "Sphere",
            (0, 0, 300),
            (2, 2, 2),
            u.load_asset("/Game/Materials/Amber"),
            mass=2,
        )
        spawn(u.CameraActor, "NextView", (-760, 0, 340), pitch=-14)
        spawn(u.DirectionalLight, "Sun", (-300, -300, 770), pitch=-51, yaw=48)
        if not levels.save_current_level():
            raise RuntimeError("Could not save NextLab")
    if not levels.load_level(LEVEL):
        raise RuntimeError(f"Could not reopen {LEVEL}")
    summary = {}
    for actor in actors.get_all_level_actors():
        if isinstance(actor, u.StaticMeshActor):
            body = actor.static_mesh_component.get_editor_property("body_instance")
            summary[actor.get_actor_label()] = body.get_editor_property(
                "simulate_physics"
            )
        if isinstance(actor, u.PhysicsConstraintActor):
            first, _, second, _ = actor.constraint_comp.get_constrained_components()
            if not first or not second:
                raise RuntimeError("Constraint failed to persist")
            label = actor.get_actor_label()
            summary[label] = [
                part.get_owner().get_actor_label() for part in (first, second)
            ]
            if label == "WeakWeld":
                instance = actor.constraint_comp.get_editor_property(
                    "constraint_instance"
                )
                profile = instance.get_editor_property("profile_instance")
                if not profile.get_editor_property("linear_breakable"):
                    raise RuntimeError("The weld lost its breakable flag")
                summary["break_force"] = profile.get_editor_property(
                    "linear_break_threshold"
                )
    if summary != {
        "Floor": False,
        "StopBlock": False,
        "Pivot": False,
        "DropBox": True,
        "DropSphere": True,
        "Pendulum": True,
        "Hinge": ["Pivot", "Pendulum"],
        "WeldSupport": False,
        "BreakBlock": True,
        "WeakWeld": ["WeldSupport", "BreakBlock"],
        "break_force": 40.0,
    }:
        raise RuntimeError(f"Reopened map mismatch {summary}")
    if gameplay:
        world = u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
        rules = json.loads(u.SchwartzGameplayLibrary.read_level_rules(world))
        verify_rules(rules, *bindings)
        summary["gameplay"] = rules
    (result / "scene.json").write_text(json.dumps(summary))


def create(folder, gameplay=False):
    from unittest.mock import patch

    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    previous_bytecode = sys.dont_write_bytecode
    try:
        sys.dont_write_bytecode = True
        from tools.agent import unreal_project
    finally:
        sys.dont_write_bytecode = previous_bytecode
        sys.path.pop(0)

    editor = os.environ.get("UE_EDITOR")
    if not editor or not Path(editor).is_absolute() or not Path(editor).is_file():
        raise ValueError("Set UE_EDITOR to an absolute path to UnrealEditor-Cmd")
    if folder.exists() and any(folder.iterdir()):
        raise ValueError("Use an empty output directory")
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Config").mkdir()
    (folder / "Content").mkdir()
    descriptor = folder / "CollisionLab.uproject"
    descriptor.write_text(
        json.dumps(
            {
                "FileVersion": 3,
                "Plugins": [
                    {"Name": p, "Enabled": True} for p in unreal_project.PLUGINS
                ],
            },
            indent=2,
        )
    )
    (folder / "Config/DefaultEngine.ini").write_text(
        f"[/Script/EngineSettings.GameMapsSettings]\nGameDefaultMap={LEVEL}\nEditorStartupMap={LEVEL}\n"
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n"
    )
    env = {"SCHWARTZ_DEMO_GAMEPLAY": "1" if gameplay else "0"}
    if gameplay and not os.getenv("SCHWARTZ_FRACTURE_PLUGIN"):
        env["SCHWARTZ_FRACTURE_PLUGIN"] = str(
            unreal_project._build_bridge(editor, "Fracture", descriptor)
        )
    # The commandlet launcher puts its transient home, DDC and logs in the
    # result's parent. Keep all of them inside the new project.
    with patch.dict(os.environ, env), tempfile.TemporaryDirectory(dir=folder) as tmp:
        previous = unreal_project.SCRIPT
        try:
            unreal_project.SCRIPT = Path(__file__).resolve()
            unreal_project._run_editor(editor, descriptor, LEVEL, Path(tmp))
        finally:
            unreal_project.SCRIPT = previous
        print(Path(tmp, "scene.json").read_text())
    print(descriptor)


if os.environ.get("SCHWARTZ_MAP") == LEVEL and os.getenv("SCHWARTZ_EXPORT"):
    import unreal

    make_map(unreal)
elif __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--gameplay",
        action="store_true",
        help="Generate Level Blueprint events and NextLab",
    )
    args = parser.parse_args()
    create(args.folder.resolve(), args.gameplay)
