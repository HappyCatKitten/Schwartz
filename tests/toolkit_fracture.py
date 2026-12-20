"""Portable fracture checks. Set SCHWARTZ_FRACTURE_SCENE for a live ShardLab bundle."""

import json
import math
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.unreal_fracture import bonds, box, glb, hierarchy, rotate


class Fracture(unittest.TestCase):
    def test_graph(self):
        points = {0: [0, 0, 0], 1: [0, 0, 10], 2: [0, 0, 20], 3: [0, 0, 30]}
        shards = {
            "parents": [4, 4, 5, 5, 6, 6, -1],
            "edges": [[0, 1], [1, 0], [4, 5], [2, 3]],
        }
        self.assertEqual(
            list(bonds(shards, points)),
            [(0, 1, 1, False), (1, 2, 0, False), (2, 3, 1, False)],
        )
        del shards["edges"]
        self.assertEqual(
            list(bonds(shards, points)),
            [(0, 1, 1, True), (1, 2, 0, True), (2, 3, 1, True)],
        )
        self.assertEqual(
            list(bonds({"parents": [4, 4, 5, 5, -1, -1]}, points)),
            [(0, 1, 0, True), (2, 3, 0, True)],
        )
        with self.assertRaises(ValueError):
            hierarchy([1, 0], 0)

    def test_mesh(self):
        verts, faces = box([-1, -2, -3], [1, 2, 3])
        faces[1][3] = 4
        payload, slots = glb({"vertices": verts, "faces": faces})
        self.assertEqual(slots, [0, 4])
        magic, version, size, header, tag = struct.unpack_from("<4sIII4s", payload)
        self.assertEqual(
            (magic, version, size, tag), (b"glTF", 2, len(payload), b"JSON")
        )
        doc = json.loads(payload[20 : 20 + header])
        self.assertEqual(doc["accessors"][0]["max"], [0.01, 0.03, 0.02])
        self.assertEqual([a["count"] for a in doc["accessors"][-2:]], [33, 3])
        faces[2][1] = -1
        with self.assertRaises(ValueError):
            glb({"vertices": verts, "faces": faces})
        x, y, z = rotate([0, 0, math.sqrt(0.5), math.sqrt(0.5)], [1, 0, 0])
        self.assertAlmostEqual(x, 0)
        self.assertAlmostEqual(y, 1)
        self.assertAlmostEqual(z, 0)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_FRACTURE_SCENE"), "Needs a ShardLab scene.json"
    )
    def test_live_shards(self):
        from tools.agent.unreal import convert_scene

        path = Path(os.environ["SCHWARTZ_FRACTURE_SCENE"]).resolve()
        source = json.loads(path.read_text())
        self.assertEqual(len(source["actors"]), 3)
        self.assertEqual(source["fractures"][0]["geometry"], "authored")
        self.assertEqual(source["fractures"][0]["anchors"], [0])
        self.assertEqual(len(source["constraints"]), 2)
        self.assertEqual(len(source["meshes"]), 1)
        self.assertEqual([a["p"][2] for a in source["actors"]], [5, 65, 125])
        self.assertTrue(all(a["physics"]["gravity"] for a in source["actors"]))
        self.assertGreater(source["actors"][1]["physics"]["mass_kg"], 0)
        self.assertAlmostEqual(source["constraints"][0]["p"][2], 65)
        self.assertEqual(
            [row["physics"]["simulate"] for row in source["actors"]],
            [False, True, True],
        )
        self.assertEqual({m["triangles"] for m in source["meshes"].values()}, {8})
        self.assertNotIn("GeometryCollectionActor", source["unsupported"])
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "game"
            convert_scene(path, root, size=64)
            doc = json.loads((root / "schwartz.json").read_text())
            self.assertEqual(len(doc["chaos"]["joints"]), 2)
            self.assertEqual(len(doc["actors"]), 3)
            threshold = source["fractures"][0]["damage_threshold"][0]
            self.assertAlmostEqual(
                doc["chaos"]["joints"][0]["break_force"], threshold * 0.01
            )

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_FRACTURE_PROXY"), "Needs a proxy-only ShardLab bundle"
    )
    def test_proxy(self):
        path = Path(os.environ["SCHWARTZ_FRACTURE_PROXY"]).resolve()
        source = json.loads(path.read_text())
        record = source["fractures"][0]
        self.assertEqual(record["geometry"], "box-proxy")
        self.assertTrue(record["inferred_edges"])
        self.assertEqual(record["anchors"], [])
        self.assertEqual(record["pieces"], 3)
        self.assertEqual(record["welds"], 2)
        self.assertEqual({m["triangles"] for m in source["meshes"].values()}, {12})
        self.assertTrue(any("box proxies" in w for w in source["warnings"]))


if __name__ == "__main__":
    unittest.main()
