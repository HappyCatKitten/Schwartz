"""CLI and MCP share this command registry and the same validation path."""

import argparse
import contextlib
import json
from pathlib import Path
import sys

from .project import ACTIONS, BODIES, NAME, inside, new_project, vector


def triple(text):
    try:
        return vector([float(n) for n in text.split(",")], -36000, 36000, "vector")
    except (ValueError, TypeError):
        raise argparse.ArgumentTypeError(
            "Use three comma-separated numbers, e.g. 0,1.5,-4"
        ) from None


def command_tree():
    cli = argparse.ArgumentParser(
        prog="schwartz",
        allow_abbrev=False,
        description="Build, inspect and test a Schwartz scene. Coordinates are X,Y,Z in metres. Y is up.",
        epilog="Use --project PATH and --json anywhere. Paths are relative to the project folder.",
    )
    cli.add_argument("--project", default=".", help="project directory or MCP workspace")
    cli.add_argument("--json", action="store_true", help="emit one machine-readable object")
    commands = cli.add_subparsers(dest="command", required=True, metavar="command")
    registry = {}

    def tool(path, description):
        parts = path.split()
        subs = commands
        if len(parts) > 1:
            parent = commands.choices.get(parts[0])
            if parent is None:
                parent = commands.add_parser(parts[0], help=description, allow_abbrev=False)
                parent.children = parent.add_subparsers(dest="sub", required=True)
            subs = parent.children
        p = subs.add_parser(
            parts[-1], help=description, description=description, allow_abbrev=False
        )
        registry[path] = p
        return p

    new = tool("new", "Create a project with an interactive pickup and goal.")
    new.add_argument("path", help="empty or new folder")
    new.add_argument("--title")
    new.add_argument("--empty", action="store_true", help="start with just the floor and spawn")
    for path, help_text in [
        ("import", "Import a static GLB, glTF, OBJ, FBX or Blender asset."),
        ("optimise", "Make a separate reduced geometry and texture LOD."),
        ("material", "Generate a PBR material from a tileable image."),
        ("library use", "Import a cached model into the project."),
    ]:
        p = tool(path, help_text)
        p.add_argument({"optimise": "asset", "library use": "item"}.get(path, "source"))
        p.add_argument("--name", help="unique project identifier")
        p.add_argument(
            "--size",
            type=int,
            default=256 if path == "optimise" else 512,
            help="texture edge in pixels",
        )
        if path == "optimise":
            p.add_argument("--ratio", type=float, default=0.5, help="fraction of triangles to keep")
        if path == "material":
            for k, v in (("roughness", 0.55), ("metallic", 0.0), ("strength", 1.0)):
                p.add_argument("--" + k, type=float, default=v)
    p = tool("library search", "Search local GLBs and the pinned CC0 catalog.")
    p.add_argument("query", nargs="?", default="")
    tool("library fetch", "Fetch and verify a catalog GLB.").add_argument("item")
    p = tool("library add", "Register your own GLB with its provenance.")
    p.add_argument("item")
    p.add_argument("source")
    p.add_argument("--license", required=True, choices=["CC0-1.0", "LicenseRef-Owned"])
    p.add_argument("--credit", required=True)
    for action, summary in [
        ("place", "Place a model, box, sphere, cylinder, spawn or light."),
        ("move", "Edit a named actor, including its transform, material or behaviour."),
    ]:
        p = tool(action, summary)
        if action == "place":
            p.add_argument("asset")
            p.add_argument("--name")
        else:
            p.add_argument("name")
            p.add_argument("--asset", help="replace the current mesh or primitive")
        p.add_argument("--at", type=triple, metavar="X,Y,Z")
        p.add_argument("--rotation", type=triple, metavar="X,Y,Z", help="degrees")
        p.add_argument("--scale", type=triple, metavar="X,Y,Z")
        p.add_argument("--color", type=triple, metavar="R,G,B", help="sRGB tint from 0 to 1")
        for field in ("roughness", "metallic", "glow", "speed", "amplitude", "range"):
            p.add_argument("--" + field, type=float)
        p.add_argument("--material", help="generated material name or - to restore the original")
        p.add_argument("--body", choices=BODIES)
        p.add_argument("--action", choices=ACTIONS)
        p.add_argument(
            "--background",
            action=argparse.BooleanOptionalAction,
            default=None,
            help="exclude the actor from automatic camera framing",
        )
    tool("remove", "Remove one named placement, preserving the original asset.").add_argument(
        "name"
    )
    tool("list", "List all named assets, materials and scene actors.")
    p = tool("camera", "Set the startup camera and orbit target.")
    p.add_argument("--position", type=triple, required=True)
    p.add_argument("--target", type=triple, required=True)
    p.add_argument("--fov", type=float, default=44, help="vertical degrees")
    p = tool("lighting bake", "Bake static lightmaps with optional HDR reflection capture.")
    p.add_argument("--resolution", type=int, default=128)
    p.add_argument("--samples", type=int, default=16)
    p.add_argument("--reflections", action="store_true")
    p.add_argument("--position", type=triple, help="reflection probe position")
    p.add_argument("--edge", type=int, choices=[128, 192, 256], default=128)
    p.add_argument("--reflection-samples", type=int, default=64)
    for key, summary in [
        ("inspect", "Render orbit views and inspection passes."),
        ("test", "Check an approved visual baseline or run the default playtest."),
        ("benchmark", "Measure actual frame throughput and rendering costs."),
        ("record", "Record an orbit or a JSON camera path as MP4."),
        ("playtest", "Run fixed-step player inputs and assertions."),
    ]:
        p = tool(key, summary)
        for option in ("width", "height"):
            p.add_argument("--" + option, type=int)
        p.add_argument("--out", help="project-relative results directory")
        if key in ("inspect", "test", "record", "benchmark"):
            p.add_argument("--focus", help="named subject for the camera")
            p.add_argument("--light", choices=["day", "night", "scene"])
            p.add_argument("--elevation", type=float, help="orbit elevation in degrees")
        if key in ("inspect", "test"):
            p.add_argument(
                "--view",
                choices=[
                    "beauty",
                    "wireframe",
                    "albedo",
                    "normals",
                    "depth",
                    "material",
                    "ao",
                    "sun",
                    "indirect",
                ],
            )
            p.add_argument("--angles", type=int)
            p.add_argument("--camera", choices=["orbit", "scene"])
        if key == "test":
            p.add_argument("--visual", action="store_true")
            p.add_argument("--baseline", default="default")
            p.add_argument(
                "--update", action="store_true", help="explicitly approve a new baseline"
            )
            p.add_argument(
                "--tolerance", type=int, default=10, help="max channel delta ignored, 0 to 255"
            )
            p.add_argument(
                "--max-change",
                type=float,
                default=0.01,
                help="fraction of changed pixels allowed per view",
            )
        if key == "benchmark":
            p.add_argument("--target-fps", type=float)
            p.add_argument("--frames", type=int, default=120)
        if key == "record":
            p.add_argument("--path", help="JSON keyframe file")
            p.add_argument("--fps", type=int, default=24)
            p.add_argument("--seconds", type=float, default=6)
        if key == "playtest":
            p.add_argument("--steps", help="JSON array of inputs and assertions")
    tool(
        "unreal scan", "List maps, modules and plugins without launching Unreal Editor."
    ).add_argument("source", help="Unreal .uproject file")
    p = tool("unreal city", "Cook static scene.json exports from one map into a streamed city and fly through it.")
    p.add_argument("source", help="An exported scene.json or a folder of district folders containing scene.json")
    p.add_argument("--out", required=True, help="New output directory")
    p.add_argument("--size", type=int, default=128, help="Texture side, a power of two from 4 to 1024")
    p.add_argument("--pitch", type=int, default=96, help="Target cell width in metres")
    p.add_argument("--build", action=argparse.BooleanOptionalAction, default=True, help="Include the browser player")
    for action, help_text in [
        ("export", "Export a map from a trusted .uproject with the local Unreal Editor."),
        (
            "convert",
            "Convert a trusted .uproject or exported scene.json into a new Schwartz web project.",
        ),
    ]:
        p = tool("unreal " + action, help_text)
        p.add_argument(
            "source",
            help="Path to .uproject"
            + (" or an exported scene.json" if action == "convert" else ""),
        )
        p.add_argument("--out", required=True, help="New output directory")
        p.add_argument("--map", help="Unreal package path, for example /Game/Maps/City")
        p.add_argument(
            "--region-cm",
            help="Load a World Partition box in UE coordinates, minX,minY,minZ,maxX,maxY,maxZ (cm).",
        )
        p.add_argument(
            "--content-only", action="store_true",
            help="Stage asset packages in a temporary project without project C++ or custom plugins.",
        )
        p.add_argument(
            "--physics-bridges", action="store_true",
            help="Build and cache the Schwartz fracture, channel, Landscape, cloth and ragdoll readers using a Linux Unreal Editor.",
        )
        p.add_argument(
            "--landscapes", action="store_true",
            help="Export supported Landscape heightfields as static geometry.",
        )
        p.add_argument(
            "--ocean-research", action="store_true",
            help="Include OceanResearch waves, weather and hull data. Implies --content-only, "
            "--landscapes and a default map of /Game/Maps/L_Dev_Ocean.",
        )
        if action == "convert":
            p.add_argument("--all-maps", action="store_true", help="Convert all project maps and start the default level in a browser launcher.")
            p.add_argument("--camera", help="Camera label or name from the source map")
            p.add_argument(
                "--preserve-materials", metavar="PREVIOUS",
                help="Carry local material edits from a prior conversion of this map into a new output directory.",
            )
            p.add_argument("--size", type=int, default=256, help="Square texture edge in pixels")
            p.add_argument(
                "--build",
                action=argparse.BooleanOptionalAction,
                default=True,
                help="Compile dist/index.html",
            )
            p.add_argument(
                "--preview",
                action="store_true",
                help="Render a screenshot for the migration report",
            )
            p.add_argument(
                "--open",
                action="store_true",
                help="Open the finished browser build on this desktop (CLI only)",
            )
    tool("doctor", "Check tools, assets, actor references and lighting freshness.")
    tool("build", "Produce a self-contained dist/index.html.").add_argument(
        "--web", action="store_true"
    )
    commands.add_parser("mcp", help="Serve toolkit commands over MCP stdio in this workspace.")
    return cli, registry


def normalized(args):
    # argparse otherwise treats negative comma-separated coordinates as switches.
    out = []
    it = iter(args)
    for arg in it:
        if arg in ("--at", "--position", "--rotation", "--scale", "--target", "--color", "--region-cm"):
            arg = arg + "=" + next(it, "")
        out.append(arg)
    return out


def run(root, opt, sandbox=None):
    from . import workspace

    key = opt.command
    if key == "new":
        dest = (root / opt.path).resolve()
        if sandbox and not dest.is_relative_to(sandbox):
            raise ValueError("New project must be inside the workspace.")
        return new_project(dest, opt.title or dest.name, opt.empty)
    if not root.is_dir():
        raise ValueError(f"No directory at {root}")
    if key == "doctor":
        from .doctor import doctor

        return doctor(root)
    if key == "unreal":
        if opt.sub == "city":
            from .city import convert_city

            return convert_city(root, opt, sandbox)
        from .unreal import unreal

        return unreal(root, opt, sandbox)
    if key == "library":
        return workspace.library(root, opt, sandbox)
    if key in ("place", "move", "list", "camera", "remove"):
        return workspace.edit(root, opt)
    if key in ("import", "material", "optimise"):
        return workspace.register(root, opt, sandbox)
    if key in ("build", "lighting"):
        from .packager import build, bake_lighting

        return build(root) if key == "build" else bake_lighting(root, opt)
    from .checks import browser

    return browser(root, opt, sandbox)


@contextlib.contextmanager
def project_lock(root, opt):
    """Serialise writes across agents and terminals without leaving stale locks."""
    if (
        opt.command in ("new", "list", "doctor", "unreal")
        or (opt.command == "library" and opt.sub == "search")
        or not (root / NAME).is_file()
    ):
        yield
        return
    path = inside(root, ".schwartz", "project.lock")
    path.parent.mkdir(exist_ok=True)
    with path.open("a+b") as lock:
        try:
            if sys.platform == "win32":
                import msvcrt

                lock.seek(0)
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise RuntimeError(
                f"Project is busy. Retry when the current operation finishes: {root}"
            ) from exc
        yield


def execute(root, opt, sandbox=None):
    command = " ".join(filter(None, [opt.command, getattr(opt, "sub", None)]))
    try:
        with project_lock(root, opt), contextlib.redirect_stdout(sys.stderr):
            result = run(root, opt, sandbox)
        ok = result.get("passed", True)
        return dict(ok=ok, command=command, **result), 0 if ok else 1
    except Exception as exc:
        error = str(exc) or type(exc).__name__
        if isinstance(exc, ModuleNotFoundError):
            error += ". Install the toolkit requirements in your active Python environment."
        return dict(ok=False, command=command, error=error), 2


def main():
    args = sys.argv[1:]
    machine = "--json" in args
    cli, _ = command_tree()
    global_args = []
    while "--project" in args:
        i = args.index("--project")
        if i + 1 == len(args):
            break
        global_args.extend(args[i : i + 2])
        del args[i : i + 2]
    for arg in args[:]:
        if arg.startswith("--project="):
            global_args.append(arg)
            args.remove(arg)
    local_args = [arg for arg in args if arg != "--json"]
    try:
        opt = cli.parse_args(global_args + normalized(local_args))
    except SystemExit as exc:
        if not machine or not exc.code:
            raise
        print(
            json.dumps(
                {
                    "ok": False,
                    "command": local_args[0] if local_args else "",
                    "error": "Invalid arguments. See stderr or --help.",
                }
            )
        )
        return 2
    root = Path(opt.project).expanduser().resolve()
    if opt.command == "mcp":
        try:
            from .protocol import serve

            serve(root)
            return 0
        except ImportError as e:
            print(f"Install the MCP dependencies first ({e})", file=sys.stderr)
            return 2
    result, code = execute(root, opt)
    if machine:
        print(json.dumps(result, allow_nan=False))
    else:
        from .console import display

        display(result)
    return code
