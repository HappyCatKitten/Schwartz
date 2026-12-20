"""Make a local project from Unreal's installed first-person Blueprint template.

    python3 examples/agent/character_fixture.py ../WalkLab --trigger
    ./schwartz unreal convert ../WalkLab/WalkLab.uproject --out ../WalkWeb --json

The optional trigger uses the editor to modify the new local copy. The project
contains licensed template data and must stay local unless you can share it.
"""

import argparse
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

LEVEL = "/Game/FirstPerson/Lvl_FirstPerson"


def add_trigger(u):
    dest = Path(os.environ["SCHWARTZ_EXPORT"]).resolve()
    project = Path(
        u.Paths.convert_relative_path_to_full(u.Paths.project_dir())
    ).resolve()
    if dest.parent != project or not (project / "WalkLab.uproject").is_file():
        raise ValueError("Use a fresh WalkLab project")
    levels = u.get_editor_subsystem(u.LevelEditorSubsystem)
    if not levels.load_level(LEVEL):
        raise RuntimeError("Could not load the first-person template map")
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    gate = actors.spawn_actor_from_class(
        u.TriggerBox, u.Vector(105, 0, 300), u.Rotator()
    )
    gate.set_actor_label("WalkGate")
    box = gate.get_component_by_class(u.BoxComponent)
    box.set_box_extent(u.Vector(20, 70, 120), False)
    box.set_collision_enabled(u.CollisionEnabled.QUERY_ONLY)
    box.set_collision_response_to_all_channels(u.CollisionResponseType.ECR_IGNORE)
    box.set_collision_response_to_channel(
        u.CollisionChannel.ECC_PAWN, u.CollisionResponseType.ECR_OVERLAP
    )
    box.set_editor_property("generate_overlap_events", True)
    if not levels.save_current_level():
        raise RuntimeError("Could not save WalkGate")
    (dest / "scene.json").write_text(
        json.dumps({"map": LEVEL, "trigger": gate.get_name()})
    )


def prepare_trigger(project):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    try:
        from tools.agent import unreal_project
    finally:
        sys.path.pop(0)
    # The installed template map can carry a read-only attribute.
    (project.parent / "Content/FirstPerson/Lvl_FirstPerson.umap").chmod(0o600)
    previous = unreal_project.SCRIPT
    try:
        unreal_project.SCRIPT = Path(__file__).resolve()
        with tempfile.TemporaryDirectory(dir=project.parent) as tmp:
            unreal_project._run_editor(
                os.environ["UE_EDITOR"], project, LEVEL, Path(tmp)
            )
    finally:
        unreal_project.SCRIPT = previous


def create(dest):
    editor = Path(os.environ.get("UE_EDITOR", ""))
    if not editor.is_absolute() or not editor.is_file():
        raise ValueError("Set UE_EDITOR to the absolute path of UnrealEditor-Cmd")
    templates = editor.resolve().parents[3] / "Templates"
    if dest.resolve().is_relative_to(templates.parent):
        raise ValueError("Choose a fresh project outside the engine installation")
    template = templates / "TP_FirstPersonBP"
    base = template / "TP_FirstPersonBP.uproject"
    descriptor = json.loads(base.read_text(encoding="utf-8-sig"))
    packs = templates / "TemplateResources/High"
    # The standard template's three shared packs. Omit optional shooter and
    # horror variants and leave out editor caches, media and build products.
    names = ("Characters", "Input", "LevelPrototyping")
    for name in names:
        if not (packs / name / "Content").is_dir():
            raise ValueError(f"Missing template pack {name} in {packs}")
    dest.mkdir(parents=True, exist_ok=False)
    shutil.copytree(template / "Content", dest / "Content")
    for name in names:
        shutil.copytree(packs / name / "Content", dest / "Content" / name)
    (dest / "Config").mkdir()
    for name in ("DefaultEngine.ini", "DefaultInput.ini"):
        shutil.copyfile(template / "Config" / name, dest / "Config" / name)
    project = dest / "WalkLab.uproject"
    project.write_text(json.dumps(descriptor, indent=2), encoding="utf-8")
    return project


if os.getenv("SCHWARTZ_MAP") == LEVEL and os.getenv("SCHWARTZ_EXPORT"):
    import unreal

    add_trigger(unreal)
elif __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--trigger", action="store_true", help="Add a Pawn-only trigger with the editor"
    )
    args = parser.parse_args()
    path = create(args.folder.resolve())
    if args.trigger:
        prepare_trigger(path)
    print(path)
