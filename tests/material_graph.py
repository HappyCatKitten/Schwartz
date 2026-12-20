"""Validation, specialization and optional packager checks for material graphs.

python3 tests/material_graph.py [--build]
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from tools.materials import compile_graph, load

BUILD = "--build" in sys.argv
if BUILD:
    sys.argv.remove("--build")


def document(nodes=None, **fields):
    return {"version": 1, "nodes": nodes or {}, "styles": {"16": fields or {"base": "base"}}}


class Materials(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        self.path = self.root / "surface.json"

    def run_build(self, *args, error=None):
        proc = subprocess.run([sys.executable, "build.py", *map(str, args)], cwd=ROOT, text=True,
                              capture_output=True, env={**os.environ, "CARGO_TARGET_DIR": str(self.root / "target")})
        if error is None:
            self.assertEqual(proc.returncode, 0, proc.stderr)
        else:
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn(error, proc.stderr)
        return proc.stdout

    def test_examples(self):
        rich = load(ROOT / "examples/materials/dynamo.json")
        self.assertEqual(rich.report["styles"], [16, 17, 18, 19, 20, 21])
        self.assertEqual(rich.report["used"], rich.report["nodes"])
        self.assertEqual(rich.flags, {"material_graph", "mesh_dx", "mesh_uv", "value_noise"})
        lean = load(ROOT / "examples/materials/lean.json")
        self.assertEqual(lean.flags, {"material_graph", "mesh_uv"})
        self.assertNotIn("valueNoise", lean.wgsl)
        self.assertIn("dFdx(st)", lean.glsl)
        self.assertIn("stx", lean.wgsl)
        self.assertNotIn("dpdx", lean.wgsl)
        for g in [lean, rich, lean]:
            path = g.stage(self.root)
            self.assertIn(g.report["sha256"], path.name)
            self.assertEqual(path.read_text(), g.glsl)
        self.assertEqual(len(list((self.root / "material-graphs").glob("*.glsl"))), 2)

    def test_layers_and_height_blending(self):
        from examples.materials.pack import layered
        graph = compile_graph(layered())
        self.assertIn("material_layers", graph.flags)
        self.assertIn("mesh_dx", graph.flags)
        self.assertIn("mesh_uv", graph.flags)
        self.assertEqual(graph.report["used"], graph.report["nodes"])
        for language in [graph.glsl, graph.wgsl]:
            self.assertEqual(language.count("graphLayer("), 5)
            self.assertIn("exp2(4.0*", language)
        self.assertTrue(graph.glsl.startswith("vec2 mgUVx=dFdx(st),mgUVy=dFdy(st);"))
        self.assertIn("stx,sty,&n,&base,&rough,&metal", graph.wgsl)
        self.assertNotIn("dpdx", graph.wgsl)
        only = compile_graph(document(coat=1))
        self.assertEqual(only.flags, {"material_graph", "mesh_dx", "mesh_uv", "material_layers"})
        mask = compile_graph(document({"mix": ["heightBlend", .5, .45, .58, .92]}, ao="mix"))
        self.assertEqual(mask.flags, {"material_graph"})
        self.assertIn("exp2(4.0*", mask.glsl)

    def test_layers_validate_types_and_derivatives(self):
        for doc, error in [
            (document(detailNormal=".x"), "detailNormal"),
            (document(detailNormal="base.xy"), "cannot differentiate base"),
            (document(detailNormal="normal.xy"), "cannot differentiate normal"),
            (document(detailNormal=[0, 0, 0]), "expected vec2"),
            (document(dirtColor=.25), "expected vec3"),
            (document(coat="uv"), "expected a scalar"),
            (document(anisotropy=[1, 0]), "expected a scalar"),
            (document({"bad": ["heightBlend", .4, .5, .6]}, ao="bad"), "expects 4 arguments"),
            (document({"bad": ["heightBlend", "uv", .4, .5, .6]}, ao="bad"), "four scalar"),
        ]:
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                compile_graph(doc)

    def test_layer_graph_selects_only_its_renderer_dependencies(self):
        self.path.write_text(json.dumps(document(wetness=.4, detailNormal=[.02, .05])))
        plan = json.loads(self.run_build("--modules", "webgpu", "--materials", self.path, "--plan"))
        self.assertIn("material_layers", plan["required"])
        for unused in ["coatings", "surfaces", "textures"]:
            self.assertNotIn(unused, plan["modules"])
        self.path.write_text(json.dumps(document(roughness=.3)))
        plain = json.loads(self.run_build("--modules", "webgpu", "--materials", self.path, "--plan"))
        self.assertEqual(set(plan["modules"]) - set(plain["modules"]), {"material_layers"})

    def test_aliases_and_dead_code(self):
        graph = document({"notUsed": "base", "paint": "base", "alias": "paint",
                          "speckle": ["noise", "uv"], "grain": ["mul", "speckle", 1.275679]}, base="alias")
        result = compile_graph(graph)
        self.assertEqual(result.report["used"], 2)
        self.assertEqual(result.flags, {"material_graph"})
        self.assertEqual(result.report["sha256"], compile_graph(document()).report["sha256"])
        for shader in (result.glsl, result.wgsl):
            for token in ("paint", "alias", "speckle", "1.275679", "noise", "Noise"):
                self.assertNotIn(token, shader)

    def test_order_and_shared_values(self):
        nodes = {"result": ["mix", "tint", "base", "gain"], "gain": ["sin", "world.x"]}
        a = document(nodes, roughness="gain", base="result")
        a["styles"]["31"] = {"base": "uv.xyy"}
        b = document(dict(reversed(nodes.items())), base="result", roughness="gain")
        b["styles"] = {"31": {"base": "uv.xyy"}, "16": b["styles"]["16"]}
        self.assertEqual(compile_graph(a), compile_graph(b))
        for shader in [compile_graph(a).glsl, compile_graph(a).wgsl]:
            self.assertEqual(shader.count("sin("), 1)
        b["styles"]["31"]["base"] = "uv.yxx"
        self.assertNotEqual(compile_graph(a).report["sha256"], compile_graph(b).report["sha256"])

    def test_bad_nodes(self):
        for value, error in [
            (["mix", "world", 1, 0], "matching endpoints"),
            (["mix", "world", "tint", "uv"], "scalar weight"),
            (["mul", "uv", "base"], "vec2 and vec3"),
            (["min", 5], "expects 2"), (["dot", 1, 2], "vectors"),
            (["vec2", "uv", 2], "requires scalar"),
            (["noise", "world"], "vec2"), (["width", "normal"], "differentiate"),
            (["stripe", "vertex.x", 0.3], "differentiate"),
            (["stripe", "uv.y", 1.2], "constant duty"),
            (["div", 1, 0], "nonzero constant"), (["div", 1, "uv.x"], "nonzero constant"),
            (["linear", 1], "vec3"), (["smoothstep", 1, 1, 0.3], "increase"),
            (["smoothstep", "uv.y", 0, 0.3], "constant scalar"),
            (["custom", "world"], "unknown operation"),
            (["sin", "uv.x);return;"], "invalid node reference"),
            (["sin", "uv.z"], "invalid component"), ("roughness.x", "invalid component"),
            ("unknown", "unknown node"), (True, "finite number"), (1e-32, "finite number"),
            (float("inf"), "finite number"), (float("nan"), "finite number"),
            ([0, 65505], "finite number"), ([3, 5, 6, 8], "expected a number"),
        ]:
            with self.subTest(value=value), self.assertRaisesRegex(ValueError, "nodes.bad .*" + error):
                compile_graph(document({"bad": value}))

    def test_outputs(self):
        for fields, error in [({"base": 3}, "base .*vec3"), ({"height": "base.x"}, "differentiate"),
                              ({"ao": "uv"}, "ao .*scalar"), ({"discard": 1}, "unknown output")]:
            with self.subTest(fields=fields), self.assertRaisesRegex(ValueError, r"styles.16.*" + error):
                compile_graph(document(**fields))
        for key in ["0", "15", "32", "016", "19.0", "16) {"]:
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "style ID"):
                compile_graph({"version": 1, "nodes": {}, "styles": {key: {"base": "base"}}})

    def test_cycles_and_limits(self):
        for invalid, error in [
            ({"version": True, "nodes": {}, "styles": {}}, "version 1"),
            (document({"uv": 3}), "reserved node"),
            (document({"live();": "normal"}), "invalid or reserved"),
            (document({"a": ["abs", "b"], "b": "a"}), "cycle a -> b -> a"),
            (document({"x": "x"}), "cycle x -> x"),
            (document({f"n{i}": 1 for i in range(193)}), "192 declarations"),
        ]:
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                compile_graph(invalid)
        chain = {"n0": 0.5, **{f"n{i}": f"n{i-1}" for i in range(1, 65)}}
        for source in [chain, dict(reversed(chain.items()))]:
            with self.assertRaisesRegex(ValueError, "64 levels"):
                compile_graph(document(source))
        dense = {f"n{i}": ["noise", "uv" if i == 0 else f"n{i-1}.xy"] if i % 2 == 0
                 else ["vec2", f"n{i-1}", f"n{i-1}"] for i in range(51)}
        with self.assertRaisesRegex(ValueError, r"styles\.[0-9]+ nodes\.n50 .*128 KiB"):
            compile_graph({"version": 1, "nodes": dense,
                           "styles": {str(i): {"height": "n50"} for i in range(16, 32)}})

    def test_boundary_diagnostics(self):
        # The limits are inclusive. Check a full chain as well as many shallow aliases.
        nodes = {"n0": 0.25, **{f"n{i}": f"n{i-1}" for i in range(1, 64)}}
        nodes.update({f"n{i}": 1 for i in range(64, 192)})
        accepted = compile_graph(document(nodes, ao="n63"))
        self.assertEqual((accepted.report["nodes"], accepted.report["used"]), (192, 64))
        nodes["tooMany"] = 1
        with self.assertRaisesRegex(ValueError, r"nodes\.tooMany.*192 declarations"):
            compile_graph(document(nodes))

        # In this small example the GLSL prefix pushes its size past WGSL.
        spec = document({"screen": ["width", "uv.x"]}, ao="screen")
        graph = compile_graph(spec)
        limit = len(graph.glsl.encode())
        self.assertGreater(limit, len(graph.wgsl.encode()))
        with patch("tools.materials.MAX_SHADER_BYTES", limit):
            self.assertEqual(compile_graph(spec), graph)
        with patch("tools.materials.MAX_SHADER_BYTES", limit - 1):
            with self.assertRaisesRegex(ValueError, r"styles\.16 nodes\.screen .*GLSL"):
                compile_graph(spec)

    def test_numeric_tokens(self):
        for token in ("-1e-20", "0e-500", "65504.0", "1e-400", "-1e-400", "65504.0000000000001"):
            with self.subTest(token=token):
                self.path.write_text(json.dumps(document({"gain": 123}, ao="gain")).replace("123", token))
                if token in ("-1e-20", "0e-500", "65504.0"):
                    self.assertEqual(load(self.path), compile_graph(document({"gain": float(token)}, ao="gain")))
                else:
                    with self.assertRaisesRegex(ValueError, r"nodes\.gain.*finite number"):
                        load(self.path)

    def test_invalid_files(self):
        for data, error in [(b'{"styles":{"16":1,"16":2}}', "duplicate key"),
                            (b" " * 65537, "64 KiB"), (b"{", "property name"),
                            (bytes([255]), "utf-8")]:
            self.path.write_bytes(data)
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, "surface.json .*" + error):
                load(self.path)

    def test_cli_and_manifest(self):
        game = self.root / "game.toml"
        game.write_text('[game]\nmaterials="surface.json"\n[engine]\nmodules=["webgpu"]\n')
        self.path.write_text(json.dumps(document()))
        result = json.loads(self.run_build("--game", game, "--plan"))
        self.assertEqual(result["materials"]["styles"], [16])
        clean = json.loads(self.run_build("--modules", "webgpu", "--plan"))
        self.assertNotIn("materials", clean)
        self.assertEqual(clean["modules"], result["modules"])
        self.assertEqual(clean["webp_bytes"], result["webp_bytes"])
        self.run_build("--game", game, "--plan", "--report", self.path, error="Output collision")
        self.run_build("--materials", self.path, "--materials", self.path, error="single material graph")
        self.run_build("--materials", self.path, "--modules", "physics", "--sdk", self.root / "test.mjs",
                       "--sdk-only", "--plan", error="graphical build")
        self.path.write_text(json.dumps(document({"varnish": "varnish"})))
        self.run_build("--game", game, "--plan", error="nodes.varnish")
        alt = json.loads(self.run_build("--game", game, "--plan", "--materials", "examples/materials/lean.json"))
        self.assertEqual(alt["materials"]["styles"], [21])

    @unittest.skipUnless(BUILD, "pass --build to run the Wasm packager")
    def test_build_cache(self):
        sdk, report = self.root / "test.mjs", self.root / "report.json"
        opts = ["--modules", "webgpu", "--sdk-only", "--compact", "--sdk", sdk, "--report", report]
        sizes = {}
        for label in ["bare", "lean", "dynamo"]:
            graph = ["--materials", f"examples/materials/{label}.json"] if label != "bare" else []
            self.run_build(*opts, *graph)
            payload = sdk.read_bytes()
            info = json.loads(report.read_bytes())
            self.assertEqual(b"v.style == 21.0" in payload, bool(graph))
            self.assertEqual(b"v.style == 16.0" in payload, label == "dynamo")
            self.assertNotIn(b"@material_", payload)
            self.assertNotIn(b"orangePeel", payload)
            if graph:
                compiled = load(ROOT / graph[-1])
                self.assertEqual(info["materials"], compiled.report)
                wgsl, _ = json.JSONDecoder().raw_decode(payload.decode().split("const WGSL=", 1)[1])
                self.assertIn(compiled.wgsl, wgsl["geometry"])
                emitted = (self.root / "target/products").rglob("out/geometry.frag")
                shaders = [path.read_text() for path in emitted]
                prefix, branches = compiled.glsl.split("\n", 1)
                self.assertTrue(any(prefix in text and branches in text for text in shaders))
                self.assertTrue(all("@material_" not in text for text in shaders))
            self.assertEqual(info["webp_layers"], 0)
            sizes[label] = info["wasm_bytes"], len(payload)
            self.run_build(*opts, *graph, "--skip-build")
            self.assertEqual(payload, sdk.read_bytes())
        self.path.write_text(json.dumps(document({"future": 0.4242}, ao="future")))
        self.run_build(*opts, "--materials", self.path, "--skip-build", error="No previous Wasm")
        self.path.write_text(json.dumps(document(coat=.8, detailNormal="uv")))
        self.run_build(*opts, "--materials", self.path)
        code, _ = json.JSONDecoder().raw_decode(sdk.read_text().split("const WGSL=", 1)[1])
        self.assertIn("fn graphLayer", code["geometry"])
        self.assertIn("fn layerEnvironment", code["lighting"])
        self.assertNotIn("texture_2d_array", code["geometry"])
        self.assertIn("@binding(39)", code["lighting"])
        self.assertIn("t.colors.push(storage(id===6?39:40", sdk.read_text())
        self.run_build(*opts, "--materials", "examples/materials/dynamo.json", "--skip-build")
        self.assertNotIn(b"layerEnvironment", sdk.read_bytes())
        self.assertNotIn(b"t.colors.push(storage(id===6?39:40", sdk.read_bytes())
        print("Wasm and SDK sizes", sizes)


if __name__ == "__main__":
    unittest.main()
