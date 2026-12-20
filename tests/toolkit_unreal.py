"""Run the offline half of an Unreal conversion without an editor installation."""

import argparse
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
from scipy.spatial.transform import Rotation

from tools.agent.project import read, write
from tools.agent.scene import assemble, mirror_x
from tools.agent.unreal import transform, unreal
from tools.surface_cook import rotation, direction

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


class Conversion(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.source = self.root / "Export" / "scene.json"
        self.model = self.source.parent / "glb" / "frame.glb"
        self.model.parent.mkdir(parents=True)
        textured_glb(self.model)
        mesh = dict(
            name="Frame",
            label="Frame Panel",
            cls="StaticMeshActor",
            p=[100, 200, 300],
            mesh="/Game/Frame",
        )
        self.data = dict(
            version=1,
            source=dict(
                project="Yard.uproject", map="/Game/Loading", engine="5.9", units="cm", up="Z"
            ),
            actors=[
                mesh,
                dict(mesh, name="Other", s=[-1, 2, 1]),
                dict(name="Entry", cls="PlayerStart", p=[0, 0, 100]),
                dict(
                    name="Lens",
                    cls="CineCameraActor",
                    p=[0, 400, 300],
                    forward=[0, -1, 0],
                    settings=dict(field_of_view=90, aspect_ratio=2),
                ),
                dict(
                    name="Key",
                    cls="PointLight",
                    p=[0, 200, 300],
                    settings=dict(
                        intensity=4, light_color=[0, 255, 255, 255], attenuation_radius=600
                    ),
                ),
                dict(name="VFX", cls="NiagaraActor", p=[0, 0, 0]),
            ],
            meshes={"/Game/Frame": dict(name="frame", file="glb/frame.glb")},
        )
        write(self.source, self.data)
        self.opts = argparse.Namespace(
            sub="convert",
            source="Export/scene.json",
            out="Port",
            size=8,
            camera="Lens",
            map=None,
            preview=False,
            build=False,
        )

    def test_convert(self):
        result = unreal(self.root, self.opts, self.root)
        dest = self.root / "Port"
        self.assertEqual(
            result["stats"],
            dict(
                actors=4,
                meshes=2,
                assets=1,
                triangles=2,
                materials=1,
                textures=1,
                lights=1,
                cameras=1,
                spawns=1,
                skipped=1,
            ),
        )
        self.assertEqual(result["unsupported"], {"NiagaraActor": 1})
        self.assertTrue(Path(result["gallery"]).is_file())
        scene = read(dest / "schwartz.json")
        a, b, spawn, light = scene["actors"]
        self.assertEqual(a["at"], [1, 3, 2])
        self.assertEqual(spawn["asset"], "spawn")
        self.assertEqual(light["range"], 6)
        self.assertNotEqual(a["name"], b["name"])
        self.assertEqual(b["scale"], [1, 1, 2])
        self.assertTrue(b["mirror_x"])
        self.assertEqual(scene["camera"]["target"], [0, 3, -2])
        self.assertAlmostEqual(scene["camera"]["fov"], 53.130102, places=5)
        world, _, _ = assemble(dest, scene, self.root)
        first, second = world.meshes.values()
        self.assertTrue(np.allclose(second[1][:, 0], -first[1][:, 0]))
        self.assertTrue(np.array_equal(first[2], second[2][:, ::-1]))
        back, faces = mirror_x(second[1], second[2])
        self.assertTrue(np.allclose(first[1], back, atol=1e-5))
        self.assertTrue(np.array_equal(first[2], faces))
        with self.assertRaisesRegex(ValueError, "already exists"):
            unreal(self.root, self.opts)

    def test_texture_layer_reuse(self):
        self.data["meshes"]["/Game/Second"] = self.data["meshes"]["/Game/Frame"]
        self.data["actors"][1]["mesh"] = "/Game/Second"
        write(self.source, self.data)
        result = unreal(self.root, self.opts)
        self.assertEqual(result["stats"]["materials"], 2)
        self.assertEqual(result["stats"]["textures"], 1)

    def test_open_cli_build(self):
        self.opts.build = True
        self.opts.open = True
        with (
            patch("tools.agent.packager.build", return_value=dict(bytes=10)),
            patch("webbrowser.open", return_value=True) as launch,
        ):
            result = unreal(self.root, self.opts)
            self.assertTrue(result["opened"])
            launch.assert_called_once_with((self.root / "Port" / "dist" / "index.html").as_uri())

    def test_all_reflections(self):
        q = Rotation.from_euler("XYZ", [0.4, 0.8, -0.25]).as_quat()
        for scale in np.ndindex(2, 2, 2):
            s = (np.array(scale) * 2 - 1) * [1.2, 2.4, 0.3]
            t = transform(dict(p=[0, 0, 0], q=q, s=s))
            x, y, z = t["rotation"]
            basis = Rotation.from_euler("YXZ", [y, x, z], degrees=True).as_matrix()
            factor = [-1 if t.get("mirror_x") else 1, 1, 1]
            np.testing.assert_allclose(
                basis * t["scale"] * factor, rotation(q) * direction(s), atol=1e-6
            )

    def test_no_partial_output(self):
        self.opts.camera = "Unknown"
        with self.assertRaisesRegex(ValueError, "camera"):
            unreal(self.root, self.opts)
        self.opts.camera = None
        self.data["meshes"]["/Game/Frame"]["file"] = "../outside.glb"
        write(self.source, self.data)
        with self.assertRaisesRegex(ValueError, "outside"):
            unreal(self.root, self.opts)
        self.assertFalse((self.root / "Port").exists())

    def test_editor_requires_trusted_mcp(self):
        source = self.source.parent / "Yard.uproject"
        write(source, {})
        self.opts.source = str(source)
        with patch.dict(os.environ, {"SCHWARTZ_MCP_UE": "0"}):
            with self.assertRaisesRegex(ValueError, "SCHWARTZ_MCP_UE"):
                unreal(self.root, self.opts, self.root)


if __name__ == "__main__":
    unittest.main()
