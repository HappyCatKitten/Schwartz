"""Compile one trusted editor plugin against a local installed UE (Linux)."""

import argparse
import json
import os
import shutil
import subprocess
from pathlib import Path


def build(plugin, out, editor):
    plugin = Path(plugin).resolve(strict=True)
    editor = Path(editor).resolve(strict=True)
    if plugin.suffix != ".uplugin" or not plugin.stem.isidentifier():
        raise ValueError("Provide the .uplugin descriptor of a trusted source plugin.")
    script = editor.parents[2] / "Build/BatchFiles/Linux/Build.sh"
    if not script.is_file():
        raise ValueError(
            "Set UE_EDITOR to the path of UnrealEditor-Cmd in Engine/Binaries/Linux."
        )
    # Keep a reusable build tree, without modifying an existing Unreal project.
    out = Path(out).resolve()
    target = out / "Plugins" / plugin.stem
    host = out / "Example.uproject"
    descriptor = {
        "FileVersion": 3,
        "Plugins": [
            {"Name": "PythonScriptPlugin", "Enabled": True},
            {"Name": plugin.stem, "Enabled": True},
        ],
    }
    if (
        out.exists()
        and any(out.iterdir())
        and (not host.is_file() or json.loads(host.read_text()) != descriptor)
    ):
        raise ValueError("Use an empty output directory dedicated to this plugin.")
    target.mkdir(parents=True, exist_ok=True)
    (out / "Content").mkdir(exist_ok=True)
    host.write_text(json.dumps(descriptor))
    shutil.copyfile(plugin, target / plugin.name)
    shutil.copytree(plugin.parent / "Source", target / "Source", dirs_exist_ok=True)
    subprocess.run(
        [
            str(script),
            "UnrealEditor",
            "Linux",
            "Development",
            f"-Project={host}",
            # UBT enforces one active build per engine, including other bridge
            # caches and editor builds. Queue behind that build.
            "-WaitMutex",
            "-NoEngineChanges",
            "-NoHotReloadFromIDE",
            "-DisableUnity",
            "-NoPCH",
            "-NoSharedPCH",
            "-NoUBA",
            "-MaxParallelActions=1",
        ],
        check=True,
    )
    if not (target / "Binaries/Linux/UnrealEditor.modules").is_file():
        raise RuntimeError("UBT did not produce the plugin's editor module manifest.")
    return target / plugin.name


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plugin", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--editor", default=os.environ.get("UE_EDITOR"))
    args = parser.parse_args()
    if not args.editor:
        parser.error("Pass --editor or set UE_EDITOR.")
    print(build(args.plugin, args.out, args.editor))
