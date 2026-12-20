#!/usr/bin/env python3
"""Rebuild one Schwartz browser showcase. See REBUILD.md for inputs and examples."""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import zipfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
LANDSCAPE = "landscapes,instancing,shadows,cinematic,indirect,volumetrics,exposure,canopy,aerial"
SCENES = {
    "lower": ("lower-sector", "Lower Sector",
              "surfaces,shadows,cinematic,reflections,indirect,spotlights,weather,volumetrics,skies,radiance,rect_lights,reflection_maps,transmission,exposure,surface_cache,radiosity,adaptive_probes"),
    "nama": ("namaqualand", "Namaqualand", LANDSCAPE),
    "cove": ("smugglers-cove", "Smugglers Cove", LANDSCAPE + ",ocean"),
}
STAGES = ("export", "near", "materials", "bake", "cook", "sdk", "pack")
LOWER_SHA256 = "09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb"


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def overrides(src, scene, destination=None):
    """Verify named PNGs in the source kit. Never extract arbitrary archive paths."""
    expected = read_json(HERE / "overrides.json")[scene]
    if destination:
        destination.mkdir(parents=True, exist_ok=True)

    def accept(name, data):
        if hashlib.sha256(data).hexdigest() != expected[name]:
            raise ValueError(f"{scene} override differs from the release: {name}")
        if destination:
            (destination / name).write_bytes(data)

    if src.is_dir():
        for folder in (src / scene / "overrides", src / scene, src):
            if all((folder / name).is_file() for name in expected):
                for name in expected:
                    accept(name, (folder / name).read_bytes())
                return
        raise ValueError(f"Expected {len(expected)} PNGs in {src / scene / 'overrides'}")
    with zipfile.ZipFile(src) as archive:
        files = archive.infolist()
        for name in expected:
            suffix = f"/{scene}/overrides/{name}"
            found = [item for item in files if ("/" + item.filename).endswith(suffix)]
            if len(found) != 1 or found[0].file_size > 64 * 1024**2:
                raise ValueError(f"Expected one PNG at {scene}/overrides/{name} in {src}")
            accept(name, archive.read(found[0]))


def check_pack(work, compact, generated):
    cooked = work / "cooked"
    pack = read_json(cooked / "pack.json")
    meta = read_json(cooked / "meta.json")
    files = [layer[key] for layer in pack["layers"] for key in "abc"]
    for key in ("images", "lightmaps", "auxiliary"):
        files.extend(pack.get(key, []))
    for name in files:
        if Path(name).parts[0] in generated & {"materials", "bake"}:
            continue
        path = work / name
        small = path.parent / "compact" / path.name
        require_file(small if compact and small.is_file() else path)
    for name in meta.get("streams", []):
        require_file(cooked / name)
    for item in meta.get("detail", []):
        if not compact or item["tier"] == 1:
            require_file(cooked / item["file"])


def require_file(path):
    if not path.is_file() or not path.stat().st_size:
        raise ValueError(f"Missing or empty file: {path}")


def check_export(scene, lab):
    require_file(lab / "scene.json")
    if scene == "lower":
        require_file(lab / "cameras.json")
    else:
        require_file(lab / "instances.bin")
        require_file(lab / "terrain/terrain.json")
        if scene == "nama":
            require_file(lab / "lod_report.json")
            height, fields = "edit_0", ["Gravelly_Sand", "Sandy_Gravel", "Rock_Face", "Tiger_Rock"]
        else:
            height, fields = "merged", ["coast", "sand", "cliff", "ocean", "grass"]
            if (lab / "near.json").is_file():
                for item in read_json(lab / "near.json").values():
                    require_file(lab / item["glb"])
        require_file(lab / "terrain" / f"{height}.r16")
        for name in fields:
            require_file(lab / "terrain" / f"{height}_{name}.r8")
    folders = {"lower": ["glb"], "nama": ["lod/0", "lod/1", "hero_indexed"], "cove": ["glb", "dense"]}
    for folder in folders[scene]:
        if not any((lab / folder).glob("*.glb")):
            raise ValueError(f"No exported meshes in {lab / folder}")


def check_embree():
    compiler = os.environ.get("CXX", "c++")
    prefix = os.environ.get("EMBREE_ROOT")
    inc = os.environ.get("EMBREE_INCLUDE_DIR") or (Path(prefix) / "include" if prefix else None)
    lib = os.environ.get("EMBREE_LIBRARY_DIR")
    if prefix and not lib:
        lib = Path(prefix) / ("lib" if (Path(prefix) / "lib").is_dir() else "lib64")
    # Preprocess one include to catch a missing SDK before a long editor export.
    command = [compiler, "-std=c++17", "-fopenmp", "-E", "-x", "c++", "-"]
    if inc:
        command.insert(1, f"-I{inc}")
    result = subprocess.run(command, input=b"#include <embree4/rtcore.h>\n", stdout=subprocess.DEVNULL)
    if result.returncode:
        raise ValueError("Check CXX, OpenMP and the Embree 4 include directory")
    if lib:
        require_file(Path(lib) / "libembree4.so")
    elif not any(Path(subprocess.check_output([compiler, "-print-file-name=" + name],
                                              text=True).strip()).is_file()
                 for name in ("libembree4.so", "libembree4.a")):
        raise ValueError("Install Embree 4 development files or set EMBREE_LIBRARY_DIR")


def preflight(args):
    stages, scene, work = args.stages, args.scene, args.work
    programs, packages = set(), set()
    if "export" in stages:
        require_file(HERE / "export" / scene / "export.sh")
        if work.exists() and (not work.is_dir() or any(work.iterdir())):
            raise ValueError(f"Export needs an empty --work directory. Reuse {work} with --stages instead.")
        if scene != "lower":
            programs.add("curl")
        if scene == "cove":
            packages.add("PIL")
    if stages & {"export", "near"}:
        programs.update(("bash", "python3", "sha256sum"))
        editor = Path(os.environ.get("UE_EDITOR", ""))
        if not editor.is_absolute() or not editor.is_file() or not os.access(editor, os.X_OK):
            raise ValueError("Set UE_EDITOR to the absolute path of your Linux UnrealEditor-Cmd")
    if "near" in stages:
        tools = HERE / "export/cove" if "export" in stages else work
        require_file(tools / "near.sh")
        targets = read_json(tools / "near-targets.json")
        for name in args.near or targets:
            if name not in targets:
                raise ValueError(f"Unknown scan {name}. See {tools / 'near-targets.json'}")
            if "export" not in stages and not (work / "lab/near" / (name + ".glb")).is_file():
                require_file(work / "ue/Content/Smugglers_cove/meshes/terrain" / (name + ".uasset"))
    if scene == "lower" and stages & {"export", "materials"}:
        if not args.lower_source:
            raise ValueError("Supply the original archive with --lower-source /path/to/LowerSector.zip")
        with args.lower_source.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != LOWER_SHA256:
                raise ValueError("Expected the original LowerSector.zip. See export/lower/README.md")
    if "materials" in stages:
        require_file(HERE / "materials/build.py")
        require_file(HERE / "materials" / scene / "cook.py")
        overrides(args.overrides, scene)
        if scene != "lower":
            programs.add("curl")
        packages.update(("numpy", "cv2", "PIL"))
    if "bake" in stages:
        programs.update(("bash", os.environ.get("CXX", "c++")))
        packages.update(("numpy", "PIL"))
        require_file(args.baker / "bake.sh")
    if "cook" in stages:
        require_file(args.example / "cook.py")
        packages.update(("numpy", "scipy", "cv2", "PIL"))
    if scene == "lower" and stages & {"cook", "bake"}:
        require_file(args.example / "lights.json")
    if "export" not in stages and stages & {"near", "cook", "bake"}:
        check_export(scene, work / "lab")
    if "materials" not in stages and stages & {"cook", "bake"}:
        materials = work / "materials"
        index = read_json(materials / "index.json")
        for layer in index["layers"]:
            for key in "abc":
                require_file(materials / layer[key])
        for decal in index.get("decalLayers", []):
            require_file(materials / decal["file"])
        if scene != "lower" and "cook" in stages:
            require_file(materials / read_json(materials / "lighting.json")["file"])
    if "sdk" in stages:
        programs.update(("cargo", "rustc"))
        require_file(ROOT / "build.py")
        if "cook" not in stages:
            require_file(work / "cooked/stage.scw")
        if scene == "lower":
            require_file(HERE / "bake/cards.py")
            if "cook" not in stages:
                for name in ("meta.json", "pack.json", "bounce.bin"):
                    require_file(work / "cooked" / name)
        if args.geometry:
            require_file(HERE / "geometry.py")
            if "export" not in stages:
                require_file(work / "lab/scene.json")
            if "near" not in stages:
                require_file(work / "lab/near.json")
            if "cook" not in stages:
                require_file(work / "cooked/meta.json")
    if "pack" in stages:
        if args.geometry:
            require_file(HERE / "mesh_pages.js")
        for path in (HERE / "pack.py", HERE / "film.html", HERE / "score.js",
                     HERE / "player.js", args.example / "film.js"):
            require_file(path)
        if "sdk" not in stages:
            require_file(work / "cooked/sdk.mjs")
            if args.geometry:
                require_file(work / "cooked/geometry/index.json")
        if "cook" not in stages:
            check_pack(work, args.compact, stages)
    missing = [exe for exe in sorted(programs) if not shutil.which(exe)]
    if missing:
        raise ValueError("Missing executable(s) on PATH: " + ", ".join(missing))
    missing = [name for name in sorted(packages) if importlib.util.find_spec(name) is None]
    if missing:
        raise ValueError("Missing Python packages: " + ", ".join(missing) + ". See REBUILD.md")
    if "PIL" in packages:
        from PIL import features
        if not features.check("webp"):
            raise ValueError("Install Pillow with WebP enabled")
    if "bake" in stages:
        check_embree()
    # Respect custom Cargo sysroots, which can differ from rustc's default.
    if "sdk" in stages and not any("--sysroot" in value for key, value in os.environ.items()
                                   if key.endswith("RUSTFLAGS")):
        command = ["rustc", "--target", "wasm32-unknown-unknown", "--print", "target-libdir"]
        lib = Path(subprocess.check_output(command, cwd=ROOT, text=True).strip())
        if not any(lib.glob("libstd-*.rlib")):
            raise ValueError("Install the WebAssembly target with rustup target add wasm32-unknown-unknown")


def rebuild(args):
    scene, work = args.scene, args.work
    lab, materials, cooked = work / "lab", work / "materials", work / "cooked"
    scratch = work / ".recipes"
    python = sys.executable
    env = dict(os.environ, PYTHON=python, PYTHONDONTWRITEBYTECODE="1", OPENBLAS_NUM_THREADS="1")

    def run(*cmd):
        print("+", shlex.join(map(str, cmd)), flush=True)
        if not args.check:
            subprocess.run(cmd, check=True, cwd=work, env=env)

    print(f"Workspace: {work}")
    print("Selected stages:", ", ".join(s for s in STAGES if s in args.stages), flush=True)
    disk = next(p for p in (work, *work.parents) if p.is_dir())
    print(f"Available disk: {shutil.disk_usage(disk).free / 1024**3:.1f} GiB", flush=True)
    preflight(args)
    if not args.check:
        work.mkdir(parents=True, exist_ok=True)
    if "export" in args.stages:
        if not args.check:
            shutil.copytree(HERE / "export" / scene, work, dirs_exist_ok=True)
        run("bash", "export.sh", *([args.lower_source] if scene == "lower" else []))
    if "near" in args.stages:
        run("bash", "near.sh", *(args.near or []))
    if "materials" in args.stages:
        tools = scratch / "materials"
        staging = scratch / "profiles"
        if not args.check:
            # Keep raw texture downloads and all temporary projects out of the checkout.
            shutil.copytree(HERE / "materials" / scene, tools / scene, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns("overrides", "raw", "__pycache__"))
            shutil.copy2(HERE / "materials/build.py", tools / "build.py")
            overrides(args.overrides, scene, tools / scene / "overrides")
        lower = ["--lower-source", args.lower_source] if scene == "lower" else []
        run(python, tools / "build.py", scene, "--out", staging, *lower)
        if not args.check:
            # The material kit writes <output>/<scene>, the stage expects <work>/materials.
            for source in (staging / scene).rglob("*"):
                if source.is_file():
                    dest = materials / source.relative_to(staging / scene)
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    source.replace(dest)
    if "bake" in args.stages:
        tools = scratch / "bake"
        if not args.check:
            shutil.copytree(args.baker, tools, dirs_exist_ok=True)
            if scene == "lower":
                shutil.copy2(args.example / "lights.json", tools / "lights.json")
        run("bash", tools / "bake.sh", lab, materials, work / "bake", str(args.threads))
    if "cook" in args.stages:
        run(python, args.example / "cook.py", work, cooked)
    if "sdk" in args.stages:
        modules = SCENES[scene][2]
        if scene == "lower":
            run(python, HERE / "bake/cards.py", cooked,
                *(["--precise-emission"] if args.precise_emission else []),
                *(["--secondary-cards", str(args.secondary_cards)] if args.secondary_cards else []),
                *(["--card-coverage"] if args.card_coverage else []))
            modules += ",horizon_ao"
            if args.secondary_cards:
                modules += ",layered_cards"
        if args.geometry:
            policy = ["--bounded"] if args.bounded else ["--graph"] if args.graph else []
            run(python, HERE / "geometry.py", work, *policy,
                *(["--page-codec"] if args.page_codec else []), *(["--sand"] if args.sand else []))
            modules += ",virtual_geometry"
        if args.webgpu:
            modules += ",visibility_buffer" if args.geometry else ",webgpu"
            if args.graph:
                modules += ",geometry_traversal,geometry_residency,render_graph"
            if args.scene == "lower":
                modules += ",hierarchical_reflections,render_graph,transport_links,tiled_lights"
        run(python, ROOT / "build.py", "--level", cooked / "stage.scw", "--compact",
            "--modules", modules, "--sdk-only", "--sdk", cooked / "sdk.mjs",
            "--report", cooked / "build.json")
    if "pack" in args.stages:
        run(python, HERE / "pack.py", work, cooked, args.example / "film.js",
            args.output, *(["--compact"] if args.compact else []),
            *(["--geometry"] if args.geometry else []))
    if args.check:
        print("Preflight passed. No stages ran.")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("scene", choices=SCENES)
    cli.add_argument("--work", type=Path, help="One scene root, default dist/showcase/<scene>")
    cli.add_argument("--lower-source", type=Path, help="Original LowerSector.zip")
    cli.add_argument("--overrides", type=Path, default=HERE / "materials",
                     help="Directory or ZIP containing <scene>/overrides/*.png")
    cli.add_argument("--stages", help="Comma-separated subset in build order: " + ",".join(STAGES))
    cli.add_argument("--near", nargs="*", metavar="MESH", help="Add Cove near export, optionally by mesh name")
    cli.add_argument("--skip-bake", action="store_true", help="Skip tracing. Existing maps are still used.")
    cli.add_argument("--threads", type=int, default=5, help="CPU threads for offline tracing")
    cli.add_argument("--compact", action="store_true", help="Package smaller textures and one detail tier")
    cli.add_argument("--geometry", action="store_true", help="Cook and package streamed near geometry for Cove")
    cli.add_argument("--bounded", action="store_true", help="Conservative graph and proxy errors for Cove")
    cli.add_argument("--graph", action="store_true", help="Use the graph cooker for Cove, implies --geometry")
    cli.add_argument("--page-codec", action="store_true", help="Repack lossless pages for Cove, implies --geometry")
    cli.add_argument("--sand", action="store_true", help="Stream both Cove sand scans, implies --graph --page-codec")
    cli.add_argument("--webgpu", action="store_true", help="Include WebGPU, WebGL 2 and optional GPU page drawing")
    cli.add_argument("--precise-emission", action="store_true", help="Preserve dim emissive colour in Lower Sector")
    cli.add_argument("--card-coverage", action="store_true", help="Prioritize card coverage for authored cameras")
    cli.add_argument("--secondary-cards", type=int, default=0,
                     help="Budget a second surface per cell in Lower Sector (0 to 131072)")
    cli.add_argument("--output", type=Path, help="Destination HTML file")
    cli.add_argument("--check", action="store_true", help="Check inputs and print commands without building")
    args = cli.parse_args()
    folder, title, _ = SCENES[args.scene]
    args.example = ROOT / "examples" / folder
    args.baker = HERE / "bake" / ("lower" if args.scene == "lower" else "landscapes")
    args.work = (args.work or ROOT / "dist/showcase" / args.scene).resolve()
    if args.work.is_relative_to(HERE):
        cli.error("Use a workspace outside the showcase source directory")
    args.overrides = args.overrides.resolve()
    for key in ("EMBREE_ROOT", "EMBREE_INCLUDE_DIR", "EMBREE_LIBRARY_DIR", "CARGO_TARGET_DIR"):
        if os.environ.get(key):
            os.environ[key] = str(Path(os.environ[key]).resolve())
    if args.lower_source:
        args.lower_source = args.lower_source.resolve()
    name = title + (" Compact" if args.compact else "") + ".html"
    args.output = (args.output or args.work / name).resolve()
    if args.output.suffix.lower() != ".html" or args.output == HERE / "film.html":
        cli.error("Choose a destination .html file distinct from the player template")
    args.stages = set(args.stages.split(",")) if args.stages is not None else set(STAGES) - {"near"}
    if args.near is not None:
        args.stages.add("near")
    if args.skip_bake:
        args.stages.discard("bake")
    if not args.stages or args.stages.difference(STAGES):
        cli.error("Expected one or more stages from " + ",".join(STAGES))
    if "near" in args.stages and args.scene != "cove":
        cli.error("The near stage is specific to cove")
    if args.bounded:
        args.graph = True
    if args.sand:
        args.graph = args.page_codec = True
    if args.graph or args.page_codec:
        if "sdk" not in args.stages:
            mode = "--bounded" if args.bounded else "--sand" if args.sand else "--page-codec" if args.page_codec else "--graph"
            cli.error(f"{mode} cooks near geometry in the SDK stage. Use --geometry to package existing archives.")
        args.geometry = True
    if args.webgpu and "sdk" not in args.stages:
        cli.error("--webgpu selects the renderer when building the SDK. Include the sdk stage.")
    if args.precise_emission and (args.scene != "lower" or "sdk" not in args.stages):
        cli.error("--precise-emission needs Lower Sector and the sdk stage.")
    if not 0 <= args.secondary_cards <= 131072:
        cli.error("--secondary-cards must be between 0 and 131072")
    if args.secondary_cards and (args.scene != "lower" or "sdk" not in args.stages):
        cli.error("--secondary-cards needs Lower Sector and the sdk stage.")
    if args.card_coverage and not args.secondary_cards:
        cli.error("--card-coverage needs --secondary-cards")
    if args.geometry and (args.scene != "cove" or not args.stages & {"sdk", "pack"}):
        cli.error("--geometry needs Cove and an sdk or pack stage")
    if {"cook", "pack"} <= args.stages and "sdk" not in args.stages:
        cli.error("The SDK embeds stage.scw. Include sdk between cook and pack.")
    if not 1 <= args.threads <= 256:
        cli.error("Choose 1–256 threads")
    try:
        rebuild(args)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(f"Command exited with status {exc.returncode}") from exc
    except (OSError, ValueError, KeyError, zipfile.BadZipFile) as exc:
        cli.error(str(exc))


if __name__ == "__main__":
    main()
