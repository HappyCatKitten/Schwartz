"""Cook reachability and optional Wasm/SDK budgets. Run with [--build]."""
import base64
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import build
from tools import budgets
from tools.materials import load
from tools.variants import MaterialUse, specialize_layers

BUILD = "--build" in sys.argv
if BUILD:
    sys.argv.remove("--build")
GRAPH = ROOT / "examples/materials/dynamo.json"


def world(actors, styles, terrain=3):
    data = bytearray(204)
    struct.pack_into("<8sIIIff", data, 0, b"SCWORLD\x01", len(actors), 0, len(styles), terrain, 0.)
    struct.pack_into("<6f", data, 180, 0, 0, 6, 0, 0, 45)
    for i, (kind, layer) in enumerate(actors):
        row = [0.] * 32
        row[:3] = [i+1, kind, i%2]  # Include hidden actors that can be shown at runtime.
        row[9:15] = [1.] * 6
        row[15], row[18] = .5, layer
        data.extend(struct.pack("<32f", *row))
    for style in styles:
        data.extend(struct.pack("<II", 3, 3))
        for x, y in ((0, 0), (1, 0), (0, 1)):
            data.extend(struct.pack("<12f", x, y, 0, 0, 0, 1, x, y, 1, 1, 1, style))
        data.extend(struct.pack("<III", 0, 1, 2))
    return data


class Variants(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        self.level = self.directory / "fixture.scw"
        self.sdk = self.directory / "fixture.mjs"
        self.report = self.directory / "fixture.json"
        self.level.write_bytes(world([(100, 4)], [21, 16, 0]))

    def run_build(self, *args, error=None):
        # A caller's stale cargo environment must not affect the selected layers.
        env = {**os.environ, "SCHWARTZ_TEXTURE_LAYERS": "bad",
               "CARGO_TARGET_DIR": str(self.directory / "cargo")}
        p = subprocess.run([sys.executable, "build.py", *map(str, args)], cwd=ROOT, env=env,
                           capture_output=True, text=True)
        if error:
            self.assertNotEqual(p.returncode, 0)
            self.assertIn(error, p.stderr)
            return
        self.assertEqual(p.returncode, 0, p.stderr)
        return p.stdout

    def plan(self, *args, modules="textures,webgpu"):
        return json.loads(self.run_build("--level", self.level, "--modules", modules,
                                         "--materials", GRAPH, "--plan", *args))

    def test_graph_pruning(self):
        original = self.level.read_bytes()
        dynamic = self.plan()
        self.assertEqual(dynamic["webp_layers"], 14)
        self.assertNotIn("fixed_level", dynamic)
        self.assertEqual(dynamic["materials"]["styles"], list(range(16, 22)))
        fixed = self.plan("--fixed-level")
        self.assertEqual(fixed["fixed_level"], dict(styles=[21], stripped_styles=list(range(16, 21)),
                                                    texture_layers=[], stripped_modules=["textures"]))
        self.assertEqual(fixed["webp_layers"], 0)
        self.assertEqual(fixed["webgpu_unsupported"], [])
        self.assertEqual(set(fixed["dependency_paths"]), set(fixed["modules"]))
        self.assertIn("textures", fixed["requested"])
        self.assertNotIn("textures", fixed["modules"])
        self.assertEqual(original, self.level.read_bytes())
        usage = MaterialUse()
        build.level_requires(self.level, usage=usage)
        graph = load(GRAPH, select=usage.select)
        self.assertEqual(graph.flags, {"material_graph", "mesh_uv"})
        self.assertNotIn("valueNoise", graph.wgsl)
        self.assertNotIn("style == 16.", graph.glsl)
        self.assertLess(graph.report["used"], graph.report["nodes"])

    def test_layers_and_fallbacks(self):
        # Same mesh instantiated with several layers, including truncated and clamped ids.
        self.level.write_bytes(world([(100, 2.8), (100, 9), (101, 2), (102, -1), (15, 5)], [0, 8, 9]))
        p = self.plan("--fixed-level", modules="textures,skies,webgpu")
        self.assertNotIn("materials", p)
        self.assertEqual(p["fixed_level"]["texture_layers"], [2, 6])
        self.assertEqual(p["webp_layers"], 6)
        files = build.asset_files(set(p["modules"]), [2, 6])
        self.assertEqual([x.name for x in files.values()],
                         ["a2.webp", "n2.webp", "a6.webp", "n6.webp", "sky0.webp", "sky1.webp"])
        for kind, style, layer, expected in ((100, 31, 6, [3]), (100, 7, -1, [3]), (100, 4, 6, []),
                                               (0, 0, 2, [2]), (5, 0, 1, [1]), (9, 0, -1, [3])):
            with self.subTest(kind=kind, style=style):
                self.level.write_bytes(world([(kind, layer)], [style]))
                self.assertEqual(self.plan("--fixed-level")["fixed_level"]["texture_layers"], expected)
        self.level.write_bytes(world([(100, 2)], [0], terrain=0))
        self.assertEqual(self.plan("--fixed-level")["fixed_level"]["texture_layers"], list(range(7)))
        self.assertEqual(self.plan("--fixed-level", modules="webgpu")["webp_layers"], 0)

    @unittest.skipUnless("material_layers" in build.MODULES, "requires layered surfaces")
    def test_dormant_optical_layers(self):
        mix = self.directory / "layers.json"
        mix.write_text(json.dumps({"version": 1, "nodes": {}, "styles": {
            "16": {"base": "base", "coat": .85}, "21": {"base": "base"}}}))
        args = ["--level", self.level, "--modules", "webgpu", "--materials", mix, "--plan"]
        self.assertIn("material_layers", json.loads(self.run_build(*args))["required"])
        fixed = json.loads(self.run_build(*args, "--fixed-level"))
        self.assertNotIn("material_layers", fixed["modules"])
        self.assertEqual(fixed["fixed_level"]["stripped_styles"], [16])
        self.level.write_bytes(world([(101, -1)], [21, 16, 0]))
        self.assertIn("material_layers", json.loads(self.run_build(*args, "--fixed-level"))["required"])

    def test_errors(self):
        args = ["--fixed-level", "--plan"]
        self.run_build(*args, error="one SCWORLD")
        self.run_build(*args, "--level", self.level, "--partition", "unused", error="one SCWORLD")
        graph = json.loads(GRAPH.read_bytes())
        graph["styles"]["16"]["roughness"] = "missing"
        bad = self.directory / "bad.json"
        bad.write_text(json.dumps(graph))
        self.run_build(*args, "--level", self.level, "--materials", bad, error="unknown node")
        data = bytearray(self.level.read_bytes())
        struct.pack_into("<f", data, len(data)-16, float("nan"))
        self.level.write_bytes(data)
        self.run_build(*args, "--level", self.level, error="invalid vertex")
        with self.assertRaisesRegex(ValueError, "triplanar"):
            specialize_layers("", [2, 6])

    def bundle(self, modules, *args, error=None):
        self.run_build("--small", "--compact", "--modules", modules, "--sdk-only", "--sdk", self.sdk,
                       "--report", self.report, *args, error=error)
        if not error:
            subprocess.run(["node", "--check", self.sdk], check=True)
            return json.loads(self.report.read_bytes()), self.sdk.read_text()

    @unittest.skipUnless(BUILD, "requires Rust wasm32 target and Node")
    def test_renderer_budget(self):
        report, sdk = self.bundle("renderer")
        self.assertEqual(report["modules"], ["culling", "geometry", "renderer", "scene"])
        self.assertEqual(report["webp_bytes"], 0)
        budget = dict(wasm_bytes=100*1024, host_js_bytes=20*1024, sdk_bytes=76*1024, modules=4)
        checks = budgets.evaluate(budget, report)
        self.assertEqual(checks["status"], "pass", checks)
        for token in ("PipelineLibrary", "GPUDevice", "warmTransportLinks", "pipelineStats", "image/webp"):
            self.assertTrue(token not in sdk, token)

    @unittest.skipUnless(BUILD, "requires Rust wasm32 target and Node")
    def test_package_and_cache(self):
        args = ["webgpu,textures", "--fixed-level", "--level", self.level, "--materials", GRAPH]
        _, sdk = self.bundle(*args)
        for token in ("image/webp", "normalMaps", "diffuseMaps", "downsample", "style == 16.",
                      "valueNoise", "pipelineStats", "warmTransportLinks"):
            self.assertTrue(token not in sdk, token)
        self.assertIn("v.style == 21.", sdk)
        self.level.write_bytes(world([(100, 2), (100, 6)], [0]))
        report, sdk = self.bundle(*args)
        self.assertEqual(report["webp_layers"], 4)
        self.assertTrue(r"array\u003ci32,7>(0,0,0,0,0,0,1)[sourceLayer]" in sdk)
        self.assertTrue("normalMaps" in sdk)
        self.assertTrue("material_graph" not in sdk)
        payload = json.loads(sdk.partition("const payload=")[2].partition(";\nexport")[0])
        for key, file in build.asset_files({"textures"}, [2, 6]).items():
            self.assertEqual(base64.b64decode(payload["textures"][key]), file.read_bytes())
        glsl = [p.read_text() for p in (self.directory / "cargo").rglob("geometry.frag")]
        self.assertTrue(any("int[7](0,0,0,0,0,0,1)[int(layer)]" in code for code in glsl))
        self.assertEqual(self.bundle(*args, "--skip-build")[1], sdk)
        self.level.write_bytes(world([(100, 2), (100, 5)], [0]))
        self.bundle(*args, "--skip-build", error="No previous Wasm build")


if __name__ == "__main__":
    unittest.main()
