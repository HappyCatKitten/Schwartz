"""Offline Unreal descriptor scan and explicit, trusted editor commandlet launch.

Scanning checks small files for LFS pointers without parsing UE assets or running code. Launching the editor
can run project modules and plugins. Call export_project only after user opt-in.
"""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from .project import inside, read, write
from . import unreal_inventory as inventory

SCRIPT = Path(__file__).resolve().with_name("unreal_export.py")
PLUGINS = ("PythonScriptPlugin", "EditorScriptingUtilities", "GLTFExporter")
TIMEOUT = 1800


def _text(path):
    if path.stat().st_size > 16 << 20:
        raise ValueError(f"{path.name} exceeds 16 MiB")
    data = path.read_bytes()
    return data.decode("utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig")


def _package(value):
    """INI entries may use /Game/Map.Map or a quoted World object path."""
    value = value.strip().strip('"')
    if "'" in value:
        value = value.split("'", 1)[1].rstrip("'")
    return value.split(".", 1)[0] if value.startswith("/Game/") else None


def _settings(root):
    path = inside(root, "Config", "DefaultEngine.ini")
    if not path.is_file():
        return {}
    # Unreal INIs can repeat sections, keys and array operations.
    active = False
    result = {}
    for line in _text(path).splitlines():
        line = line.partition(";")[0].strip()
        if line.startswith("["):
            active = line.casefold() == "[/script/enginesettings.gamemapssettings]"
        elif active:
            key, _, value = line.partition("=")
            key = key.strip().casefold()
            if key in ("gamedefaultmap", "editorstartupmap", "globaldefaultgamemode"):
                result[key] = value.strip()
    return result


def _editor(root):
    # The descriptor's EngineAssociation is informational. Never use a project
    # value to locate an executable or search PATH relative to the project.
    configured = os.getenv("UE_EDITOR")
    if configured:
        path = Path(configured).expanduser()
        if not path.is_absolute():
            return None
    else:
        entries = [
            p
            for p in os.get_exec_path()
            if Path(p).is_absolute() and not Path(p).resolve().is_relative_to(root)
        ]
        found = shutil.which("UnrealEditor-Cmd", path=os.pathsep.join(entries))
        if not found:
            return None
        path = Path(found)
    path = path.resolve()
    if path.is_relative_to(root) or not path.is_file() or not os.access(path, os.X_OK):
        return None
    return str(path)


def _records(doc, field):
    values = doc.get(field, [])
    if not isinstance(values, list) or not all(
        isinstance(v, dict) and isinstance(v.get("Name"), str) and v["Name"].strip() for v in values
    ):
        raise ValueError(f"Expected {field} to contain named records in the .uproject")
    return values


def scan(source: Path) -> dict:
    """Inspect a project descriptor and enumerate only unpacked /Game content."""
    source = Path(source).expanduser().resolve()
    if not source.is_file() or source.suffix.lower() != ".uproject":
        raise ValueError(f"Select the source .uproject file, not a packaged game: {source}")
    root = source.parent
    try:
        doc = json.loads(_text(source))
    except ValueError as exc:
        raise ValueError(f"Invalid .uproject JSON in {source.name}: {exc}") from exc
    if not isinstance(doc, dict):
        raise ValueError("Expected a JSON object in the .uproject file")
    engine = doc.get("EngineAssociation") or None
    if engine is not None and not isinstance(engine, str):
        raise ValueError("Expected EngineAssociation to be a version string or identifier")
    modules = _records(doc, "Modules")
    plugins = _records(doc, "Plugins")
    enabled = sorted({p["Name"] for p in plugins if p.get("Enabled") is True})
    disabled = sorted({p["Name"] for p in plugins if p.get("Enabled") is False})
    names = sorted({m["Name"] for m in modules})
    additional = set()
    for module in modules:
        deps = module.get("AdditionalDependencies", [])
        if not isinstance(deps, list) or not all(isinstance(d, str) for d in deps):
            raise ValueError(f"Invalid AdditionalDependencies for {module['Name']}")
        additional.update(deps)
    code = bool(names or (root / "Source").is_dir())
    warnings = []
    maps, assets, external = [], 0, False
    packages = inventory.Packages()
    content = inside(root, "Content")
    if content.is_dir():

        def unreadable(error):
            raise error

        for directory, folders, files in os.walk(content, onerror=unreadable):
            folder = Path(directory)
            packages.scan_directory(folder, folders)
            rel = folder.relative_to(content)
            external |= "__ExternalActors__" in folders or "__ExternalObjects__" in folders
            for filename in files:
                suffix = Path(filename).suffix.lower()
                packages.visit(folder, rel, filename, suffix)
                if suffix == ".uasset":
                    assets += 1
                elif suffix == ".umap":
                    path = folder / filename
                    if path.is_symlink() or not path.is_file():
                        warnings.append(f"Skipped linked or unavailable map {filename}")
                        continue
                    maps.append("/Game/" + path.relative_to(content).with_suffix("").as_posix())
    maps.sort()
    settings = _settings(root)
    default = None
    for field in ("gamedefaultmap", "editorstartupmap"):
        if not settings.get(field):
            continue
        key = _package(settings[field])
        if key in maps:
            default = default or key
        else:
            warnings.append(f"Configured {field} is not an available /Game map")
    if not maps:
        warnings.append(
            "No unpacked .umap files found in Content. Obtain the source project and its assets."
        )
    elif not default:
        if len(maps) == 1:
            default = maps[0]
        else:
            warnings.append("Multiple maps and no available startup map. Select a map explicitly.")
    if code:
        warnings.append(
            "Project C++ modules may need building for the editor. Gameplay code is not converted."
        )
    if external:
        warnings.append(
            "External actor packages detected. Unloaded World Partition cells may be omitted."
        )
    editor = _editor(root)
    if not editor:
        warnings.append(
            "Set UE_EDITOR to a trusted absolute UnrealEditor-Cmd executable outside the project."
        )
    descriptors = inventory.plugin_descriptors(root, editor, set(enabled) | set(PLUGINS))
    if descriptors["not_found"]:
        warnings.append("Plugin descriptors absent from engine and project plugin folders: "
                        + ", ".join(descriptors["not_found"]))
    missing = [p for p in PLUGINS if p not in enabled]
    if missing:
        warnings.append(
            "The export requests these plugins for this launch only: " + ", ".join(missing)
        )
    return dict(
        name=source.stem,
        source=str(source),
        engine=engine,
        maps=maps,
        map_count=len(maps),
        default_map=default,
        game_default_map=_package(settings.get("gamedefaultmap", "")),
        editor_startup_map=_package(settings.get("editorstartupmap", "")),
        assets=assets,
        packages=packages.summary(warnings, maps),
        plugins=enabled,
        modules=names,
        has_code=code,
        dependencies=dict(
            editor=editor,
            required_plugins=list(PLUGINS),
            descriptors=descriptors,
            modules=sorted(additional),
            disabled_plugins=disabled,
            undeclared_or_disabled=missing,
        ),
        warnings=warnings,
    )


def _stage_content(source, directory, plugins):
    """Keep package paths stable, with no startup code/config from the project.

    The editor still parses trusted binary assets. This is a compatibility
    option for projects with unbuilt modules, not a sandbox.
    """
    descriptor = directory / source.name
    supported = sorted(set(plugins) & {"Water", "PCG", "AudioModulation", "ChaosVehiclesPlugin", "ChaosClothAsset"})
    descriptor.write_text(json.dumps(dict(
        FileVersion=3, Plugins=[dict(Name=p, Enabled=True) for p in [*supported, *PLUGINS]],
    )), encoding="utf-8")
    (directory / "Config").mkdir()
    (directory / "Config" / "DefaultEngine.ini").write_text(
        "[/Script/Engine.RendererSettings]\nr.GenerateMeshDistanceFields=False\nr.RayTracing=False\n",
        encoding="utf-8",
    )
    content = inside(source.parent, "Content")
    packages = inventory.EXTENSIONS

    def fail(error):
        raise error

    for path, folders, files in os.walk(content, onerror=fail):
        root = Path(path)
        folders[:] = [f for f in folders if not (root / f).is_symlink()]
        for name in files:
            asset = root / name
            if asset.suffix.lower() not in packages or asset.is_symlink() or not asset.is_file():
                continue
            target = directory / "Content" / asset.relative_to(content)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(asset, target)
    return descriptor


def _build_bridge(editor, kind, source):
    """Build only the checked-in editor adapters. Never accept plugin paths from assets."""
    import hashlib
    import sys

    editor = Path(editor).resolve()
    if sys.platform != "linux" or not (editor.parents[2] / "Build/BatchFiles/Linux/Build.sh").is_file():
        raise ValueError("Automatic bridge builds require a Linux Unreal Editor with Build.sh. "
                         "Set SCHWARTZ_FRACTURE_PLUGIN, SCHWARTZ_CLOTH_PLUGIN and SCHWARTZ_RAGDOLL_PLUGIN for prebuilt readers.")
    import fcntl

    tools = SCRIPT.parents[2] / "examples/agent"
    helper = tools / "fracture_build.py"
    plugin = tools / f"{kind.lower()}_bridge" / f"Schwartz{kind}.uplugin"
    key = hashlib.sha256(str(editor).encode())
    for path in [helper, plugin, editor.with_name("UnrealEditor.modules"),
                 *sorted((plugin.parent / "Source").rglob("*"))]:
        if path.is_file():
            key.update(path.name.encode())
            key.update(path.read_bytes())
    cache = (Path.home() / ".cache/schwartz/ue" / key.hexdigest()[:20]).resolve()
    if cache.is_relative_to(source.parent.resolve()):
        raise ValueError("The bridge build cache must be outside the Unreal project.")
    cache.mkdir(parents=True, mode=0o700, exist_ok=True)
    target = cache / "host" / "Plugins" / plugin.stem / plugin.name
    binary = target.parent / "Binaries/Linux" / f"libUnrealEditor-{plugin.stem}.so"
    with (cache / "build.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if target.is_file() and binary.is_file() and (cache / "ready").is_file():
            return target
        (cache / "ready").unlink(missing_ok=True)
        with (cache / "build.log").open("w+b") as log:
            result = subprocess.run(
                [sys.executable, "-I", str(helper), str(plugin), str(cache / "host"),
                 "--editor", str(editor)],
                cwd=cache, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                timeout=TIMEOUT,
            )
            if result.returncode or not binary.is_file():
                raise RuntimeError(f"Could not build {plugin.stem}. See {cache / 'build.log'}.")
        (cache / "ready").touch()
        return target


def _editor_bridges(source, editor=None, build=False):
    """Native code is opt-in from the caller only."""
    flags, plugins = [], list(PLUGINS)
    for kind in ("Fracture", "Cloth", "Ragdoll"):
        variable = f"SCHWARTZ_{kind.upper()}_PLUGIN"
        value = os.getenv(variable)
        if build and not value:
            value = _build_bridge(editor, kind, source)
        if not value:
            continue
        name = f"Schwartz{kind}"
        path = Path(value)
        if (not path.is_absolute() or path.resolve().name != name + ".uplugin"
                or not path.is_file() or source.resolve().parent in path.resolve().parents):
            raise ValueError(f"Set {variable} to an absolute, trusted {name}.uplugin outside the project.")
        plugins.append(name)
        flags.append("-PLUGIN=" + str(path.resolve()))
    return [*flags, "-EnablePlugins=" + ",".join(plugins)]


def _run_editor(editor, source, level, dest, *, landscapes=False, ocean_research=False,
                physics_bridges=False, original_project=None, region_cm=None):
    if not SCRIPT.is_file():
        raise ValueError(
            f"Missing Schwartz editor script {SCRIPT.name}. Restore the toolkit installation."
        )
    # Keep commandlet logs, user settings and scratch data outside the source
    # directory. Unreal itself can still create normal project-local caches.
    with tempfile.TemporaryDirectory(prefix="schwartz-ue-", dir=dest.parent) as tmp:
        tmp = Path(tmp)
        env = os.environ.copy()
        for key in ("PYTHONHOME", "PYTHONPATH", "PYTHONSTARTUP", "UE_PYTHONPATH"):
            env.pop(key, None)
        for key, sub in (
            ("HOME", "home"),
            ("TMP", "temp"),
            ("TEMP", "temp"),
            ("TMPDIR", "temp"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
        ):
            (tmp / sub).mkdir(exist_ok=True)
            env[key] = str(tmp / sub)
        env.update(
            SCHWARTZ_MAP=level, SCHWARTZ_EXPORT=str(dest),
            SCHWARTZ_GAME_MODE=_settings((original_project or source).parent).get("globaldefaultgamemode", ""),
            SCHWARTZ_REGION_CM=json.dumps(region_cm) if region_cm is not None else "",
            SCHWARTZ_LANDSCAPES="1" if landscapes else "0",
            SCHWARTZ_OCEAN_RESEARCH="1" if ocean_research else "0",
        )
        # A local per-run store also works on headless 5.9 installations without Zen.
        (tmp / "ddc").mkdir()
        env["UE-LocalDataCachePath"] = str(tmp / "ddc")
        args = [
            editor,
            str(source),
            "-run=pythonscript",
            f"-script={SCRIPT}",
            *_editor_bridges(original_project or source, editor, physics_bridges),
            "-unattended",
            "-nullrhi",
            "-nop4",
            "-NoSound",
            "-nosplash",
            "-NoLiveCoding",
            "-NoShaderCompile",
            "-NoAssetRegistryCache",
            "-NoZenAutoLaunch",
            "-DDC=(Local)",
            f"-LocalDataCachePath={tmp / 'ddc'}",
            "-DDC-ForceMemoryCache",
            "-NoCrashReports",
            "-NoCrashReportClient",
            "-NoCrashDialog",
            "-NoPythonPipInstall",
            "-NoAnalytics",
            "-NoTrace",
            "-NoTraceServer",
            "-NoAutoConnect",
            "-NoTraceThread",
            "-CoreLimit=4",
            "-CoreLimitPhysical=4",
            "-SaveToUserDir",
            f"-UserDir={tmp / 'user'}",
            f"-AbsLog={tmp / 'editor.log'}",
            "-stdout",
            "-FullStdOutLogOutput",
        ]
        with (tmp / "commandlet.log").open("w+b") as log:
            try:
                result = subprocess.run(
                    args,
                    cwd=tmp,
                    env=env,
                    stdin=subprocess.DEVNULL,
                    stdout=log,
                    stderr=subprocess.STDOUT,
                    timeout=TIMEOUT,
                )
            except subprocess.TimeoutExpired as exc:
                raise RuntimeError(
                    f"Unreal export of {level} timed out after {TIMEOUT}s. "
                    "Check project loading in the editor or select a smaller map."
                ) from exc
            except OSError as exc:
                raise RuntimeError(
                    f"Cannot launch UnrealEditor-Cmd. Check UE_EDITOR: {exc}"
                ) from exc
            if result.returncode or not (dest / "scene.json").is_file():
                log.seek(max(0, log.tell() - 65536))
                lines = log.read().decode("utf-8", "replace").splitlines()
                errors = [
                    line
                    for line in lines
                    if re.search(r"error|failed|exception|commandlet not found", line, re.I)
                ]
                detail = "\n".join((errors or lines)[-8:])[-1800:]
                reason = f"exit {result.returncode}" if result.returncode else "missing scene.json"
                raise RuntimeError(
                    f"Unreal export failed ({reason}). Open the project in a compatible editor, "
                    f"build its modules and enable {', '.join(PLUGINS)}.\n{detail}".strip()
                )


def export_project(
    source: Path, level: str | None, dest: Path, *,
    content_only=False, landscapes=False, ocean_research=False, physics_bridges=False, region_cm=None, project_scan=None,
) -> dict:
    """Run only for a trusted source, after explicit permission to launch Unreal."""
    if project_scan is None:
        info = scan(source)
    else:
        if Path(project_scan["source"]) != Path(source).resolve():
            raise ValueError("The scan belongs to a different project")
        info = dict(project_scan, warnings=list(project_scan["warnings"]))
    source = Path(info["source"])
    if ocean_research:
        content_only = landscapes = True
        if level is None:
            level = "/Game/Maps/L_Dev_Ocean"
    selected = info["default_map"] if level is None else _package(level)
    if not selected or selected not in info["maps"]:
        choices = ", ".join(info["maps"][:6]) or "no unpacked .umap files in Content"
        raise ValueError(f"Select an existing /Game map in {source.name}. Available: {choices}")
    box = inventory.parse_region(region_cm) if region_cm is not None else None
    if info["packages"]["lfs_pointers"]:
        raise ValueError("Unresolved Git LFS pointers in Content. Fetch the source packages before exporting.")
    editor = info["dependencies"]["editor"]
    if not editor:
        raise ValueError(
            "Set UE_EDITOR to the absolute path of a compatible, executable "
            "UnrealEditor-Cmd outside the source project, or install it on PATH."
        )
    dest = Path(dest).expanduser()
    if dest.is_symlink() or dest.resolve().is_relative_to(source.parent):
        raise ValueError("Choose an export directory outside the source Unreal project")
    dest = dest.resolve()
    if dest.exists() and (not dest.is_dir() or any(dest.iterdir())):
        raise ValueError(f"Use a new or empty export directory: {dest}")
    dest.mkdir(parents=True, exist_ok=True)
    flags = dict(landscapes=landscapes, ocean_research=ocean_research)
    staged_plugins = None
    if box is not None:
        flags["region_cm"] = box
    if physics_bridges:
        flags["physics_bridges"] = True
    if content_only:
        flags["original_project"] = source
        with tempfile.TemporaryDirectory(prefix="schwartz-assets-", dir=dest.parent) as tmp:
            staged = _stage_content(source, Path(tmp), info["plugins"])
            staged_plugins = sorted(p["Name"] for p in read(staged)["Plugins"] if p["Enabled"])
            _run_editor(editor, staged, selected, dest, **flags)
        info["warnings"] = [s for s in info["warnings"] if not s.startswith("Project C++")]
        info["warnings"].append(
            "Staged content only. Project modules, custom plugins and project configuration were omitted."
        )
    else:
        _run_editor(editor, source, selected, dest, **flags)
    scene = inside(dest, "scene.json")
    try:
        manifest = read(scene)
    except ValueError as exc:
        raise ValueError(f"Unreal produced invalid scene.json: {exc}") from exc
    if (
        not isinstance(manifest, dict)
        or manifest.get("version") != 1
        or not isinstance(manifest.get("actors"), list)
        or not isinstance(manifest.get("source"), dict)
        or manifest.get("error")
    ):
        raise ValueError(
            "Unreal did not produce a usable scene manifest. Check the selected map and plugins."
        )
    if _package(str(manifest["source"].get("map"))) != selected:
        raise ValueError(
            f"Unreal exported a different map. Expected {selected}. Check the selected map."
        )
    audit = inventory.report(info, selected, staged_plugins, manifest)
    if audit["map_external_actors"] == 0 or audit["partition"].get("available"):
        info["warnings"] = [s for s in info["warnings"] if not s.startswith("External actor packages detected.")]
    manifest["source"]["audit"] = audit
    manifest["warnings"] = list(dict.fromkeys([*manifest.get("warnings", []), *info["warnings"]]))
    write(scene, manifest)
    return dict(
        name=info["name"],
        source_audit=audit,
        map=selected,
        directory=str(dest),
        scene=str(scene),
        warnings=info["warnings"],
    )
