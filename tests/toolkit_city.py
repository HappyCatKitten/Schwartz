"""Exercise the city cooker, overlapping regional exports and MCP workspace guards."""

import gzip
from io import BytesIO
from pathlib import Path
import struct
import tempfile
import unittest
import zlib

import numpy as np

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb

from tools.agent import cli
from tools.agent.city_cook import Cook
from tools.agent.project import read, write


def unpack(archive, record):
    offset, length, decoded, crc = struct.unpack_from("<QIII", record)
    raw = gzip.decompress(archive[offset:offset+length])
    if len(raw) != decoded or zlib.crc32(raw) != crc:
        raise AssertionError("City page integrity failure")
    return raw


class CookedCity(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.workspace = Path(temp.name).resolve()
        self.root = self.workspace / "Workspace"
        self.root.mkdir()
        self.source = self.root / "Region"
        self.dest = self.root / "Player"
        self.mesh = dict(name="Wall", actor="Shop", component="Front", instance=0,
                         cls="StaticMeshActor", p=[0, 0, 0], mesh="/Game/Panel")
        self.info = dict(project="Arcade", map="/Game/Arcade", engine="5.9", units="cm", up="Z")
        self.parser, _ = cli.command_tree()

    def district(self, name, actors, source=None):
        folder = self.source / name
        folder.mkdir(parents=True, exist_ok=True)
        textured_glb(folder / "panel.glb")
        data = dict(version=1, source=source or self.info, actors=actors,
                    meshes={"/Game/Panel": dict(file="panel.glb")})
        write(folder / "scene.json", data)
        return folder / "scene.json"

    def run_cook(self, *args, source="Region", out="Player", success=True):
        opts = self.parser.parse_args(["unreal", "city", source, "--out", out,
                                       "--size", "8", "--pitch", "40", "--no-build", *args])
        result, code = cli.execute(self.root, opts, self.root)
        self.assertEqual((result["ok"], code), (success, 0 if success else 2), result)
        self.assertFalse(list(self.root.glob(".city-*")))
        return result

    def test_merge_and_verify_complete_archive(self):
        a = self.mesh
        b = dict(a, instance=1, p=[12000, 0, 0])
        mirrored = dict(a, component="Back", s=[-1, 1, 1])
        self.district("south", [a, b, dict(a, visible=False)])
        self.district("north", [dict(a, name="Wall.17"), mirrored])
        result = self.run_cook()
        self.assertEqual(result["overlap_removed"], 1)
        self.assertEqual(result["imports_reused"], 1)
        self.assertEqual(result["instances"], 3)
        self.assertEqual(result["triangles"], 3)
        self.assertEqual(result["meshes"], 2)
        self.assertEqual(result["texture_layers"], 1)
        self.assertEqual(result["skipped"], {"Hidden": 1})
        self.assertGreaterEqual(result["cells"], 2)
        path = self.dest / "city.sccity"
        data = path.read_bytes()
        self.assertEqual(data[:8], b"SCCITY\0\1")
        self.assertEqual(len(data), result["bytes"])
        self.assertEqual(read(self.dest / "report.json")["exports"], 2)
        self.assertFalse((self.dest / "engine.mjs").exists())
        directory = unpack(data, data[8:28])
        magic, side, layers, _, meshes, cells, level = struct.unpack_from("<8s6I", directory)
        self.assertEqual((magic, side, layers, meshes), (b"SCDIR\0\0\1", 8, 1, 2))
        self.assertEqual(len(directory), result["directory_bytes"])
        self.assertEqual(32 + struct.unpack_from("<I", data, 16)[0], result["bootstrap_bytes"])
        n = layers + meshes + cells
        pages = [unpack(data, directory[32 + level + i*20:]) for i in range(n)]
        self.assertEqual(len(pages[0]), 3 * 4 * (64 + 16 + 4 + 1))
        self.assertTrue(all(p.startswith(b"SCWORLD\1") for p in pages[1:3]))
        self.assertEqual(sum(map(len, pages[3:])), 64 * result["instances"])
        self.run_cook(out="Repeat")
        self.assertEqual(data, (self.root / "Repeat/city.sccity").read_bytes())
        self.run_cook(success=False)
        self.assertEqual(data, path.read_bytes())

    def test_conflicting_component_and_different_maps_do_not_publish(self):
        self.district("a", [self.mesh])
        self.district("b", [dict(self.mesh, p=[200, 300, 400])])
        self.assertIn("disagree", self.run_cook(success=False)["error"])
        self.district("b", [self.mesh], dict(self.info, map="/Game/Another"))
        self.assertIn("same project", self.run_cook(success=False)["error"])
        self.assertFalse(self.dest.exists())

    def test_paths_and_non_mesh_exports(self):
        source = self.district("q", [self.mesh])
        self.run_cook("--size", "3", success=False)
        self.run_cook("--pitch", "0", success=False)
        self.run_cook(out="../outside", success=False)
        self.run_cook(source="../", success=False)
        self.assertFalse((self.workspace / "outside").exists())
        outside = self.workspace / "external"
        outside.mkdir()
        (self.root / "escape").symlink_to(outside, target_is_directory=True)
        self.run_cook(out="escape/test", success=False)
        self.assertEqual(list(outside.iterdir()), [])
        doc = read(source)
        doc["meshes"]["/Game/Panel"]["file"] = "../panel.glb"
        write(source, doc)
        self.run_cook(success=False)
        self.district("q", [dict(self.mesh, mesh=None, cls="PointLight")])
        self.assertIn("No visible", self.run_cook(success=False)["error"])
        self.assertFalse(self.dest.exists())

    def test_dense_block_splits_at_placement_limit(self):
        stream = BytesIO()
        cook = Cook(stream, self.root / "scratch.db", size=8, pitch=200)
        try:
            mat = cook.material([1, 1, 1, -1, 1, .6, 0, 0, 0, 0, 1, 1])
            v = np.zeros((3, 12), dtype="<f4")
            v[1, 0] = v[2, 1] = v[:, 5] = 1.
            v[:, 11] = 32
            model = cook.model(v, [[0, 1, 2]], [mat])
            for i in range(4097):
                cook.place(model, [2, 0, 1 + .01*i])
            info = cook.finish()
            self.assertEqual((info["cells"], info["meshes"], info["instances"]), (2, 1, 4097))
            self.assertLessEqual(info["proxies"], 24)
        finally:
            cook.close()


if __name__ == "__main__":
    unittest.main()
