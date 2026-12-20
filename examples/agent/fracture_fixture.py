"""Generate and round-trip a three-shard Unreal Geometry Collection in a fresh directory."""

import json
import os
import runpy
import sys
from pathlib import Path

LEVEL = "/Game/ShardMap"
ROOT = Path(__file__).resolve().parents[2]


def editor(u):
    out = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    project = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    if project != out.parent or (project / "Content/ShardMap.umap").exists():
        raise ValueError(
            "Create the test project from the command line in an empty directory"
        )
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    if not levels.new_level(LEVEL, False):
        raise RuntimeError("Cannot create the demonstration map")
    entity = actors.spawn_actor_from_class(
        u.GeometryCollectionActor, u.Vector(100, 50, 5), u.Rotator(yaw=20.0)
    )
    comp = entity.get_components_by_class(u.GeometryCollectionComponent)[0]
    asset = u.SchwartzFractureLibrary.create_fracture_specimen()
    if not asset:
        raise RuntimeError("Use a new project for this test")
    comp.set_rest_collection(asset)
    # Use an original flat colour in the GLB instead of the editor grid texture.
    mat = u.AssetToolsHelpers.get_asset_tools().create_asset(
        "ShardTeal", "/Game", u.Material, u.MaterialFactoryNew()
    )
    edit = u.MaterialEditingLibrary
    tint = edit.create_material_expression(
        mat, u.MaterialExpressionConstant3Vector, -240, 0
    )
    tint.set_editor_property("constant", u.LinearColor(0.035, 0.48, 0.64, 1))
    edit.connect_material_property(tint, "", u.MaterialProperty.MP_BASE_COLOR)
    if not u.EditorAssetLibrary.save_loaded_asset(mat, False):
        raise RuntimeError("Cannot save the demonstration material")
    comp.set_material(0, mat)
    if (
        not u.EditorAssetLibrary.save_loaded_asset(asset, False)
        or not levels.save_current_level()
    ):
        raise RuntimeError("Failed to save the demonstration map")
    runpy.run_path(str(ROOT / "tools/agent/unreal_export.py"))


def create(folder):
    sys.path.insert(0, str(ROOT))
    from tools.agent import unreal_project

    if not os.getenv("SCHWARTZ_FRACTURE_PLUGIN") or not os.getenv("UE_EDITOR"):
        raise ValueError("Set SCHWARTZ_FRACTURE_PLUGIN and UE_EDITOR first")
    if folder.exists() and any(folder.iterdir()):
        raise ValueError("Use a fresh output directory")
    (folder / "Content").mkdir(parents=True)
    (folder / "Config").mkdir()
    (folder / "Config/DefaultEngine.ini").write_text(
        f"[/Script/EngineSettings.GameMapsSettings]\nGameDefaultMap={LEVEL}\nEditorStartupMap={LEVEL}\n"
    )
    descriptor = folder / "ShardLab.uproject"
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
    out = folder / "export"
    out.mkdir()
    previous = unreal_project.SCRIPT
    try:
        unreal_project.SCRIPT = Path(__file__).resolve()
        unreal_project._run_editor(os.environ["UE_EDITOR"], descriptor, LEVEL, out)
    finally:
        unreal_project.SCRIPT = previous
    print(out / "scene.json")


if os.environ.get("SCHWARTZ_MAP") == LEVEL and os.getenv("SCHWARTZ_EXPORT"):
    import unreal

    editor(unreal)
elif __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    create(parser.parse_args().folder.resolve())
