"""Run with python3 tests/toolkit_assets.py. Set BLENDER_BIN to test both Blender bridges."""

from io import BytesIO
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.assets import generate_material, import_asset, optimise_asset


def textured_glb(path, **override):
    """Nested reflected node, interleaved vertices and one glTF material."""
    stream = BytesIO()
    Image.new("RGBA", (4, 4), (37, 127, 219, 47)).save(stream, "PNG")
    pixels = stream.getvalue()
    coords = np.array([[0, 0, 0, 0, 0], [1, 0, 0, 1, 0], [0, 1, 0, 0, 1]], "<f4")
    data = coords.tobytes() + pixels
    tex = {"index": 0}
    pbr = dict(
        baseColorTexture=tex,
        metallicRoughnessTexture=tex,
        metallicFactor=0.75,
        roughnessFactor=0.125,
    )
    doc = dict(
        asset={"version": "2.0"},
        scenes=[{"nodes": [0]}],
        nodes=[
            dict(name="root", children=[1], translation=[3, 0, 0]),
            dict(name="leaf", mesh=0, scale=[-2, 1, 1]),
        ],
        meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, TEXCOORD_0=1), material=0)])],
        materials=[
            dict(
                name="Paint",
                pbrMetallicRoughness=pbr,
                alphaMode="MASK",
                alphaCutoff=0.25,
                normalTexture=tex,
                occlusionTexture=tex,
                emissiveTexture=tex,
                emissiveFactor=[0.5, 0.5, 0.5],
            )
        ],
        textures=[dict(source=0)],
        images=[dict(bufferView=1, mimeType="image/png")],
        buffers=[dict(byteLength=len(data))],
        bufferViews=[
            dict(buffer=0, byteLength=60, byteStride=20),
            dict(buffer=0, byteOffset=60, byteLength=len(pixels)),
        ],
        accessors=[
            dict(bufferView=0, componentType=5126, count=3, type="VEC3"),
            dict(bufferView=0, byteOffset=12, componentType=5126, count=3, type="VEC2"),
        ],
    )
    doc.update(override)
    meta = json.dumps(doc).encode()
    meta += b" " * (-len(meta) % 4)
    data += b"\0" * (-len(data) % 4)
    path.write_bytes(
        struct.pack("<4sIII4s", b"glTF", 2, 28 + len(meta) + len(data), len(meta), b"JSON")
        + meta
        + struct.pack("<I4s", len(data), b"BIN\0")
        + data
    )


class Assets(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.src, self.dest, self.opt = (self.root / p for p in ("src", "asset", "lod"))
        for folder in (self.src, self.dest, self.opt):
            folder.mkdir()

    def test_textured_glb(self):
        path = self.src / "paint.glb"
        textured_glb(path)
        doc = import_asset(path, self.dest, size=8)
        self.assertEqual(doc["nodes"][1]["parent"], 0)
        self.assertEqual(doc["bounds"], [[1, 0, 0], [3, 1, 0]])
        self.assertEqual(doc["material_names"], ["Paint"])
        self.assertEqual(doc["materials"][0][5:10], [0.125, 0.75, 0.5, 1, 0.25])
        for key, rgba in zip("abc", [(37, 127, 219, 37), (37, 127, 127, 219), (37, 127, 219, 47)]):
            with Image.open(self.dest / doc["layers"][0][key]) as image:
                self.assertEqual(image.size, (8, 8))
                self.assertEqual(image.getpixel((1, 1)), rgba)
        with np.load(self.dest / doc["meshes"][0]["file"]) as primitive:
            v, tri = primitive["v"], primitive["ix"]
            self.assertEqual(v.shape, (3, 12))
            self.assertEqual(tri.tolist(), [[2, 1, 0]])
            np.testing.assert_allclose(v[:, 3:6], [[0, 0, 1]] * 3)
            np.testing.assert_allclose(v[:, 11], 32)
            self.assertTrue((v[:, 10] < 0).all())

    def test_obj_mtl_with_negative_indices(self):
        Image.new("RGBA", (3, 3), (12, 34, 56, 240)).save(self.src / "blue paint.png")
        (self.src / "parts.mtl").write_text("newmtl Blue\nPm .3\nPr .85\nmap_Kd blue paint.png\n")
        path = self.src / "vehicle.obj"
        path.write_text(
            "mtllib parts.mtl\no Chassis\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n"
            "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl Blue\nf -4/1 -3/2 -2/3 -1/4\n"
        )
        doc = import_asset(path, self.dest, size=8)
        self.assertEqual(doc["triangles"], 2)
        self.assertEqual(doc["materials"][0][5:7], [0.85, 0.3])
        self.assertEqual(doc["meshes"][0]["name"], "Chassis")
        with np.load(self.dest / "mesh0.npz") as mesh:
            np.testing.assert_allclose(mesh["v"][:, 6:8], [[0, 1], [1, 1], [1, 0], [0, 0]])
        lod = optimise_asset(self.dest, self.opt, ratio=0.2, size=4)
        self.assertEqual(lod["texture_size"], 4)
        self.assertTrue(lod["warnings"])
        with Image.open(self.opt / "a0.webp") as image:
            self.assertEqual(image.convert("RGB").getpixel((0, 0)), (12, 34, 56))

    def test_escape_rejected(self):
        (self.root / "protected").write_bytes(b"Outside")
        path = self.src / "deny.obj"
        path.write_text("mtllib ../protected")
        with self.assertRaisesRegex(ValueError, "outside"):
            import_asset(path, self.dest)
        path.write_text("mtllib allowed.mtl")
        (self.src / "allowed.mtl").write_text("newmtl X\nmap_Kd ../protected")
        with self.assertRaisesRegex(ValueError, "outside"):
            import_asset(path, self.dest)
        path = self.src / "deny.glb"
        textured_glb(path, images=[dict(uri="%2E%2E%2Fprotected")])
        with self.assertRaisesRegex(ValueError, "outside"):
            import_asset(path, self.dest)

    def test_invalid_bounds_and_transforms(self):
        path = self.src / "bad.glb"
        textured_glb(path, bufferViews=[dict(buffer=0, byteLength=2**31)])
        with self.assertRaisesRegex(ValueError, "buffer view"):
            import_asset(path, self.dest)
        textured_glb(
            path,
            accessors=[dict(bufferView=0, componentType=5126, count=3, type="VEC3", byteOffset=-1)],
        )
        with self.assertRaisesRegex(ValueError, "accessor"):
            import_asset(path, self.dest)
        textured_glb(path, nodes=[dict(children=[0])])
        with self.assertRaisesRegex(ValueError, "cyclic"):
            import_asset(path, self.dest)
        path = self.src / "bad.obj"
        path.write_text("v 1 2 3\nf 1 2 3")
        with self.assertRaisesRegex(ValueError, "index"):
            import_asset(path, self.dest)
        path.write_text("v nan 2 3\nv 0 0 0\nv 3 2 1\nf 1 2 3")
        with self.assertRaisesRegex(ValueError, "finite"):
            import_asset(path, self.dest)

    def test_material(self):
        source = self.src / "detail.png"
        Image.fromarray(np.tile(np.arange(16, dtype=np.uint8) * 17, (16, 1))).save(source)
        doc = generate_material(source, self.dest, size=16, metallic=0, roughness=0.35, strength=3)
        self.assertEqual(doc, json.loads((self.dest / "material.json").read_text()))
        with Image.open(self.dest / "normal.png") as im:
            self.assertGreater(np.ptp(np.asarray(im)[..., 0]), 10)
            nx, ny, _ = im.getpixel((7, 7))
        with Image.open(self.dest / "orm.png") as im:
            self.assertTrue((np.asarray(im)[..., -1] == 0).all())
            self.assertGreater(np.ptp(np.asarray(im)[..., 0]), 0)
            _, rough, _ = im.getpixel((7, 7))
        with Image.open(self.dest / "b0.webp") as im:
            self.assertEqual(im.getpixel((7, 7)), (nx, ny, rough, 0))
        for kw in [dict(metallic=4), dict(strength=float("nan")), dict(size=0)]:
            with self.assertRaises(ValueError):
                generate_material(source, self.dest, **kw)

    def test_decimation(self):
        n = 20
        source = self.src / "sheet.obj"
        with source.open("w") as f:
            for y in range(n):
                for x in range(n):
                    f.write(f"v {x} {y} 0\nvt {x / n} {y / n}\n")
            for y in range(n - 1):
                for x in range(n - 1):
                    i = 1 + x + y * n
                    f.write(
                        "f " + " ".join(f"{j}/{j}" for j in (i, i + 1, i + 1 + n, i + n)) + "\n"
                    )
        original = import_asset(source, self.dest)
        lod = optimise_asset(self.dest, self.opt, ratio=0.6)
        self.assertEqual(json.loads((self.dest / "asset.json").read_text()), original)
        self.assertLess(lod["triangles"], original["triangles"] * 0.8)
        self.assertEqual(lod["bounds"], original["bounds"])
        with np.load(self.opt / "mesh0.npz") as mesh:
            v, ix = mesh["v"], mesh["ix"]
            self.assertTrue(np.isfinite(v).all())
            self.assertLess(ix.max(), len(v))
            self.assertTrue((v[:, 11] == 32).all())
            self.assertTrue((v[:, 6:8] >= 0).all() and (v[:, 6:8] <= 1).all())

    @unittest.skipUnless(
        os.getenv("BLENDER_BIN"), "Set BLENDER_BIN to run Blender conversion checks"
    )
    def test_blender_and_fbx(self):
        script = self.src / "fixture.py"
        script.write_text("""
import bpy
import sys
from pathlib import Path
dest = Path(sys.argv[-1])
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2, location=(3, 0, 1))
bpy.context.object.name='Signal-Box'
bpy.ops.wm.save_as_mainfile(filepath=str(dest/'cube.blend'))
bpy.ops.export_scene.fbx(filepath=str(dest/'cube.fbx'))
""")
        subprocess.run(
            [
                os.environ["BLENDER_BIN"],
                "--background",
                "--factory-startup",
                "--offline-mode",
                "--disable-autoexec",
                "--python-exit-code",
                "1",
                "--python",
                str(script),
                "--",
                str(self.src),
            ],
            check=True,
            stdout=subprocess.PIPE,
            timeout=90,
        )
        for ext, dest in [("fbx", self.dest), ("blend", self.opt)]:
            doc = import_asset(self.src / f"cube.{ext}", dest, size=8)
            self.assertEqual(doc["triangles"], 12)
            self.assertEqual(doc["nodes"][0]["name"], "Signal-Box")
            np.testing.assert_allclose(
                doc["bounds"], [[2.0, 0.0, -1.0], [4.0, 2.0, 1.0]], atol=1e-4
            )


if __name__ == "__main__":
    unittest.main()
