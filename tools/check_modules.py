#!/usr/bin/env python3
"""Verify Schwartz package selection, shipping bytes and Wasm startup without a browser."""
import argparse
import json
import os
from pathlib import Path
import shlex
import struct
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
FEATURES = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["features"]
WEB = set(FEATURES) - {"default", "desktop", "mesh_replay", "lifecycle"}
BASE = {"renderer", "geometry", "scene", "culling"}
BUILD = [sys.executable, "build.py"]


def run(*command, reject=None):
    command = [str(x) for x in command]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if reject is not None:
        if result.returncode == 2 and reject in result.stderr and "Traceback" not in result.stderr:
            return
        why = f"expected argument error containing {reject!r}"
    elif result.returncode:
        why = f"exit status {result.returncode}"
    else:
        return result.stdout
    raise RuntimeError(f"{shlex.join(command)} ({why})\n{result.stdout}{result.stderr}")


def equal(actual, expected, label):
    if actual != expected:
        raise RuntimeError(f"{label} expected {expected!r}, got {actual!r}")


def plan(args, requested, required=(), *, renderer=True):
    report = json.loads(run(*BUILD, "--plan", *args))
    roots = set(required)
    if renderer:
        roots.add("renderer")
    enabled = roots | set(requested)
    # Compute the fixed point independently of build.py. Keep the two lean
    # configurations pinned below so a Cargo graph regression also fails.
    while extra := {dep for name in enabled for dep in FEATURES[name]} - enabled:
        enabled |= extra
    layers = 14 * ("textures" in enabled) + 2 * ("skies" in enabled)
    expected = {
        "requested": sorted(requested), "required": sorted(roots), "modules": sorted(enabled),
        "webp_layers": layers, "catalog": "worlds" in enabled and roots.isdisjoint({"levels", "models"}),
    }
    if "--native" in args:
        expected["native_modules"] = sorted(enabled | {"desktop"})
    for key, value in expected.items():
        equal(report[key], value, f"{args} {key}")
    return report


def fixtures(path):
    # SCWORLD v1, a stage with one box. Extra actor kinds exercise inference.
    def level(terrain, *kinds):
        data = bytearray(204 + 128 * len(kinds))
        struct.pack_into("<8sIIIf", data, 0, b"SCWORLD\x01", len(kinds), 0, 0, terrain)
        struct.pack_into("<3f", data, 20 + 24 * 4, 16, 5, 6)
        struct.pack_into("<6f", data, 180, 0, 2, 7, 0, -0.15, 60)
        for i, kind in enumerate(kinds):
            struct.pack_into("<2f", data, 204 + 128 * i, i + 1, kind)
            struct.pack_into("<6f", data, 204 + 128 * i + 36, 1, 1, 1, 1, 1, 1)
        return data

    (path / "box.scw").write_bytes(level(2, 0))
    (path / "hill.scw").write_bytes(level(1, 5, 8))
    (path / "broken.scw").write_bytes(level(2, 0)[:-1])
    (path / "game.toml").write_text('[game]\nlevel="box.scw"\n')
    (path / "triangle.obj").write_text("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")


def check_plans(path):
    equal(FEATURES["default"], [], "Core library features")
    for name in sorted(WEB):
        plan(["--modules", name], {name})
    # Optional runtime paths must not silently raise the cost of the old preset.
    expected = BASE | set(("animation audio bloom flora gameplay indirect levels models "
                           "particles physics reflections scans shadows showcase skies "
                           "taa terrain textures volumetrics water wildlife worlds").split())
    equal(plan([], {"showcase"})["modules"], sorted(expected), "Showcase")
    for feature, dependencies in {"virtual_geometry": {"clusters"}, "radiance": set(),
                                  "delivery": {"jobs"}, "stream_budget": set(),
                                  "material_tiles": {"texture_stream"},
                                  "geometry_views": {"virtual_geometry", "clusters"},
                                  "reflection_maps": {"reflections"}, "transmission": set(), "exposure": set(),
                                  "surface_cache": {"radiance", "indirect"},
                                  "card_occluders": {"surface_cache", "radiance", "indirect"},
                                  "card_guides": {"surface_cache", "radiance", "indirect"},
                                  "layered_cards": {"surface_cache", "radiance", "indirect"},
                                  "adaptive_probes": {"surface_cache", "radiance", "indirect"},
                                  "radiosity": {"surface_cache", "radiance", "indirect"},
                                  "transport_links": {"webgpu", "radiosity", "surface_cache", "radiance", "indirect"},
                                  "canopy": {"landscapes", "surfaces"}, "aerial": {"volumetrics"},
                                  "stellar": set(), "satellite": {"stellar"}, "swell": {"ocean", "water"},
                                  "buoyancy": {"swell", "ocean", "water"},
                                  "shadow_pages": {"shadows"}, "upscale": {"taa"}, "supersample": {"upscale", "taa"},
                                  "shadow_feedback": {"webgpu", "shadows", "shadow_pages"},
                                  "stable_sun": {"shadows", "shadow_pages"},
                                  "hierarchical_reflections": {"webgpu", "reflections"},
                                  "render_graph": {"webgpu"},
                                  "tiled_lights": {"webgpu", "spotlights"},
                                  "local_shadows": {"rect_lights", "spotlights", "shadows"},
                                  "horizon_ao": {"indirect"},
                                  "occlusion": set(), "cinematic": {"upscale", "taa", "bloom"},
                                  "visibility_buffer": {"gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "geometry_feedback": {"gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "geometry_residency": {"gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "geometry_traversal": {"geometry_feedback", "gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "visibility_batching": {"visibility_buffer", "gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "microtriangles": {"visibility_buffer", "gpu_geometry", "webgpu", "virtual_geometry", "clusters"},
                                  "gpu_geometry": {"webgpu", "virtual_geometry", "clusters"}}.items():
        equal(plan(["--modules", feature], {feature})["modules"],
              sorted(BASE | {feature} | dependencies), f"Focused {feature}")
    equal(plan(["--modules", "webgpu"], {"webgpu"})["webgpu_unsupported"], [], "WebGPU renderer")
    equal(plan(["--modules", ",".join(sorted(WEB))], WEB)["webgpu_unsupported"], [], "WebGPU full catalog")
    shared = {"microtriangles", "upscale", "shadow_pages", "radiance", "texture_stream", "indirect", "reflections"}
    equal(plan(["--modules", ",".join(sorted(shared))], shared)["webgpu_unsupported"], [], "WebGPU passes")
    cache = {"webgpu", "surface_cache"}
    equal(plan(["--modules", "webgpu,surface_cache"], cache)["webgpu_unsupported"], [], "WebGPU surface cache")
    equal(plan(["--modules", "webgpu,water"], {"webgpu", "water"})["webgpu_unsupported"],
          [], "WebGPU planar water pass")
    equal(plan(["--modules", "webgpu,reflection_maps"], {"webgpu", "reflection_maps"})["webgpu_unsupported"],
          [], "WebGPU reflection maps")
    equal(plan(["--modules", "webgpu,rect_lights"], {"webgpu", "rect_lights"})["webgpu_unsupported"],
          [], "WebGPU rectangular lights")
    equal(plan(["--modules", "webgpu,probes"], {"webgpu", "probes"})["webgpu_unsupported"],
          [], "WebGPU moving reflections")
    equal(plan(["--modules", "webgpu,canopy,aerial"], {"webgpu", "canopy", "aerial"})["webgpu_unsupported"],
          [], "WebGPU aerial and canopy")
    materials = {"webgpu", "stellar", "canopy", "instancing", "transmission", "contact_shadows", "finishes", "coatings"}
    equal(plan(["--modules", ",".join(sorted(materials))], materials)["webgpu_unsupported"], [], "WebGPU materials")
    equal(plan(["--modules", ""], set())["modules"], sorted(BASE), "Bare renderer")
    game = plan(["--game", path / "game.toml"], {"gameplay"}, {"levels"})
    equal(game["modules"], sorted(BASE | {"physics", "gameplay", "levels"}), "Lean game")
    sdk = ["--sdk", path / "sim.mjs"]
    plan([*sdk, "--sdk-only", "--modules", "jobs"], {"jobs"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "multiplayer"], {"multiplayer"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "navigation"], {"navigation"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "navigation,physics"], {"navigation", "physics"}, {"physics_api"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "constraints"], {"constraints"}, {"physics_api"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "physics"], {"physics"}, {"physics_api"}, renderer=False)
    plan([*sdk, "--modules", "renderer,physics"], {"renderer", "physics"}, {"physics_api"})
    plan([*sdk, "--modules", "physics,physics_api,renderer"], {"physics", "physics_api", "renderer"}, {"physics_api"})
    plan([*sdk, "--sdk-only", "--modules", "audio"], {"audio"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "audio,physics"], {"audio", "physics"}, {"physics_api"}, renderer=False)
    plan([*sdk, "--sdk-only", "--modules", "renderer,audio"], {"renderer", "audio"})
    plan(["--modules", "", "--native", path / "player"], set())
    plan(["--game", path / "game.toml", "--modules", "shadows, shadows bloom",
          "--level", path / "hill.scw"], {"shadows", "bloom"}, {"levels", "terrain", "scans", "flora"})
    plan(["--game", path / "game.toml", "--modules", "", "--model", path / "triangle.obj"],
         set(), {"models"})
    for name in ("default", "desktop", "mesh_replay", "lifecycle", "unknown"):
        run(*BUILD, "--plan", "--modules", name, reject="Unknown module")
    for args, reason in [
        (["--sdk-only"], "--sdk-only needs --sdk"),
        (["--native-only"], "--native-only needs --native"),
        (["--level", path / "missing"], "nonempty file"),
        (["--level", path / "triangle.obj"], "not a Schwartz"),
        (["--level", path / "broken.scw"], "invalid level header"),
        (["--stream"], "--stream requires"),
        (["--virtual", "0=no-proxy.scmesh"], "needs a .scw level"),
        (["--virtual", "0=a", "--virtual", "0=b"], "unique slot"),
        (["--virtual", "256=a"], "slot from 0 to 255"),
        (["--level", path / "box.scw", "--virtual", "0=a"], "references geometry slot 0"),
    ]:
        run(*BUILD, "--plan", *args, reject=reason)
    invalid = path / "bad.toml"
    for body, reason in [
        ('[game]\nname="typo"', "Unrecognized manifest keys"),
        ('[engine]\nmodules="audio"', "must be an array"),
        ('[geometry]\n0=5', "geometry path string"),
        ('[game]\nlevel="box.scw"\nmodel="triangle.obj"', "Specify one"),
    ]:
        invalid.write_text(body)
        run(*BUILD, "--plan", "--game", invalid, reject=reason)
    # A game's size policy also applies to transitive and asset dependencies.
    invalid.write_text('[engine]\nmodules=["gameplay"]\nexclude=["physics"]')
    run(*BUILD, "--plan", "--game", invalid, reject="gameplay -> physics")
    invalid.write_text('[engine]\nmodules=["virtual_geometry"]\nexclude=["clusters"]')
    run(*BUILD, "--plan", "--game", invalid, reject="virtual_geometry -> clusters")
    invalid.write_text('[game]\nlevel="hill.scw"\n[engine]\nexclude=["flora"]')
    run(*BUILD, "--explain", "--game", invalid, reject="level -> flora")
    if "gameplay -> physics" not in run(*BUILD, "--explain", "--game", path / "game.toml"):
        raise RuntimeError("No dependency path to physics")
    report = path / "plan.json"
    equal(json.loads(run(*BUILD, "--plan", "--game", path / "game.toml", "--report", report)),
          json.loads(report.read_text()), "Plan file")
    run(*BUILD, "--plan", "--game", path / "game.toml", "--report", path / "game.toml", reject="Output collision")
    run(*BUILD, "--sdk", report, "--out", report, reject="Output collision")
    run(*BUILD, "--native", path, reject="file destination")
    run(*BUILD, "--native-target", "aarch64-unknown-linux-gnu", reject="needs --native")
    run(*BUILD, "--native", path / "bad", "--native-target", "bad/triple", reject="target triple")
    for triple in ("x86_64-pc-windows-gnu", "aarch64-unknown-linux-gnu"):
        cross = plan(["--native", path / "cross", "--native-target", triple,
                      "--modules", "gameplay"], {"gameplay"})
        equal(cross["native_target"], triple, "Cargo target selection")
    run(*BUILD, "--modules", "physics", "--sdk-only", "--sdk", report,
        "--native", path / "native", reject="headless")
    for offset, fmt, value, why in [
        (20, "f", 42, "settings"), (24, "f", float("nan"), "settings"),
        (16, "I", 1, "missing mesh"), (12, "I", 1, "level header"),
        (208, "f", 100, "invalid actor"), (204, "f", 2.5, "invalid actor"),
    ]:
        broken = bytearray((path / "box.scw").read_bytes())
        struct.pack_into("<" + fmt, broken, offset, value)
        (path / "invalid.scw").write_bytes(broken)
        run(*BUILD, "--plan", "--level", path / "invalid.scw", reject=why)
    print(f"Passed plans for {len(WEB)} modules, exclusions, asset inference and invalid inputs.", flush=True)


def check_cargo():
    for name in ["", *sorted(set(FEATURES) - {"default"})]:
        cmd = ["cargo", "check", "--locked", "--no-default-features", "--lib"]
        if name:
            cmd += ["--features", name]
        run(*cmd)
    # The Rust library must have a distinct artifact for each consuming
    # crate's feature set, even when they share CARGO_TARGET_DIR. Emitting
    # a cdylib on every Cargo invocation also gives the rlib a fixed name.
    def archives(*options):
        lines = run("cargo", "build", "--release", "--locked", "--message-format=json", *options)
        library = next(m for m in map(json.loads, lines.splitlines())
                       if m["reason"] == "compiler-artifact" and m["target"]["name"] == "schwartz")
        files = {f for f in library["filenames"] if f.endswith(".rlib")}
        if not files:
            raise RuntimeError("Schwartz library not emitted")
        return set(library["features"]), files
    args = ("--example", "first_world", "--features", "levels,terrain,gameplay,flora")
    main_features, main_lib = archives(*args)
    bowling_features, bowling_lib = archives("--manifest-path", "examples/headless/Cargo.toml")
    equal(bowling_features, {"physics", "scene"}, "Physics-only consumer")
    if "levels" not in main_features or main_lib & bowling_lib:
        raise RuntimeError("Independent games share an incompatible Rust archive")
    equal(archives(*args), (main_features, main_lib), "Rebuild after a different consumer")
    print("Passed Cargo checks for the core, individual features and two independent consumers.", flush=True)


def virtual_fixture(path):
    # Exercise the shipping cooker, directory parser and packager on the same
    # multi-level asset. No network assets are needed for this test.
    proxy, archive = path / "proxy.scw", path / "fixture.scmesh"
    run("cargo", "run", "--release", "--locked", "--example", "cluster_bench",
        "--features", "clusters,levels", "--", "--grid", 24, "--leaf", 128,
        "--compact", "--proxy", proxy, "--out", archive)
    manifest = path / "fixture.toml"
    content = '[game]\nlevel="proxy.scw"\n[geometry]\n0="fixture.scmesh"\n[engine]\nmodules=[]\n'
    manifest.write_text(content)
    report = plan(["--game", manifest], set(), {"levels", "virtual_geometry"})
    cli = ["--level", proxy, "--modules", "", "--virtual", f"0={archive}"]
    equal(plan(cli, set(), {"levels", "virtual_geometry"}), report, "CLI and manifest geometry")
    equal(report["external"], False, "Embedded by default")
    streamed = plan([*cli, "--stream", "--native", path / "player"], set(), {"levels", "virtual_geometry"})
    equal(streamed["external"], True, "Streamed native and web assets")
    equal(streamed["geometry"], report["geometry"], "Shared archive metadata")
    entry, = report["geometry"]
    if not (entry["pages"] > 3 and 0 < entry["initial_bytes"] < entry["bytes"]):
        raise RuntimeError("The virtual mesh fixture has no refinements")
    equal(entry["triangles"], 2 * 24**2, "Fixture triangle count")
    equal(entry["bytes"], archive.stat().st_size, "Archive length")
    invalid = path / "invalid.toml"
    invalid.write_text(content + 'exclude=["clusters"]\n')
    run(*BUILD, "--plan", "--game", invalid, reject="geometry -> virtual_geometry -> clusters")
    run(*BUILD, "--plan", *cli, "--report", archive, reject="Output collision")
    run(*BUILD, *cli, "--stream", "--out", path / "collision.html", "--report", path / entry["filename"],
        reject="Geometry output collision")
    for pos, part in [(0, "header"), (64, "directory"), (entry["initial_bytes"] - 1, "page 0"), (-1, "page")]:
        damaged = bytearray(archive.read_bytes())
        damaged[pos] ^= 1
        invalid = path / "invalid.scmesh"
        invalid.write_bytes(damaged)
        run(*BUILD, "--plan", "--level", proxy, "--virtual", f"0={invalid}", reject="Invalid SCMESH " + part)
    return cli


def audit_stream(path, report, *command):
    from functools import partial
    from http.client import HTTPConnection
    from http.server import ThreadingHTTPServer
    from threading import Thread
    if __package__:
        from .serve import GameHandler
    else:
        from serve import GameHandler

    requests = []

    class Handler(GameHandler):
        def log_request(self, code, size="-"):
            requests.append((self.command, self.path, self.headers.get("Range"), int(code)))

    name = report["geometry"][0]["filename"]
    data = (path / name).read_bytes()
    if data != (path / "fixture.scmesh").read_bytes():
        raise RuntimeError("The staged geometry differs from the cooker output")
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(path))) as httpd:
        worker = Thread(target=httpd.serve_forever, daemon=True)
        worker.start()
        connection = HTTPConnection(*httpd.server_address, timeout=5)
        try:
            output = run(*command, "--origin=http://127.0.0.1:" + str(httpd.server_port))
            if len(requests) <= 3 or any(method != "GET" or url != "/" + name or not span or code != 206
                                         for method, url, span, code in requests):
                raise RuntimeError(f"Expected range-only geometry startup and refinements, got {requests}")
            asset = report["geometry"][0]
            prefix = 64 * (asset["pages"] + 1)
            equal([span for _, _, span, _ in requests[:3]],
                  ["bytes=0-63", f"bytes=64-{prefix - 1}", f'bytes={prefix}-{asset["initial_bytes"] - 1}'],
                  "HTTP header, directory and root reads")
            for method, span, status, expected in [
                ("HEAD", None, 200, b""), ("GET", "bytes=-7", 206, data[-7:]),
                ("GET", f"bytes={len(data)}-", 416, b""), ("GET", "bytes=0-1,4-5", 416, b""),
            ]:
                connection.request(method, "/" + name, headers={"Range": span} if span else {})
                response = connection.getresponse()
                equal(response.status, status, f"{method} {span}")
                equal(response.read(), expected, "Range response")
                if status == 416:
                    equal(response.headers["Content-Range"], f"bytes */{len(data)}", "Unsatisfied range")
                if method == "HEAD":
                    equal(response.headers["Accept-Ranges"], "bytes", "Range support")
                    equal(int(response.headers["Content-Length"]), len(data), "HEAD size")
            return output
        finally:
            connection.close()
            httpd.shutdown()
            worker.join()


def check_packages(path, args):
    embedded = virtual_fixture(path)
    # Each partial build also exercises the absence of the other half's effects.
    cases = {
        "renderer": "renderer",
        "webgpu": "webgpu",
        "visibility_buffer": "visibility_buffer",
        "visibility_batching": "visibility_batching",
        "visibility-combined": "visibility_batching,geometry_traversal,microtriangles",
        "geometry_feedback": "geometry_feedback",
        "geometry_traversal": "geometry_traversal",
        "geometry_residency": "geometry_residency,render_graph",
        "microtriangles": "microtriangles",
        "micro-cutouts": "microtriangles,surfaces",
        "webgpu-panels": "webgpu,rect_lights",
        "webgpu-local-shadows": "tiled_lights,local_shadows",
        "webgpu-grid": "tiled_lights,rect_lights,surfaces,render_graph,transmission,weather",
        "webgpu-captures": "webgpu,reflection_maps",
        "webgpu-probes": "webgpu,probes",
        "webgpu-local": "webgpu,surfaces,surface_cache,rect_lights,reflection_maps,probes",
        "webgpu-cards": "webgpu,surface_cache",
        "webgpu-occluders": "webgpu,card_occluders,reflections",
        "webgpu-layered": "layered_cards,transport_links,card_guides,card_occluders,reflections",
        "webgpu-guides": "webgpu,card_guides,card_occluders,reflections",
        "webgpu-adaptive": "render_graph,adaptive_probes,radiosity,card_guides,card_occluders,reflections",
        "webgpu-links": "transport_links",
        "webgpu-guided-links": "transport_links,render_graph,card_guides,card_occluders,reflections",
        "webgpu-radiosity": "webgpu,radiosity,card_guides,card_occluders,reflections",
        "webgpu-exposure": "webgpu,exposure",
        "webgpu-cinematic": "webgpu,cinematic,exposure,shadows,reflections,indirect",
        "webgpu-stellar": "webgpu,stellar,shadows,cinematic,reflections,indirect",
        "webgpu-satellite": "webgpu,satellite,plumes,rect_lights,cinematic,reflections,indirect,supersample,exposure",
        "webgpu-surfaces": "webgpu,surfaces",
        "webgpu-swell": "webgpu,swell,weather,shadows,cinematic,aerial",
        "buoyancy": "webgpu,buoyancy",
        "webgpu-ocean": "webgpu,landscapes,instancing,shadows,cinematic,indirect,exposure,canopy,aerial,ocean",
        "webgpu-volume": "webgpu,volumetrics",
        "webgpu-water": "webgpu,water",
        "webgpu-glass": "webgpu,transmission",
        "webgpu-horizon": "render_graph,horizon_ao,adaptive_probes,reflection_maps,rect_lights,probes,canopy,shadow_pages,skies",
        "webgpu-contact": "webgpu,contact_shadows",
        "webgpu-particles": "webgpu,particles",
        "webgpu-weather": "webgpu,weather",
        "webgpu-storm": "webgpu,storm_sky,ocean,shadows,cinematic,taa,volumetrics",
        "webgpu-flora": "webgpu,flora,shadows",
        "webgpu-showcase": "webgpu,showcase",
        "webgpu-neon": "visibility_buffer,finishes,weather,indirect,cinematic,reflections,contact_shadows,probes,coatings,spotlights",
        "webgpu-lower": "webgpu,surfaces,shadows,cinematic,reflections,indirect,spotlights,weather,volumetrics,skies,radiance,rect_lights,reflection_maps,transmission,exposure,surface_cache",
        "webgpu-coatings": "webgpu,coatings,finishes,contact_shadows",
        "webgpu-feedback": "shadow_feedback",
        "webgpu-reflection-depth": "hierarchical_reflections",
        "webgpu-graph": "render_graph,transmission,cinematic,volumetrics,exposure,reflections,indirect",
        "webgpu-gloss": "visibility_buffer,finishes,coatings,stellar,contact_shadows,transmission,probes,reflection_maps,rect_lights,canopy,shadow_pages",
        "webgpu-landscape": "visibility_buffer,landscapes,instancing,canopy,shadow_pages,reflections,surface_cache",
        "webgpu-cache": "webgpu,surface_cache,reflections,upscale,visibility_buffer,shadow_pages,texture_stream",
        "webgpu-shading": "webgpu,upscale,shadow_pages,indirect,reflections,radiance,texture_stream",
        "jobs": "jobs",
        "audio-only": "audio",
        "audio+physics": "audio,physics",
        "gameplay+levels": "gameplay,levels",
        "light+audio": "water,shadows,volumetrics,particles,audio",
        "model+post": "indirect,bloom,reflections,taa",
        "reflection_maps": "reflection_maps",
        "surface_cache": "surface_cache",
        "card_occluders": "card_occluders",
        "card_guides": "card_guides",
        "layered_cards": "layered_cards",
        "adaptive_probes": "adaptive_probes",
        "transmission": "transmission",
        "exposure": "exposure",
        "canopy": "canopy",
        "aerial": "aerial",
        "stellar": "stellar",
        "virtual_geometry": "virtual_geometry",
        "pages+embedded": "",
        "hybrid": "gameplay,radiance,upscale,shadow_pages,indirect,water,bloom,volumetrics,reflections",
        "showcase": None,  # exercise the default standalone build
    }
    if args.extended or args.stream:
        cases["pages+stream"] = "occlusion,radiance,upscale,shadow_pages,indirect,water,bloom,volumetrics,reflections"
    if args.extended:
        cases["all-web"] = ",".join(sorted(WEB))
        effects = WEB - BASE - {"showcase"} - set(cases)
        for key in sorted(effects) + ["terrain,textures", "flora,shadows"]:
            cases[key] = key
    node = os.environ.get("NODE", "node")
    flags = ["--" + opt for opt in ("small", "scalar", "compact") if getattr(args, opt)]
    sizes = {}
    columns = ["wasm_bytes", "host_js_bytes", "webp_bytes", "sdk_bytes", "html_bytes"]
    print(f"{'Build':20} {'Wasm':>10} {'Host JS':>10} {'WebP':>10} {'SDK':>10} {'HTML':>10}  Programs / targets")
    for label, selection in cases.items():
        stem = path / label
        options = ["--sdk", stem.with_suffix(".mjs"), "--out", stem.with_suffix(".html")]
        if selection:
            options += ["--modules", selection]
        required = set()
        headless = label in {"physics", "constraints", "navigation", "multiplayer", "jobs", "audio-only", "audio+physics"}
        if headless:
            options.append("--sdk-only")
        # Explicit physics also exports the simulator in a graphical SDK.
        if {"physics", "constraints"} & set((selection or "").split(",")):
            required.add("physics_api")
        if label == "gameplay+levels":
            options += ["--level", path / "box.scw"]
            required.add("levels")
        if label == "model+post":
            options += ["--model", path / "triangle.obj"]
            required.add("models")
        paged = label in {"pages+embedded", "pages+stream"}
        if paged:
            required.update({"levels", "virtual_geometry"})
            options += embedded if label == "pages+embedded" else ["--game", path / "fixture.toml", "--stream"]
        requested = {"showcase"} if selection is None else set(filter(None, selection.split(",")))
        expected = plan(options, requested, required, renderer=not headless)
        report_file = stem.with_suffix(".json")
        run(*BUILD, *options, *flags, "--report", report_file)
        report = json.loads(report_file.read_text())
        for key, value in expected.items():
            equal(report[key], value, f"{label} {key}")
        command = [node, "tools/audit.mjs", stem]
        if paged:
            command.append("--exercise-pages")
        result = (audit_stream(path, report, *command) if report.get("external") else run(*command)).strip()
        if headless:
            equal(stem.with_suffix(".html").exists(), False, "SDK-only HTML output")
            report["html_bytes"] = 0
        sizes[label] = report
        print(f"{label:20} " + " ".join(f"{report[k]:10,d}" for k in columns) + f"  {result}", flush=True)
    print(run(node, "tools/mixer.test.mjs", path / "audio-only.mjs", path / "audio+physics.mjs").strip())
    for key in ("wasm_bytes", "host_js_bytes", "sdk_bytes", "html_bytes"):
        if not sizes["renderer"][key] < sizes["gameplay+levels"][key] < sizes["showcase"][key]:
            raise RuntimeError(f"Expected increasing {key} for renderer, gameplay+levels and showcase")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""From the Schwartz root, use Python 3.11+, stable Rust and Node.js 20+.
No npm or pip install is needed. NODE may point to a specific Node executable.

  rustup target add wasm32-unknown-unknown
  python3 tools/check_modules.py                    # focused and combined builds
  python3 tools/check_modules.py --stream           # add loopback HTTP Range tests
  python3 tools/check_modules.py --extended --cargo # all single features too
  python3 tools/check_modules.py --plan-only        # Python only

To audit a single rendering configuration separately, run both commands.

  python3 build.py --modules bloom --sdk test.mjs --out test.html --report test.json
  node tools/audit.mjs test

For a streamed SDK, serve its directory with tools/serve.py and add
--origin=http://127.0.0.1:8000 to the audit command.
Sizes are bytes. Cargo uses CARGO_TARGET_DIR or a temporary build directory.
The GPU mock records shaders and draws. Use real hardware for GLSL compilation and pixels.""")
    parser.add_argument("--plan-only", action="store_true", help="skip Wasm builds and Node")
    parser.add_argument("--stream", action="store_true", help="test a streamed game via tools/serve.py on loopback")
    parser.add_argument("--extended", action="store_true", help="test each add-on, nested shader gates and streaming")
    parser.add_argument("--cargo", action="store_true", help="also run isolated host cargo check --lib builds")
    parser.add_argument("--small", action="store_true", help="use the size-optimized Cargo profile")
    parser.add_argument("--compact", action="store_true", help="gzip embedded Wasm and levels")
    parser.add_argument("--scalar", action="store_true", help="disable Wasm SIMD")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="schwartz-check-") as directory:
        path = Path(directory).resolve()
        os.environ["CARGO_TARGET_DIR"] = str(Path(os.getenv("CARGO_TARGET_DIR", path / "target")).resolve())
        fixtures(path)
        check_plans(path)
        if args.cargo:
            check_cargo()
        if not args.plan_only:
            check_packages(path, args)
    print("All requested module checks passed.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        sys.exit(str(error))
