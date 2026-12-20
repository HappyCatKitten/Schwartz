#!/usr/bin/env python3
"""Package a Schwartz game. Python 3.11+, Cargo and no pip packages."""
import argparse
import base64
import gzip
import hashlib
import html
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tomllib
from tools import budgets, paged

ROOT = Path(__file__).resolve().parent
WEB = ROOT / "web"
TARGET = "wasm32-unknown-unknown"
FEATURES = tomllib.loads((ROOT / "Cargo.toml").read_text())["features"]
MODULES = set(FEATURES) - {"default", "desktop", "mesh_replay", "lifecycle"}

# The whole frame must be supported. A selected effect must not disappear
# silently when the packager includes the second rendering backend.
WEBGPU_MODULES = set(("radiance_stream webgpu ray_mesh triangle_trace render_graph horizon_ao gpu_geometry geometry_residency geometry_feedback geometry_traversal visibility_buffer visibility_batching microtriangles renderer culling geometry scene levels models gameplay physics "
                      "audio navigation multiplayer checkpoint constraints chaos chaos_vehicles chaos_fields chaos_character chaos_cloth chaos_capsules chaos_limits chaos_sliders chaos_channels chaos_heightfield physics_api jobs "
                      "profiling partition city_stream clusters virtual_geometry occlusion spotlights tiled_lights "
                      "shadows receiver_plane bloom terrain skies textures scans animation radiance shadow_pages shadow_feedback indirect reflections hierarchical_reflections "
                      "stream_budget delivery stable_sun "
                      "taa upscale supersample texture_stream material_tiles surface_cache card_occluders card_guides layered_cards adaptive_probes radiosity transport_links cinematic exposure rect_lights local_shadows reflection_maps probes "
                      "transmission particles weather storm_sky surfaces instancing geometry_views landscapes canopy water ocean swell buoyancy stellar satellite plumes volumetrics aerial "
                      "contact_shadows finishes coatings material_layers flora worlds wildlife showcase").split())


def resolve(roots):
    """Expand the actual Cargo feature graph, reusing it for the web host."""
    seen = set()
    todo = list(roots)
    while todo:
        key = todo.pop()
        if key in seen:
            continue
        if key not in MODULES:
            raise ValueError(f"Unknown module {key!r}. Choose from {', '.join(sorted(MODULES))}")
        seen.add(key)
        todo.extend(FEATURES[key])
    return seen


def load_manifest(file, virtual):
    if file is None:
        return {}, None, [], paged.attachments({}, Path("."), virtual)
    data = tomllib.loads(file.read_text())
    project, engine = data.get("game", {}), data.get("engine", {})
    if not isinstance(project, dict) or not isinstance(engine, dict):
        raise ValueError("Expected [game] and [engine] sections")
    for key in ("partition", "texture"):
        if key in data:
            if key in project:
                raise ValueError(f"Specify a single {key} file in the manifest")
            project[key] = data.pop(key)
    for group, keys in [(data, {"game", "engine", "geometry", "budget"}),
                        (project, {"title", "objective", "level", "model", "partition", "texture", "materials"}),
                        (engine, {"modules", "exclude"})]:
        if unknown := group.keys() - keys:
            raise ValueError(f"Unrecognized manifest keys {', '.join(sorted(unknown))}")
    for key, value in project.items():
        if not isinstance(value, str) or "\0" in value:
            raise ValueError(f"game.{key} must be a string")
        if key in ("level", "model", "partition", "texture", "materials"):
            project[key] = file.parent / value
    for key, items in engine.items():
        if not isinstance(items, list) or not all(isinstance(s, str) for s in items):
            raise ValueError(f"engine.{key} must be an array of module names")
        resolve(items)
    project["_budget"] = budgets.validate(data.get("budget", {}), MODULES)
    meshes = paged.attachments(data.get("geometry", {}), file.parent, virtual)
    return project, engine.get("modules"), engine.get("exclude", []), meshes


def level_requires(path, attachments=(), partition_meshes=(), usage=None):
    """Validate SCWORLD v1 and select the modules required to load the level."""
    data = path.read_bytes()
    if len(data) < 204 or data[:8] != b"SCWORLD\x01":
        raise ValueError(f"{path} is not a Schwartz v1 level")
    actors, strokes, meshes = struct.unpack_from("<III", data, 8)
    end = 204 + actors * 128 + strokes * 24
    if actors > 4096 or strokes > 2048 or meshes > 256 or len(data) < end:
        raise ValueError(f"{path} contains an invalid level header")
    for slot in partition_meshes:
        if slot >= meshes:
            raise ValueError(f"Missing partition mesh slot {slot} in {path}")
        if slot in attachments:
            raise ValueError(f"Mesh slot {slot} is shared by the partition and virtual geometry")
    settings = struct.unpack_from("<40f", data, 20)
    terrain, seed = settings[:2]
    camera = struct.unpack_from("<6f", data, 180)
    if (terrain not in (0, 1, 2, 3) or not seed.is_integer() or not 0 <= seed <= 65535
            or not all(abs(v) <= 100000 for v in settings) or not all(map(math.isfinite, camera))):
        raise ValueError(f"{path} contains invalid level settings")
    kinds, ids = set(), set()
    for i in range(actors):
        row = struct.unpack_from("<32f", data, 204 + i * 128)
        number, kind = row[:2]
        if (not all(map(math.isfinite, row)) or not number.is_integer() or number in ids
                or not 1 <= number <= 60000 or not kind.is_integer()
                or not (0 <= kind <= 22 or 100 <= kind < 100 + meshes)):
            raise ValueError(f"{path} contains invalid actor {i + 1}")
        ids.add(number)
        kinds.add(kind)
        if usage:
            usage.actor(row)
    for slot in attachments:
        if 100 + slot not in kinds:
            raise ValueError(f"No actor in {path} references geometry slot {slot}")
    for i in range(strokes):
        row = struct.unpack_from("<6f", data, 204 + actors * 128 + i * 24)
        if not all(map(math.isfinite, row)) or row[4] not in (0, 1, 2, 3):
            raise ValueError(f"{path} contains an invalid terrain stroke")
    buf = memoryview(data)
    for i in range(meshes):
        if len(data) < end + 8:
            raise ValueError(f"{path} is missing mesh {i + 1}")
        n, m = struct.unpack_from("<II", data, end)
        first = end + 8
        split = first + 48*n
        end = split + 4*m
        if not (3 <= n <= 1_000_000 and 3 <= m <= 6_000_000 and m % 3 == 0 and end <= len(data)):
            raise ValueError(f"{path} contains an invalid mesh header")
        for vertex in struct.iter_unpack("<12f", buf[first:split]):
            if not all(map(math.isfinite, vertex)) or vertex[11] < 0 or max(map(abs, vertex[:3])) > 1e6:
                raise ValueError(f"{path} contains an invalid vertex in mesh {i + 1}")
            if usage:
                usage.vertex(i, vertex[11])
        if any(index >= n for index, in struct.iter_unpack("<I", buf[split:end])):
            raise ValueError(f"{path} contains an invalid index in mesh {i + 1}")
        if i in partition_meshes:
            paged.check_mesh(i, buf[first:split], buf[split:end], partition_meshes)
    if end != len(data):
        raise ValueError(f"{path} contains unexpected trailing data")
    required = {"levels"}
    if terrain < 2 or strokes or (terrain == 2 and seed == 0x5247):
        required.add("terrain")
    if kinds & {5, 6, 7}:
        required.add("scans")
    if kinds & {8, 18, 19}:
        required.add("flora")
    return required


def explain(requested, required, project, enabled, from_partition=()):
    """Keep a shortest path from a request, target, or authored asset to every module."""
    paths = {name: ["selected", name] for name in sorted(requested)}
    for name in sorted(required - requested):
        source = {"renderer": "player", "physics_api": "physics SDK", "models": "model",
                  "virtual_geometry": "geometry", "texture_stream": "texture", "material_tiles": "texture"}
        if name in from_partition:
            source[name] = "world pack" if name == "partition" else "partition"
        paths[name] = [source.get(name, "level" if "level" in project else "host"), name]
    pending = list(paths)
    while pending:
        parent = pending.pop(0)
        for child in FEATURES[parent]:
            if child not in paths:
                paths[child] = paths[parent] + [child]
                pending.append(child)
    assert paths.keys() == enabled
    return dict(sorted(paths.items()))


def build_signature():
    # Keep --skip-build useful during host iteration. Stale Rust exports,
    # baked shader text and binary geometry must never be reused.
    checksum = hashlib.sha256()
    files = [ROOT / f for f in ("Cargo.toml", "Cargo.lock", "build.rs", "assets/formations.bin")]
    files += sorted((ROOT / "src").rglob("*.rs"))
    files += sorted((ROOT / "shaders").glob("*"))
    for path in files:
        if path.is_file():
            checksum.update(str(path.relative_to(ROOT)).encode())
            checksum.update(path.read_bytes())
    return checksum.hexdigest()


def validate_destinations(args, project):
    """Reject output collisions before compiling or opening any destination."""
    outputs = [args.report]
    if not (args.plan or args.explain):
        outputs.extend([args.sdk, args.native])
        if not args.native_only and not args.sdk_only:
            outputs.append(args.out)
    inputs = [p for p in (args.game, args.partition, args.texture, args.materials, project.get("level"), project.get("model")) if p]
    inputs += list(args.geometry.values())
    inputs += [ROOT / f for f in ("Cargo.toml", "Cargo.lock", "build.py", "build.rs", "tools/materials.py", "tools/variants.py")]
    for folder in ("src", "native", "web", "shaders", "assets"):
        inputs.extend((ROOT / folder).rglob("*"))
    outputs = [o for o in outputs if o is not None]
    for i, out in enumerate(outputs):
        if out.exists() and not out.is_file():
            raise ValueError(f"Expected a file destination at {out}")
        absolute = out.resolve()
        for other in inputs + outputs[:i]:
            if absolute == other.resolve() or (out.exists() and other.exists() and other.samefile(out)):
                raise ValueError(f"Output collision between {out} and {other}")


def configuration(args):
    project, selected, excluded, args.geometry = load_manifest(args.game, args.virtual)
    inherited = project.pop("partition", None)
    args.partition = args.partition or inherited
    inherited = project.pop("materials", None)
    args.materials = args.materials or inherited
    args.graph = None
    args.variants = None
    usage = None
    if getattr(args, "fixed_level", False):
        from tools.variants import MaterialUse
        usage = MaterialUse()
    inherited = project.pop("texture", None)
    args.texture = args.texture or inherited
    if args.modules is not None:
        selected = args.modules.replace(",", " ").split()
    if args.level or args.model:
        project.pop("model", None)
        project.pop("level", None)
        project["level" if args.level else "model"] = args.level or args.model
    if "level" in project and "model" in project:
        raise ValueError("Specify one game.level or game.model")
    if usage and ("level" not in project or args.geometry or args.partition):
        raise ValueError("--fixed-level needs one SCWORLD level without external geometry or a partition")
    if args.geometry and "level" not in project:
        raise ValueError("Virtual geometry needs a .scw level with corresponding custom slots")
    if args.partition and "level" not in project:
        raise ValueError("A partition needs a .scw level for its persistent scene and shared meshes")
    if args.stream and not (args.geometry or args.partition or args.texture):
        raise ValueError("--stream requires a virtual geometry, partition or texture attachment")
    if selected is None:
        if args.game:
            selected = [] if "model" in project else ["gameplay"]
        elif "level" in project or "model" in project:
            # The unrestricted custom-player preset retains the high-end effects,
            # without embedding the four example worlds and their wildlife.
            selected = [k for k in FEATURES["showcase"] if k not in {"worlds", "wildlife", "models"}]
            if "level" in project:
                selected.append("flora")
        else:
            selected = ["showcase"]
    requested = set(selected)
    path = project.get("level") or project.get("model")
    headless = (args.sdk_only and not path and not args.texture and bool(requested)
                and requested <= {"physics", "physics_api", "scene", "audio", "constraints", "navigation", "multiplayer", "jobs"} and requested != {"scene"})
    if headless and args.materials:
        raise ValueError("Materials need a graphical build")
    if headless and args.native:
        raise ValueError("This SDK is headless. Build the graphical --native player in a separate invocation.")
    required = set() if headless else {"renderer"}
    if args.texture:
        args.texture_info = paged.scan_texture(args.texture)
        required.add("material_tiles" if args.texture_info.get("materials") else "texture_stream")
    from_partition = set()
    if args.sdk and {"physics", "constraints"} & requested:
        required.add("physics_api")
    if path:
        if not path.is_file() or not (0 < path.stat().st_size <= 64 * 1024 * 1024):
            raise ValueError(f"Expected a nonempty file of at most 64 MiB at {path}")
        if "level" in project:
            shared = {}
            if args.partition:
                materials = args.texture_info.get("materials", 1) if args.texture else (
                    64 if "material_tiles" in requested else 1)
                args.partition_info, shared = paged.scan_partition(args.partition, materials)
                from_partition.add("partition")
                mask = args.partition_info["primitive_mask"]
                if mask & ((1 << 5) | (1 << 6) | (1 << 7)):
                    from_partition.add("scans")
                if mask & ((1 << 8) | (1 << 18) | (1 << 19)):
                    from_partition.add("flora")
            required |= level_requires(path, args.geometry, shared, usage)
            from_partition -= required
            required |= from_partition
            if args.geometry:
                required.add("virtual_geometry")
        else:
            required.add("models")
    if args.materials:
        from tools.materials import load
        args.graph = load(args.materials, select=usage.select if usage else None)
    if args.graph and "material_layers" in args.graph.flags:
        required.add("material_layers")
    enabled = resolve(requested | required)
    if usage:
        args.variants = usage.finish(enabled)
        # Keep a feature required transitively by another module.
        if "textures" in enabled and not args.variants["texture_layers"]:
            if "textures" in resolve((requested - {"textures"}) | required):
                args.variants["texture_layers"] = list(range(7))
            else:
                enabled.remove("textures")
        args.variants["stripped_modules"] = sorted(requested - enabled)
    reasons = explain(requested & enabled, required, project, enabled, from_partition)
    forbidden = set(excluded) & enabled
    if forbidden:
        detail = ", ".join(" -> ".join(reasons[name]) for name in sorted(forbidden))
        raise ValueError(f"Excluded module required by this configuration ({detail})")
    catalog = "worlds" in enabled and not path and not args.texture
    project["title"] = args.title or project.get("title") or (
        "Sunken Relay" if catalog else path.stem if path else "Schwartz")
    project["objective"] = args.objective or project.get("objective") or (
        "Collect three power cells and reach the gate." if catalog else "Explore the world.")
    return project, requested, required, enabled, catalog, reasons


def inline_json(value):
    # A title may itself contain a script end tag or a template token.
    return json.dumps(value, separators=(",", ":")).replace("<", "\\u003c")


def encode(path, compact=False):
    data = path.read_bytes()
    if compact:
        data = gzip.compress(data, compresslevel=9, mtime=0)
    return base64.b64encode(data).decode("ascii")


def specialize(path, flags):
    """Remove unused JS methods, UI controls and host bindings before packaging."""
    result = []
    stack = []
    active = True
    for line in path.read_text().splitlines():
        directive = re.fullmatch(r"\s*(?://|<!--) @(if [a-z_]+|else|end)(?: -->)?\s*", line)
        if not directive:
            if active:
                result.append(line)
            continue
        token = directive[1]
        if token.startswith("if "):
            stack.append(active)
            active = active and token[3:] in flags
        elif token == "else":
            active = stack[-1] and not active
        else:
            active = stack.pop()
    if stack:
        raise ValueError(f"Unclosed feature condition in {path}")
    return "\n".join(result) + "\n"


def expand(text, values):
    return re.sub(r"@@([A-Za-z_]+)@@", lambda m: values[m[1]], text)


def asset_files(enabled, layers=range(7)):
    assets = {}
    if "textures" in enabled:
        for slot, i in enumerate(layers):
            for prefix in ("a", "n"):
                assets[prefix + str(slot)] = ROOT / f"assets/{prefix}{i}.webp"
    if "skies" in enabled:
        for i in range(2):
            assets[f"sky{i}"] = ROOT / f"assets/sky{i}.webp"
    return assets


def build(args, modules, project, native=False):
    profile = "small" if args.small else "release"
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(Path(env.get("CARGO_TARGET_DIR", ROOT / "target")).resolve())
    target = Path(env["CARGO_TARGET_DIR"])
    command = ["cargo", "build", "--no-default-features", "--profile", profile]
    selected = modules.copy()
    graph = getattr(args, "graph", None)
    graph_key = [graph.report["sha256"]] if graph else []
    env.pop("SCHWARTZ_MATERIAL_GRAPH", None)
    env.pop("SCHWARTZ_TEXTURE_LAYERS", None)
    if getattr(args, "variants", None):
        layers = args.variants["texture_layers"]
        if 0 < len(layers) < 7:
            layout = "".join(map(str, layers))
            env["SCHWARTZ_TEXTURE_LAYERS"] = layout
            graph_key.append("layers=" + layout)
    for key in ("LEVEL", "MODEL", "OBJECTIVE", "TITLE", "GEOMETRY", "PARTITION", "TEXTURE"):
        env.pop("SCHWARTZ_" + key, None)
    if native:
        selected.add("desktop")
        if args.texture:
            env["SCHWARTZ_TEXTURE"] = ("file:" + args.texture_info["filename"] if args.stream
                                       else "embed:" + str(args.texture.resolve()))
        if args.partition:
            env["SCHWARTZ_PARTITION"] = ("file:" + args.partition_info["filename"] if args.stream
                                         else "embed:" + str(args.partition.resolve()))
        if args.geometry:
            env["SCHWARTZ_GEOMETRY"] = ",".join(map(str, args.geometry))
            for rec in args.geometry_info:
                slot = rec["slot"]
                env["SCHWARTZ_MESH_" + str(slot)] = ("file:" + rec["filename"] if args.stream
                    else "embed:" + str(args.geometry[slot].resolve()))
        for key in ("level", "model", "objective", "title"):
            if key in project:
                value = project[key]
                env["SCHWARTZ_" + key.upper()] = str(value.resolve() if isinstance(value, Path) else value)
        command += ["--bin", "schwartz-player"]
        if args.native_target:
            command += ["--target", args.native_target]
    else:
        command[1] = "rustc"
        command += ["--lib", "--target", TARGET, "--crate-type", "cdylib"]
        key = "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS"
        key = next((name for name in ("CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS") if name in env), key)
        sep = "\x1f" if key == "CARGO_ENCODED_RUSTFLAGS" else " "
        flag = "-Ctarget-feature=" + ("-" if args.scalar else "+") + "simd128"
        env[key] = sep.join(filter(None, [env.get(key, ""), flag]))
        fingerprint = "\n".join([str(ROOT), profile, key, env[key], build_signature(), *graph_key, *sorted(resolve(selected))])
        cache = target / "web-builds" / (hashlib.sha256(fingerprint.encode()).hexdigest() + ".wasm")
        if args.skip_build:
            if not cache.is_file():
                raise ValueError("No previous Wasm build for these exact modules and flags. Remove --skip-build.")
            return cache
    # Cargo names a final binary after its target. Parallel packagers for
    # different games must never read the other game's file after Cargo exits.
    # Separate product directories also let a game switch feature sets without
    # rebuilding the previous configuration on every switch.
    domain = [str(ROOT), "native" if native else "web", *graph_key, *sorted(selected)]
    if native:
        domain.append(args.native_target or env.get("CARGO_BUILD_TARGET", ""))
        domain += [env.get("SCHWARTZ_" + k, "") for k in ("TITLE", "OBJECTIVE", "LEVEL", "MODEL")]
        domain += [env["SCHWARTZ_MESH_" + str(k)] for k in args.geometry]
        if args.partition:
            domain.append(env["SCHWARTZ_PARTITION"])
        if args.texture:
            domain.append(env["SCHWARTZ_TEXTURE"])
    else:
        domain += [key, env[key]]
    product = hashlib.sha256(json.dumps(domain).encode()).hexdigest()[:24]
    env["CARGO_TARGET_DIR"] = str(target / "products" / product)
    if graph:
        env["SCHWARTZ_MATERIAL_GRAPH"] = str(graph.stage(target))
    command += ["--features", ",".join(sorted(selected)), "--message-format=json-render-diagnostics"]
    # Cargo can move products under a target triple. Use this invocation's
    # actual artifact even when the checkout has older builds on disk.
    result = subprocess.run(command, cwd=ROOT, env=env, check=True, stdout=subprocess.PIPE, text=True)
    artifact = None
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item["reason"] != "compiler-artifact":
            continue
        if native and item["target"]["name"] == "schwartz-player":
            artifact = Path(item["executable"])
        elif not native and item["target"]["name"] == "schwartz":
            artifact = next((Path(p) for p in item["filenames"] if p.endswith(".wasm")), None)
    if artifact is None or not artifact.is_file():
        raise ValueError("Cargo produced no matching Schwartz artifact")
    if native:
        args.native.parent.mkdir(parents=True, exist_ok=True)
        if args.native.resolve() != artifact:
            shutil.copy2(artifact, args.native)
        return args.native
    cache.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(artifact, cache)
    return cache


def write(path, data, quiet=False):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(data, encoding="utf-8", newline="\n")
    if not quiet:
        print(f"{path}  {path.stat().st_size:,} bytes")
    return path.stat().st_size


def package(args, project, enabled, catalog, assets, wasm, report):
    flags = enabled.copy()
    if {"profiling", "material_tiles"} & enabled:
        flags.add("optional_gpu_features")
    if catalog:
        flags.add("catalog")
    if {"radiance", "upscale", "shadow_pages", "rect_lights", "reflection_maps"} & enabled:
        flags.add("advanced")
    if {"radiance", "texture_stream", "reflection_maps"} & enabled:
        flags.add("rgba_upload")
    if {"reflection_maps", "surface_cache"} & enabled:
        flags.add("texture_limit")
    if args.compact:
        flags.add("compact")
    if assets:
        flags.add("webp")
    if assets or "flora" in flags or "surfaces" in flags:
        flags.add("array")
    contents = {key: encode(value) for key, value in assets.items()}
    encoded_wasm = encode(wasm, args.compact)
    report["compact"] = args.compact
    report["embedded_wasm_bytes"] = len(base64.b64decode(encoded_wasm))
    project_json = None
    if not catalog:
        project_json = {"title": project["title"], "objective": project["objective"]}
        if "level" in project or "model" in project:
            project_json["data"] = encode(project.get("level") or project.get("model"), args.compact)
            project_json["model"] = "model" in project
    if args.geometry:
        project_json["geometry"] = [
            {"slot":item["slot"], "url":item["filename"]} if args.stream else
            {"slot":item["slot"], "data":encode(args.geometry[item["slot"]])}
            for item in args.geometry_info]
    if args.partition:
        project_json["partition"] = ({"url": args.partition_info["filename"]} if args.stream
                                     else {"data": encode(args.partition)})
    if args.texture:
        project_json["texture"] = ({"url": args.texture_info["filename"]} if args.stream
                                   else {"data": encode(args.texture)})
    # Surface irradiance and optical layers share the optional fourth MRT.
    if enabled & {"surfaces", "material_layers"}:
        flags.add("layer_target")
    scripts = ["bytes.js"]
    if "webgpu" in enabled and not report["webgpu_unsupported"]:
        flags.add("wgsl")
        graph = getattr(args, "graph", None)
        if graph:
            flags.update(graph.flags)
        if enabled & {"surface_cache", "horizon_ao"}:
            flags.add("color_byte")
        if enabled & {"surfaces", "texture_stream", "stellar", "flora", "terrain", "material_layers"}:
            flags.add("mesh_uv")
        if enabled & {"surfaces", "flora"}:
            flags.add("cutout")
        if enabled & {"stellar", "coatings"}:
            flags.add("mesh_local")
        if enabled & {"particles", "surfaces", "stellar", "volumetrics", "water", "coatings", "finishes",
                      "flora", "worlds", "terrain", "textures"}:
            flags.add("value_noise")
        if enabled & {"surfaces", "textures", "stellar", "coatings", "finishes", "flora", "material_layers", "material_tiles"}:
            flags.add("mesh_dx")
        if "surfaces" in flags:
            scripts.append("gpu-surfaces.js")
        if enabled & {"indirect", "reflections"}:
            flags.add("screen_materials")
        if enabled & {"indirect", "reflections", "water", "volumetrics", "contact_shadows"}:
            flags.add("screen_effects")
        if "skies" in flags and enabled & {"reflections", "water"}:
            flags.add("resolve_sky")
        # A pure reflection resolve gathers unfiltered texels. WebGPU's
        # inferred bind group layout excludes samplers unused by its entry.
        if "screen_effects" not in flags or enabled & {"water", "indirect", "volumetrics"} or \
                {"reflections", "reflection_maps"} <= enabled:
            flags.add("resolve_filter")
        if "gpu_geometry" in flags:
            scripts.append("gpu-geometry.js")
        if "geometry_feedback" in flags:
            scripts.append("geometry-feedback.js")
        if "geometry_traversal" in flags:
            scripts.append("geometry-traversal.js")
        if "visibility_buffer" in flags:
            scripts.append("visibility-buffer.js")
        if "visibility_batching" in flags:
            scripts.append("visibility-batching.js")
        # Imported cutouts require material-dependent sample coverage.
        if "microtriangles" in flags and "cutout" not in flags:
            flags.add("micro_raster")
            scripts.append("microtriangles.js")
        if "shadow_feedback" in flags:
            scripts.append("shadow-feedback.js")
        if "hierarchical_reflections" in flags:
            scripts.append("reflection-depth.js")
        if "render_graph" in flags:
            scripts.append("render-graph.js")
        if "tiled_lights" in flags:
            scripts.append("tiled-lights.js")
        if "triangle_trace" in flags:
            scripts.append("ray-mesh.js")
        scripts.extend(["pipelines.js", "webgpu.js"])
    if {"virtual_geometry", "partition", "texture_stream", "jobs"} & enabled:
        scripts.append("pages.js")
    if "jobs" in enabled:
        scripts.append("jobs.js")
    if "delivery" in enabled:
        scripts.append("delivery.js")
    if "virtual_geometry" in enabled:
        scripts.append("geometry.js")
    if "partition" in enabled:
        scripts.append("partition.js")
    if "texture_stream" in enabled:
        scripts.append("texture_stream.js")
    if "renderer" in enabled:
        scripts += ["device.js", "engine.js"]
        if "stream_budget" in enabled:
            scripts.append("stream_budget.js")
        if "chaos" in enabled:
            scripts.append("chaos.js")
        if "chaos_vehicles" in enabled:
            scripts.append("chaos_vehicle.js")
        if "chaos_channels" in enabled:
            scripts.append("chaos_channels.js")
        if "buoyancy" in enabled:
            scripts.append("boat.js")
        if "surfaces" in enabled:
            scripts.append("surfaces.js")
        if "city_stream" in enabled:
            scripts.append("city.js")
    if "audio" in enabled:
        scripts.append("mixer.js")
        if "renderer" in enabled:
            scripts.append("audio.js")
    if "profiling" in enabled:
        if "wgsl" in flags:
            scripts.append("gpu-timers.js")
        scripts.append("profile.js")
    runtime = "\n".join(specialize(WEB / name, flags) for name in scripts)
    if "webgpu" in enabled:
        unsupported = inline_json(report["webgpu_unsupported"])
        if "wgsl" in flags:
            names = ["frame", "geometry", "lighting", "compose", "present"]
            if "gpu_geometry" in flags:
                names.append("geometry-jobs")
            if "hierarchical_reflections" in flags:
                names.append("reflection_depth")
            if "taa" in flags:
                names.append("temporal")
            if "exposure" in flags:
                names.append("meter")
            if "array" in flags:
                names.append("mipmap")
            if "surfaces" in flags:
                names.append("surface_mips")
            code = {name: specialize(WEB / "gpu" / (name + ".wgsl"), flags) for name in names}
            if getattr(args, "variants", None):
                from tools.variants import specialize_layers
                code["geometry"] = specialize_layers(code["geometry"], args.variants["texture_layers"])
            if graph:
                marker = "    // @material_styles"
                if code["geometry"].count(marker) != 1:
                    raise ValueError("Expected one material style marker in geometry.wgsl")
                code["geometry"] = code["geometry"].replace(marker, graph.wgsl)
            if "tiled_lights" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "tiled_lights.wgsl", flags)
            if "geometry_traversal" in flags:
                code["geometry-jobs"] += specialize(WEB / "gpu" / "geometry-traversal.wgsl", flags)
            for effect, source in (("cinematic", "cinematic.wgsl"), ("exposure", "grade.wgsl")):
                if effect in flags:
                    code["present"] += specialize(WEB / "gpu" / source, flags)
            if "worlds" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "aurora.wgsl", flags)
            if {"terrain", "textures"} <= flags:
                code["geometry"] += specialize(WEB / "gpu" / "terrain.wgsl", flags)
            if "flora" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "flora.wgsl", flags)
            if "cutout" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "cutout.wgsl", flags)
            if "surfaces" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "surfaces.wgsl", flags)
                code["lighting"] += specialize(WEB / "gpu" / "surface_light.wgsl", flags)
            if "landscapes" in flags:
                land = specialize(WEB / "gpu" / "landscapes.wgsl", flags)
                code["geometry"] += land
                code["lighting"] += land
            if "material_layers" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "layer_geometry.wgsl", flags)
                code["lighting"] += specialize(WEB / "gpu" / "layer_light.wgsl", flags)
            if flags & {"finishes", "coatings"}:
                code["geometry"] += specialize(WEB / "gpu" / "surface_detail.wgsl", flags)
            if "contact_shadows" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "contact.wgsl", flags)
            if "stellar" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "solar_cells.wgsl", flags)
                code["lighting"] += specialize(WEB / "gpu" / "stellar.wgsl", flags)
            if "satellite" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "satellite.wgsl", flags)
            if "texture_stream" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "texture_stream.wgsl", flags)
            if "visibility_buffer" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "visibility-buffer.wgsl", flags)
            if "visibility_batching" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "visibility-batching.wgsl", flags)
            if "micro_raster" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "microtriangles.wgsl", flags)
            if "probes" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "probe_scene.wgsl", flags)
                code["lighting"] += specialize(WEB / "gpu" / "probe.wgsl", flags)
            if "rect_lights" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "rect_depth.wgsl", flags)
                code["lighting"] += specialize(WEB / "gpu" / "rect_lights.wgsl", flags)
            if "reflection_maps" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "captures.wgsl", flags)
            if "radiance" in flags:
                code["lighting"] = specialize(WEB / "gpu" / "radiance.wgsl", flags) + code["lighting"]
            if "particles" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "particles.wgsl", flags)
            if "weather" in flags:
                ripples = specialize(WEB / "gpu" / "ripples.wgsl", flags)
                code["lighting"] += ripples + specialize(WEB / "gpu" / "weather.wgsl", flags)
                if "storm_sky" in flags:
                    code["lighting"] += specialize(WEB / "gpu" / "storm_sky.wgsl", flags)
                if "surfaces" in flags:
                    code["geometry"] += ripples
            if "transmission" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "glass.wgsl", flags)
            if "shadow_pages" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "shadow_pages.wgsl", flags)
            if "shadow_feedback" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "shadow_feedback.wgsl", flags)
            if "water" in flags:
                code["geometry"] += specialize(WEB / "gpu" / "water_mesh.wgsl", flags)
            if "hierarchical_reflections" in flags:
                code["lighting"] += specialize(WEB / "gpu" / "reflection_trace.wgsl", flags)
            if "screen_effects" in flags:
                for effect in ("horizon_ao", "indirect", "reflections", "water", "ocean", "swell", "volumetrics", "screen_light"):
                    if effect == "screen_light" or effect in flags:
                        code["lighting"] += specialize(WEB / "gpu" / (effect + ".wgsl"), flags)
                code["lighting"] += code.pop("compose")
            if "surface_cache" in flags:
                # All five passes share frame constants, the lighting helpers
                # and the same scene-space card images.
                passes = ["card_grid", "card_trace", "card_light", "screen_probe",
                          "probe_filter", "card_view"]
                if "reflections" in flags:
                    passes.append("world_gloss")
                if "card_occluders" in flags:
                    passes.append("card_occluders")
                if "card_guides" in flags:
                    passes.append("card_guides")
                if "adaptive_probes" in flags:
                    passes.append("adaptive_probes")
                if "radiosity" in flags:
                    passes.append("radiosity")
                if "transport_links" in flags:
                    passes.append("transport_links")
                for name in passes:
                    code["lighting"] += specialize(WEB / "gpu" / (name + ".wgsl"), flags)
            if "triangle_trace" in flags:
                mesh = specialize(WEB / "gpu" / "ray_mesh.wgsl", flags)
                query = specialize(WEB / "gpu" / "ray_query.wgsl", flags)
                if "surface_cache" in flags:
                    runtime = "WGSL.lighting+=TRACE_MESH;\n" + runtime
                runtime = f"const TRACE_MESH={inline_json(mesh)},TRACE_QUERY={inline_json(query)};\n" + runtime
            runtime = f"const WGSL={inline_json(code)};\n" + runtime
        runtime = f"const GPU_FALLBACK={unsupported};\n" + runtime
    if "profiling" in enabled:
        limits = inline_json(budgets.runtime(args.budget))
        runtime = f"const SCHWARTZ_BUDGET=Object.freeze({limits});\n" + runtime
    report["host_js_bytes"] = len(runtime.encode())
    if args.sdk:
        audio_type = "Sound" if "renderer" in enabled else "Mixer"
        exports = [symbol for key, symbol in (("renderer", "Schwartz"), ("audio", audio_type),
                   ("physics_api", "PhysicsWorld"), ("navigation", "Navigation"),
                   ("multiplayer", "MatchServer"), ("multiplayer", "MatchClient"),
                   ("jobs", "PageSource"), ("jobs", "PageJobs")) if key in enabled]
        module = runtime
        for feature, source in (("physics_api", "physics.js"), ("navigation", "navigation.js"),
                                ("multiplayer", "multiplayer.js")):
            if feature in enabled:
                module += specialize(WEB / source, flags)
        if getattr(args, "renderer_guard", False):
            if "renderer" not in enabled:
                raise ValueError("--renderer-guard needs a rendering SDK")
            module += "\n" + (WEB / "recovery.mjs").read_text() + """
export function createGuardedEngine(canvas, options) {
    return guardRenderer({modules, createEngine}, canvas, options);
}
"""
        report["sdk_host_js_bytes"] = len(module.encode())
        if args.sdk_only:
            report["host_js_bytes"] = report["sdk_host_js_bytes"]
        embedded = {"wasm": encoded_wasm, "textures": contents}
        if project_json and ("data" in project_json or "texture" in project_json):
            embedded["project"] = project_json
        data = inline_json(embedded)
        module += "\nconst payload=" + data + ";\nexport {" + ", ".join(exports) + "};\n"
        module += "export const modules=Object.freeze(" + inline_json(sorted(enabled)) + ");\n"
        if "renderer" in enabled:
            options = ", options" if "webgpu" in enabled else ""
            module += f"export async function createEngine(canvas, preset=0{options}) {{\n"
            module += f"    const engine = new Schwartz(canvas{options});" + """
    try {
        await engine.init(preset, payload, payload.project);
        engine.resize();
        return engine;
    } catch (error) {
        engine.dispose();
        throw error;
    }
}
"""
        if args.stream and args.geometry:
            module += "\nfor(const item of payload.project.geometry) item.url=new URL(item.url,import.meta.url).href;\n"
        if args.stream and args.partition:
            module += "\npayload.project.partition.url=new URL(payload.project.partition.url,import.meta.url).href;\n"
        if args.stream and args.texture:
            module += "\npayload.project.texture.url=new URL(payload.project.texture.url,import.meta.url).href;\n"
        report["sdk_bytes"] = write(args.sdk, module)
    if args.sdk_only:
        return
    values = {"PROJECT": inline_json(project_json), "WASM": encoded_wasm, "ASSETS": inline_json(contents),
              "TITLE": html.escape(project["title"]), "OBJECTIVE": html.escape(project["objective"])}
    if "gameplay" in flags:
        page = "index.html"
        scripts = ["input.js", "panels.js", "main.js"]
        fonts = {f: encode(WEB / f"{f}.woff2") for f in ("inter", "plex")}
        values["CSS"] = expand((WEB / "player.css").read_text(), fonts)
        values["LICENSES"] = "\n".join((WEB / f"{font}-license.txt").read_text() for font in fonts)
        if catalog:
            for name in ("relay", "canyon", "range", "aurora"):
                values[name] = encode(WEB / f"{name}.webp")
    else:
        page = "viewer.html"
        scripts = ["viewer.js"]
    values["CODE"] = runtime + "\n".join(specialize(WEB / name, flags) for name in scripts)
    out = expand(specialize(WEB / page, flags), values)
    report["html_bytes"] = write(args.out, out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, help="Game manifest in TOML format")
    parser.add_argument("--modules", help="Comma-separated Cargo modules, e.g. gameplay,shadows,bloom")
    parser.add_argument("--out", type=Path, default=ROOT / "dist/Schwartz Engine.html")
    parser.add_argument("--native", type=Path, help="Build and bundle a native player at this path too")
    parser.add_argument("--native-target", metavar="TRIPLE",
                        help="Override the native Cargo target, for example x86_64-pc-windows-gnu")
    parser.add_argument("--native-only", action="store_true", help="Skip Wasm and browser packaging")
    parser.add_argument("--sdk", type=Path, help="Emit a self-contained JavaScript module for integration")
    parser.add_argument("--sdk-only", action="store_true", help="Skip the standalone HTML game")
    parser.add_argument("--renderer-guard", action="store_true",
                        help="Include opt-in bounded renderer recovery in the browser SDK")
    parser.add_argument("--report", type=Path, help="Write the resolved configuration and file sizes as JSON")
    planning = parser.add_mutually_exclusive_group()
    planning.add_argument("--plan", action="store_true", help="Show the module plan as JSON without compiling")
    planning.add_argument("--explain", action="store_true", help="Trace each module to its source without compiling")
    parser.add_argument("--skip-build", action="store_true", help="Reuse the last matching Wasm for JS-only edits")
    parser.add_argument("--small", action="store_true", help="Optimize for file size instead of speed")
    parser.add_argument("--compact", action="store_true", help="Gzip embedded Wasm and level data with native browser decompression")
    parser.add_argument("--scalar", action="store_true", help="Disable Wasm SIMD")
    custom = parser.add_mutually_exclusive_group()
    custom.add_argument("--model", type=Path, help="Bundle a static .glb or .obj model")
    custom.add_argument("--level", type=Path, help="Bundle a .scw level")
    parser.add_argument("--fixed-level", action="store_true",
                        help="Strip unused graph styles and texture layers for one fixed SCWORLD scene")
    parser.add_argument("--materials", type=Path, action="append", metavar="FILE",
                        help="Compile a JSON material graph for mesh styles 16 through 31")
    parser.add_argument("--virtual", action="append", default=[], metavar="N=FILE", help="Attach a .scmesh to custom mesh slot N")
    parser.add_argument("--partition", type=Path, help="Attach a static .scpart world to a .scw level")
    parser.add_argument("--texture", type=Path, action="append", metavar="FILE",
                        help="Mount a tiled .sctex image for material texture -6")
    parser.add_argument("--stream", action="store_true", help="Write mesh, world and texture packs separately for HTTP ranges or native file reads")
    parser.add_argument("--title")
    parser.add_argument("--objective")
    args = parser.parse_args()
    if args.materials and len(args.materials) > 1:
        parser.error("Specify a single material graph")
    args.materials = args.materials[0] if args.materials else None
    if args.texture and len(args.texture) > 1:
        parser.error("Specify a single texture file")
    args.texture = args.texture[0] if args.texture else None
    if args.native_target is not None:
        if not args.native:
            parser.error("--native-target needs --native")
        if not re.fullmatch(r"[a-z0-9_]+-(?:[a-z0-9_.]+-)+[a-z0-9_.]+", args.native_target):
            parser.error("--native-target expects a Rust target triple")
    if args.native_only and (not args.native or args.sdk):
        parser.error("--native-only needs --native and cannot emit an SDK")
    if args.sdk_only and not args.sdk:
        parser.error("--sdk-only needs --sdk")
    if args.renderer_guard and not args.sdk:
        parser.error("--renderer-guard needs --sdk")
    try:
        project, requested, required, enabled, catalog, reasons = configuration(args)
        args.budget = project.pop("_budget", {})
        validate_destinations(args, project)
        roots = (requested | required) & enabled
        assets = asset_files(enabled, args.variants["texture_layers"] if args.variants else range(7))
        report = {"requested": sorted(requested), "required": sorted(required),
                  "modules": sorted(enabled), "webp_layers": len(assets),
                  "webp_bytes": sum(p.stat().st_size for p in assets.values()), "catalog": catalog}
        report["dependency_paths"] = reasons
        if args.variants:
            report["fixed_level"] = args.variants
        if args.graph:
            report["materials"] = args.graph.report
        if "webgpu" in enabled:
            report["webgpu_unsupported"] = sorted(enabled - WEBGPU_MODULES)
            if not args.plan and not args.native_only and report["webgpu_unsupported"]:
                print("WebGL 2 required for " + ", ".join(report["webgpu_unsupported"]))
        args.geometry_info = [paged.scan(i, p) for i, p in args.geometry.items()]
        if args.geometry:
            report["geometry"] = args.geometry_info
        if args.partition:
            report["partition"] = args.partition_info
        if args.texture:
            report["texture"] = args.texture_info
        if args.geometry or args.partition or args.texture:
            report["external"] = args.stream
        if args.native:
            report["native_modules"] = sorted(enabled | {"desktop"})
            report["native_target"] = args.native_target or os.environ.get("CARGO_BUILD_TARGET", "default")
        if args.budget and (args.plan or args.explain):
            report["budget"] = budgets.evaluate(args.budget, report)
        if args.explain:
            for name in sorted(reasons):
                print(f"{name:16} {' -> '.join(reasons[name])}")
            if args.graph:
                m = args.graph.report
                print(f"Material styles  {m['styles']}, {m['used']} of {m['nodes']} named nodes")
            print(f"WebP layers      {report['webp_layers']} ({report['webp_bytes']:,} bytes)")
            if args.native:
                print(f"desktop          Native player ({report['native_target']}) -> desktop")
        elif args.plan:
            print(json.dumps(report, indent=2))
        else:
            if args.stream:
                outputs = [p for p in (args.native,args.sdk) if p]
                if not args.native_only and not args.sdk_only:
                    outputs.append(args.out)
                attachments = dict(args.geometry)
                records = list(args.geometry_info)
                if args.partition:
                    attachments[None] = args.partition
                    records.append(args.partition_info)
                if args.texture:
                    attachments["texture"] = args.texture
                    records.append(args.texture_info)
                paged.stage(attachments, records, outputs, args.report)
            print("Modules  " + ", ".join(sorted(enabled)), flush=True)
            if not args.native_only:
                wasm = build(args, roots, project)
                report["wasm_bytes"] = wasm.stat().st_size
                print(f"WebAssembly  {report['wasm_bytes']:,} bytes")
                package(args, project, enabled, catalog, assets, wasm, report)
            if args.native:
                path = build(args, roots, project, native=True)
                report["native_bytes"] = path.stat().st_size
                print(f"{path}  {report['native_bytes']:,} bytes")
        if args.budget:
            report["budget"] = budgets.evaluate(args.budget, report)
        if args.report:
            write(args.report, json.dumps(report, indent=2) + "\n", quiet=args.plan or args.explain)
        budgets.enforce(report)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
