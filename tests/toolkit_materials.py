"""Offline Unreal material and projection integration checks. No editor or GPU."""

from collections import Counter
import json
from pathlib import Path
import tempfile
import unittest

import numpy as np
from PIL import Image

from tools.agent.assets import import_asset, optimise_asset
from tools.agent.packager import scene_id
from tools.agent.project import read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene
from tools.agent.unreal_decals import convert_projectors, matrix, paint

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


class MaterialImport(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name).resolve()
        self.project = self.folder / "result"
        self.model = self.folder / "glb" / "frame.glb"
        self.model.parent.mkdir()
        self.image = self.model.parent / "ink.png"
        Image.new("RGBA", (8, 8), (128, 192, 0, 64)).save(self.image)
        self.source = self.folder / "scene.json"
        self.row = dict(name="Decal", label="Lettering", cls="DecalActor", order=1, material="Sign",
                        p=[0, 0, 0], q=[0, 0, 0, 1], size=[500, 300, 180], s=[1, 1, 1])
        self.base = dict(image=dict(uri="ink.png"), factor=[1, .6, .25], channel="RGB")
        self.data = dict(
            version=1, source=dict(project="source", engine="ue", map="M", up="Z", units="cm"),
            actors=[dict(name="Plane", cls="StaticMeshActor", mesh="Frame", p=[0, 0, 0]),
                    self.row, dict(self.row, name="Ground", order=-1),
                    dict(self.row, name="NoDraw", visible=False)],
            meshes=dict(Frame=dict(file="glb/frame.glb")),
            decalMaterials=dict(Sign={"BASE_COLOR": self.base, "OPACITY": dict(
                self.base, channel="A", factor=[1, 1, 1])}),
            textureSources={"ink.png": dict(srgb=True)},
        )

    def convert(self):
        write(self.source, self.data)
        report = convert_scene(self.source, self.project, size=8)
        doc = read(self.project / "schwartz.json")
        dest = self.folder / "pack"
        dest.mkdir()
        return report, doc, assemble(self.project, doc, dest)

    def test_projector_orientation_and_sorting(self):
        textured_glb(self.model)
        report, doc, (_, pack, _) = self.convert()
        self.assertEqual(report["stats"]["projectors"], 2)
        self.assertEqual(report["stats"]["decalImages"], 1)
        self.assertEqual([x["source"] for x in doc["projectors"]["entries"]], ["Ground", "Decal"])
        self.assertEqual(pack["instances"], [dict(id=1, refs=[0, 1])])
        self.assertEqual(pack["decals"][0][12:16], [1, .6, .25, 0])
        self.assertEqual(pack["decals"][0][20:22], [4, 1])
        proj = np.array(matrix(self.row)).reshape(3, 4)
        np.testing.assert_allclose(proj @ [5, 1.8, 3, 1], [1, 1, -1])
        with self.assertRaises(ValueError):
            matrix(dict(self.row, s=[0, 1, 1]))
        old = scene_id(self.project, doc)
        Image.new("RGBA", (8, 8), "cyan").save(self.project / "decals" / "d0.webp")
        self.assertNotEqual(scene_id(self.project, doc), old)

    def test_channels_and_filtered_opacity(self):
        ink = paint(self.image, 4, "G", "A", 1, True).getpixel((1, 1))
        self.assertEqual(ink[3], 64)
        self.assertEqual(ink[:3], (102, 102, 102))
        self.assertEqual(paint(self.image, 4, "RGB", "R", 1, True).getpixel((0, 0))[3], 55)
        self.assertEqual(paint(self.image, 4, "RGB", "R", .5, False).getpixel((0, 0))[3], 64)

    def test_unsupported_projector_is_named(self):
        self.base["image"]["uri"] = "../ink.png"
        self.project.mkdir()
        issues, skipped = [], Counter()
        self.assertIsNone(convert_projectors(self.data, self.source, self.project, 8, issues, skipped))
        self.assertEqual(skipped["Unsupported projector"], 2)
        self.assertIn("Decal skipped projector Sign", issues[-1])

    def test_constant_glass_uses_transmission(self):
        surface = dict(name="Window", alphaMode="BLEND", doubleSided=True,
                       extras=dict(schwartzGlassIOR=1.52),
                       pbrMetallicRoughness=dict(baseColorFactor=[.1, .2, .3, .6], roughnessFactor=.22))
        textured_glb(self.model, materials=[surface])
        _, _, (world, _, scene) = self.convert()
        self.assertTrue(scene["transmission"])
        row = world.items[0]
        self.assertTrue(int(row[2]) & 1024)
        np.testing.assert_allclose(row[15:19], [.22, .6, 1.52, -1])
        self.assertGreaterEqual(row[27], .05)

    def test_paint_mask_and_emission(self):
        texture = dict(index=0)
        extras = {"schwartzSineHz": 1, "schwartzBaseProduct": dict(
            multiplierTexture=texture, channel="G", srgb=True)}
        surface = dict(name="Flashing stripe", emissiveFactor=[.125, .25, 0], extras=extras,
                       pbrMetallicRoughness=dict(baseColorTexture=texture))
        textured_glb(self.model, materials=[surface])
        self.project.mkdir()
        data = import_asset(self.model, self.project, size=4)
        self.assertEqual(data["materials"][0][7:9], [.25, 10])
        with Image.open(self.project / "c0.webp") as c:
            self.assertEqual(c.getpixel((0, 0)), (188, 255, 0, 54))

    def test_authoring_uv_preserved_outside_game_vertex(self):
        attrs = dict(POSITION=0, TEXCOORD_0=1, TEXCOORD_2=1, TEXCOORD_3=1)
        textured_glb(self.model, meshes=[dict(primitives=[dict(attributes=attrs, material=0)])])
        self.project.mkdir()
        import_asset(self.model, self.project, size=4)
        lod = self.folder / "lod"
        lod.mkdir()
        optimise_asset(self.project, lod, ratio=1, size=4)
        for folder in (self.project, lod):
            with np.load(folder / "mesh0.npz", allow_pickle=False) as data:
                self.assertEqual(data["v"].shape[1], 12)
                for k in ("TEXCOORD_2", "TEXCOORD_3"):
                    np.testing.assert_array_equal(data[k], data["v"][:, 6:8])


if __name__ == "__main__":
    unittest.main()
