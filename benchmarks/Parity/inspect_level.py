"""Read the CC0 level in temporary content-only staging. No changes to the source map."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))
from tools.agent import unreal_project as ue

MAP = "/Game/LS_Mod/MA_Mod03"
SHA = "9191a4b18a4d5ddc352f001470a6fbd3e6617a5fceed52c6a1611c442ff0e673"


def staged(source, root, sequence=False):
    """Copy the level packages only. Never copy a project's plug-ins or startup scripts."""
    packages = source / "Content" / "LS_Mod"
    if (source / "Content").is_symlink() or packages.is_symlink() or not packages.is_dir():
        raise ValueError("Expected Lower Sector project directory")
    for path in sorted(packages.rglob("*")):
        if path.is_symlink() or not path.resolve().is_relative_to(packages.resolve()):
            raise ValueError("Unexpected link under LS_Mod")
        if path.is_file() and path.suffix.lower() in (".umap", ".uasset", ".uexp", ".ubulk"):
            dest = root / path.relative_to(source)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)
    if hashlib.sha256((root / "Content/LS_Mod/MA_Mod03.umap").read_bytes()).hexdigest() != SHA:
        raise ValueError("Unexpected MA_Mod03.umap. Use the original release.")
    plugins = list(ue.PLUGINS)
    if sequence:
        plugins.append("SequencerScripting")
    descriptor = root / "Reference.uproject"
    descriptor.write_text(json.dumps(dict(
        FileVersion=3, Plugins=[dict(Name=s, Enabled=True) for s in plugins]
    )), encoding="utf-8")
    (root / "Config").mkdir()
    (root / "Config/DefaultEngine.ini").write_text(
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n"
    )
    return descriptor


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path, help="Local trusted project directory")
    parser.add_argument("--out", type=Path, required=True)
    opt = parser.parse_args()
    editor = ue._editor(opt.project.resolve())
    if not editor:
        parser.error("Set UE_EDITOR to the absolute path of UnrealEditor-Cmd")
    if opt.out.exists() or opt.out.is_symlink():
        parser.error("Choose a fresh output path")
    with tempfile.TemporaryDirectory(prefix="level-probe-") as work:
        root = Path(work).resolve()
        project = staged(opt.project.resolve(), root)
        dest = root / "results"
        dest.mkdir()
        with patch.object(ue, "SCRIPT", HERE / "audit_level.py"):
            ue._run_editor(editor, project, MAP, dest)
        result = json.loads((dest / "scene.json").read_text())
        print(result["counts"], len(result["lights"]), "lights")
        with opt.out.open("x", encoding="utf-8") as file:
            file.write(json.dumps(result, indent=2, allow_nan=False) + "\n")


if __name__ == "__main__":
    main()
