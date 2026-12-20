"""Independent export fixtures for material carry-forward, cooked previews and report safety."""

import asyncio
from importlib.util import find_spec
import json
import os
from pathlib import Path
import tempfile
import unittest

from PIL import Image

from tools.agent.cli import command_tree, run
from tools.agent.project import digest, project, read, write
from tools.agent.scene import assemble

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


PAINT = "/Game/Finishes/M_Paint"
MESH = "/Game/Meshes/Door"
LEVEL = "/Game/Maps/Harbor"


def tree_hashes(root):
    return {p.relative_to(root): digest(p) for p in root.rglob("*") if p.is_file()}


class MaterialReimport(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.cli, self.registry = command_tree()

    def command(self, folder, *args):
        return run(folder, self.cli.parse_args(args), self.root)

    def bundle(self, name, rough=.35, metal=.3, label="Panel", reverse=False, level=LEVEL, mesh=MESH,
               component="Door", taint=None, sources=True):
        folder = self.root / name
        folder.mkdir()
        image = {"index": 0}
        material = dict(name="Paint", pbrMetallicRoughness=dict(baseColorTexture=image,
                        roughnessFactor=rough, metallicFactor=metal))
        textured_glb(folder / "door.glb", materials=[material])
        graph = dict(asset=PAINT, parent="/Game/Finishes/M_Base", root="/Game/Finishes/M_Base",
                     overrides=dict(scalar={"rough": rough}, vector={"tint": [.1, .2, .3, 1]},
                                    texture={"albedo": "/Game/Textures/T_Paint"}),
                     properties=dict(
                         BASE_COLOR=dict(status="direct", images=["textures/sample.png"], textures=[]),
                         ROUGHNESS=dict(status="baked", reason="Scalar product baked", node="Mul"),
                         NORMAL=dict(status="unsupported", reason=taint or "Custom normal", node="Custom"),
                         EMISSIVE_COLOR=dict(status="dynamic", reason="Animated parameter", node="Time"),
                         OPACITY=dict(status="approximate", reason="Cutout", node="CameraFade"),
                     ))
        ref = mesh + "#" + name
        obj = dict(label=label, cls="StaticMeshActor", p=[0, 0, 0], mesh=ref,
                   actor="Facade", component=component, materials=[PAINT])
        actors = [dict(obj, name="Facade", instance=0), dict(obj, name="Facade.2", instance=1)]
        if reverse:
            actors.reverse()
            actors[0]["name"], actors[1]["name"] = "Facade", "Facade.2"
        data = dict(version=1, source=dict(project="Port.uproject", map=level, units="cm", up="Z"),
                    actors=actors, materials={PAINT: material}, materialSources={PAINT: graph} if sources else {},
                    meshes={ref: dict(name="Door" + name, source=mesh, file="door.glb",
                                      materials=[PAINT], slots=["Surface"])})
        write(folder / "scene.json", data)
        return folder / "scene.json"

    def convert(self, source, output, previous=None):
        args = ["unreal", "convert", str(source), "--out", output, "--no-build", "--size", "8"]
        if previous:
            args += ["--preserve-materials", str(previous)]
        return self.command(self.root, *args)

    def test_registered_material_and_instance_override(self):
        self.convert(self.bundle("A"), "first")
        previous = self.root / "first"
        Image.new("RGB", (8, 8), (45, 122, 200)).save(previous / "local.png")
        self.command(previous, "material", "local.png", "--name", "Brushed", "--size", "8")
        self.command(previous, "move", "Panel", "--material", "Brushed", "--color", "0.1,0.2,0.3",
                     "--roughness", "0.22", "--metallic", "0.7", "--glow", "0.5", "--at", "12,3,4")
        (previous / "materials/Brushed/ignored.txt").write_text("unreferenced")
        snapshot = tree_hashes(previous)
        result = self.convert(self.bundle("B", rough=.72, label="Renamed", reverse=True), "second", previous)
        self.assertEqual(result["materialReimport"], {"preserved": 2})
        self.assertEqual(snapshot, tree_hashes(previous))
        new = self.root / "second"
        doc = project(new)
        fresh, edited = doc["actors"]
        self.assertNotIn("material", fresh)
        self.assertEqual(edited["material"], "Brushed")
        self.assertEqual(edited["at"], [0, 0, 0])
        self.assertEqual(edited["color"], [.1, .2, .3])
        self.assertEqual((edited["roughness"], edited["metallic"], edited["glow"]), (.22, .7, .5))
        self.assertEqual(doc["materials"], project(previous)["materials"])
        self.assertEqual(doc["unreal"]["materialImport"]["sources"][PAINT]["overrides"]["scalar"]["rough"], .72)
        library = new / "materials/Brushed"
        self.assertFalse((library / "ignored.txt").exists())
        self.assertFalse((new / "local.png").exists())
        for file in library.iterdir():
            self.assertEqual(digest(file), digest(previous / "materials/Brushed" / file.name))
        world, pack, _ = assemble(new, doc, self.root)
        self.assertEqual(len(world.items), 2)
        self.assertTrue(any(item[5:8] == [.22, .7, .5] for item in pack["materials"]))
        self.assertEqual(len(pack["layers"]), 2)

    def test_merge_and_repeated_import(self):
        self.convert(self.bundle("A"), "first")
        old = self.root / "first/assets/DoorA"
        prior = read(old / "asset.json")
        prior["materials"][0][5] = .15
        prior["materials"][0][4] = 1.2
        write(old / "asset.json", prior)
        plane = old / prior["layers"][0]["a"]
        Image.new("RGBA", (8, 8), (71, 3, 251, 255)).save(plane, lossless=True)
        old_digest = digest(plane)
        self.convert(self.bundle("B", rough=.81, metal=.6), "second", "first")
        self.convert(self.bundle("C", rough=.81, metal=.75), "third", "second")
        for project_name, key, metallic, outcome in (
                ("second", "DoorB", .6, "conflict"), ("third", "DoorC", .75, "preserved")):
            root = self.root / project_name
            folder = root / "assets" / key
            info = read(folder / "asset.json")
            self.assertEqual(info["materials"][0][4:7], [1.2, .15, metallic])
            self.assertEqual(digest(folder / info["layers"][0]["a"]), old_digest)
            untouched = project(root)["unreal"]["materialImport"]["assets"][key]["slots"][0]
            self.assertEqual(untouched["values"][5], .81)
            self.assertNotEqual(untouched["planes"]["a"], old_digest)
            note, = read(root / "conversion/report.json")["materialReimport"]["entries"]
            self.assertEqual(note["status"], outcome)
            self.assertEqual(note["source"], PAINT)
            self.assertEqual(set(note["fields"]), {"normalScale", "roughness", "plane a"})

    def test_projector_copy_on_write(self):
        def exported(label, offset):
            source = self.bundle(label)
            data = read(source)
            (source.parent / "glb").mkdir()
            Image.new("RGBA", (8, 8), (255, 255, 255, 255)).save(source.parent / "glb/line.png")
            # A shared object path must keep distinct source graph domains.
            decal = PAINT
            data["decalMaterials"] = {decal: dict(
                name="Stripe", BASE_COLOR=dict(image=dict(uri="line.png"), factor=[1, 1, 1]),
                ROUGHNESS=dict(factor=[.3]))}
            data["decalMaterialSources"] = {decal: dict(
                parent="/Game/StripeParent", overrides={"scalar": {"Rough": .3}},
                properties=dict(BASE_COLOR=dict(status="direct"),
                                NORMAL=dict(status="approximate", reason="No normal projection", node="Mask")))}
            for name in ("StripeA", "StripeB"):
                data["actors"].append(dict(name=name, cls="DecalActor", p=[offset, 0, 0], material=decal,
                                           q=[0, 0, 0, 1], size=[100, 100, 100], s=[1, 1, 1]))
            write(source, data)
            return source

        self.convert(exported("A", 0), "first")
        previous = self.root / "first"
        doc = project(previous)
        decals = doc["projectors"]
        decals["images"].append("local.webp")
        Image.new("RGBA", (8, 8), (0, 20, 200, 255)).save(previous / "decals/local.webp", lossless=True)
        row = decals["entries"][0]["record"]
        row[12], row[15], row[19] = .45, 1, .71
        write(previous / "schwartz.json", doc)
        result = self.convert(exported("B", 25), "second", previous)
        self.assertEqual(result["materialReimport"], {"preserved": 1})
        second = project(self.root / "second")
        self.assertIn(PAINT, second["unreal"]["materialImport"]["decalSources"])
        audit = read(self.root / "second/conversion/report.json")["materialReview"]
        self.assertEqual(audit["sourceCount"], 2)
        self.assertEqual(audit["reviewCount"], 5)
        self.assertEqual(len({item["thumbnail"] for item in audit["records"]}), 2)
        projected, = [r for r in audit["records"] if r["domain"] == "decal"]
        self.assertEqual(projected["source"], PAINT)
        self.assertEqual(projected["reason"], "No normal projection")
        self.assertEqual(projected["preview"], "Projected decal")
        new = second["projectors"]
        active, untouched = (entry["record"] for entry in new["entries"])
        self.assertEqual((active[12], active[19]), (.45, .71))
        self.assertEqual((untouched[12], untouched[19]), (1, .3))
        self.assertNotEqual(active[:12], row[:12])
        self.assertEqual(active[:12], untouched[:12])
        self.assertNotEqual(active[15], untouched[15])
        self.assertEqual(digest(previous / "decals/local.webp"),
                         digest(self.root / "second/decals" / new["images"][active[15]]))

    def test_report_lists_all_gaps_and_renders_inert_thumbnails(self):
        payload = '</script><img src="https://invalid.invalid" onerror="alert(1)">'
        summary = self.convert(self.bundle("A", taint=payload), "first")
        self.assertEqual(summary["materialReview"], {"sourceCount": 1, "reviewCount": 4})
        root = self.root / "first/conversion"
        report = read(root / "report.json")["materialReview"]
        self.assertEqual(report["bindings"][PAINT][0]["slot"], "Surface")
        self.assertEqual(len(report["records"]), 4)
        self.assertEqual(set(report["counts"]), {"baked", "unsupported", "dynamic", "approximate"})
        html = (root / "index.html").read_text()
        self.assertIn('data-key="materials"', html)
        self.assertNotIn(payload, html)
        embedded = json.loads(html.split('id="data">', 1)[1].split("</script>", 1)[0])
        self.assertEqual(embedded["materials"], report["records"])
        self.assertIn(payload, [row["reason"] for row in embedded["materials"]])
        for r in report["records"]:
            self.assertEqual(r["source"], PAINT)
            self.assertRegex(r["thumbnail"], r"^materials/[a-f0-9]{20}\.webp$")
            with Image.open(root / r["thumbnail"]) as thumbnail:
                self.assertEqual(thumbnail.size, (112, 112))
                self.assertGreater(len(thumbnail.getcolors(100000)), 12)

    def test_source_disappeared_or_changed(self):
        self.convert(self.bundle("A"), "first")
        self.command(self.root / "first", "move", "Panel", "--roughness", "0.1")
        for key, options in (("B", dict(component="Other")), ("C", dict(mesh="/Game/Meshes/NewDoor"))):
            output = "converted" + key
            result = self.convert(self.bundle(key, **options), output, "first")
            self.assertEqual(result["materialReimport"], {"skipped": 1})
            self.assertFalse(any("roughness" in row for row in project(self.root / output)["actors"]))

    def test_legacy_and_new_map_fallback(self):
        self.convert(self.bundle("A", sources=False), "first")
        old = project(self.root / "first")
        del old["unreal"]["materialImport"]
        old["actors"][0]["metallic"] = .9
        write(self.root / "first/schwartz.json", old)
        self.convert(self.bundle("B"), "second", "first")
        self.assertEqual(project(self.root / "second")["actors"][0]["metallic"], .9)
        notes = read(self.root / "second/conversion/report.json")["materialReimport"]["notes"]
        self.assertIn("Legacy report", " ".join(notes))
        previous = self.root / "collection"
        (previous / "levels").mkdir(parents=True)
        (self.root / "second").rename(previous / "levels" / "level-0007")
        write(previous / "conversion/report.json", {"maps": [dict(id="level-0007", map=LEVEL)]})
        self.convert(self.bundle("C"), "third", "collection")
        self.assertEqual(project(self.root / "third")["actors"][0]["metallic"], .9)
        self.convert(self.bundle("D", level="/Game/Maps/New"), "fourth", "collection")
        self.assertNotIn("metallic", project(self.root / "fourth")["actors"][0])

    def test_invalid_prior_or_destination_rolls_back(self):
        source = self.bundle("A")
        self.convert(source, "first")
        snapshot = tree_hashes(self.root / "first")
        for target in ("first", "first/inside"):
            with self.assertRaises(ValueError):
                self.convert(source, target, "first")
        with self.assertRaisesRegex(ValueError, "same Unreal"):
            self.convert(self.bundle("B", level="/Game/Other"), "second", "first")
        self.assertEqual(snapshot, tree_hashes(self.root / "first"))
        self.assertFalse((self.root / "second").exists())
        outside = self.root / "blocked.png"
        Image.new("RGB", (8, 8), "red").save(outside)
        path = self.root / "first/assets/DoorA/a0.webp"
        path.unlink()
        path.symlink_to(outside)
        with self.assertRaisesRegex(ValueError, "outside|Symbolic"):
            self.convert(source, "third", "first")
        self.assertFalse((self.root / "third").exists())

    def test_mcp_surface(self):
        parser = self.registry["unreal convert"]
        option, = [a for a in parser._actions if a.dest == "preserve_materials"]
        self.assertEqual(option.option_strings, ["--preserve-materials"])
        self.assertIsNone(option.default)

    @unittest.skipUnless(find_spec("mcp"), "Optional MCP dependencies unavailable")
    def test_stdio_reimport(self):
        from mcp import ClientSession, StdioServerParameters
        from mcp.client.stdio import stdio_client

        self.bundle("A")
        self.bundle("B", label="New")
        engine = Path(__file__).resolve().parents[1]
        params = StdioServerParameters(command=str(engine / "schwartz"),
                                       args=["mcp", "--project", str(self.root)], cwd=engine, env=dict(os.environ))

        async def exercise():
            async with stdio_client(params) as streams, ClientSession(*streams) as client:
                await client.initialize()
                initial = dict(source="A/scene.json", out="first", build=False, size=8)
                create = await client.call_tool("schwartz_unreal_convert", initial)
                self.assertFalse(create.isError, create.content)
                edit = await client.call_tool("schwartz_move", dict(project="first", name="Panel", metallic=.42))
                self.assertFalse(edit.isError, edit.content)
                updated = dict(initial, source="B/scene.json", out="second", preserve_materials="first")
                result = await client.call_tool("schwartz_unreal_convert", updated)
                self.assertFalse(result.isError, result.content)
                self.assertEqual(result.structuredContent["materialReimport"], {"preserved": 1})
                self.assertEqual(project(self.root / "second")["actors"][0]["metallic"], .42)
                blocked = await client.call_tool("schwartz_unreal_convert",
                                                 dict(updated, out="third", preserve_materials=".."))
                self.assertTrue(blocked.isError)
                self.assertFalse((self.root / "third").exists())

        asyncio.run(exercise())


if __name__ == "__main__":
    unittest.main()
