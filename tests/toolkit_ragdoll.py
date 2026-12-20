"""Physics Asset segmentation, constraints and optional editor round-trip."""

import json
import math
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_ragdoll as rig
from tools.agent.unreal_chaos_export import call, prop


def sample():
    bone = {
        "shape": "capsule",
        "bounds": False,
        "half": [5, 5, 9],
        "mass_kg": 1.5,
        "gravity": True,
        "simulate": True,
        "linear_damping": 0.2,
        "angular_damping": 0.1,
        "q": [0, 0, 0, 1],
        "s": [1, 1, 1],
    }
    return {
        "source": "/Game/PH_Test",
        "bodies": [
            {**bone, "bone": "arm", "p": [0, 0, 0], "simulate": False},
            {**bone, "bone": "hand", "p": [10, 0, 0]},
        ],
        "joints": [
            {
                "a": 0,
                "b": 1,
                "translated": False,
                "p": [5, 0, 0],
                "frame_x": [1, 0, 0],
                "frame_y": [0, 1, 0],
                "angular_limits": [12, 30, 0],
                "disable_collision": True,
                "break_torque": 12000,
            }
        ],
        "excluded": [[0, 1]],
        "sections": [
            {
                "slot": 4,
                "vertices": [
                    [0, 0, 0, 0, 0, 1, 0, 0, 0, 100],
                    [10, 0, 0, 0, 0, 1, 1, 0, 0, 48, 1, 52],
                    [0, 10, 0, 0, 0, 1, 0, 1, 0, 42, 1, 58],
                    [10, 10, 0, 0, 0, 1, 1, 1, 1, 100],
                ],
                "indices": [0, 1, 2, 1, 2, 3],
            }
        ],
    }


class SkeletalPhysics(unittest.TestCase):
    def test_faces_keep_material_and_follow_dominant_body(self):
        parts, missing = rig.segment(sample())
        self.assertEqual(missing, 0)
        self.assertEqual([p["faces"] for p in parts], [[[0, 1, 2, 4]], [[0, 1, 2, 4]]])
        self.assertEqual(parts[1]["vertices"][0][:3], [0, 0, 0])
        self.assertEqual(parts[1]["vertices"][2][:3], [0, 10, 0])
        for piece in parts:
            payload, slots = rig.geometry["glb"](piece)
            self.assertEqual(slots, [4])
            self.assertEqual(payload[:4], b"glTF")

    def test_world_to_rotated_local_shape(self):
        root = sample()["bodies"][0]
        a = math.sqrt(0.5)
        root.update(q=[0, 0, a, a], s=[3, 1, 1], p=[1, 4, 0])
        local = rig.local_vertex(root, [1, 10, 0, 0, 1, 0, 0.7, 0.9])
        self.assertAlmostEqual(local[0], 2)
        self.assertAlmostEqual(local[1], 0)
        self.assertAlmostEqual(local[3], 3)
        self.assertEqual(local[6:], [0.7, 0.9])

    def test_unweighted_and_malformed_triangles(self):
        raw = sample()
        section = raw["sections"][0]
        for vertex in section["vertices"]:
            del vertex[8:]
        parts, missing = rig.segment(raw)
        self.assertEqual(missing, 2)
        self.assertEqual([len(p["faces"]) for p in parts], [1, 1])
        for indices in ([0, 1], [0, 1, -1], [0, 1, 7]):
            section["indices"] = indices
            with self.assertRaises(ValueError):
                rig.segment(raw)

    def test_body_flags_and_joint_semantics(self):
        raw = sample()
        rows = [{"name": b["bone"], "physics": rig.physics(b)} for b in raw["bodies"]]
        self.assertEqual(rows[1]["physics"]["half_length"], 9)
        self.assertFalse(rows[0]["physics"]["simulate"])
        (joint,) = rig.constraints(raw, rows, "Skel", set())
        self.assertEqual([joint["a"], joint["b"]], ["arm", "hand"])
        self.assertEqual(joint["angular_limits"], [12, 30, 0])
        self.assertEqual(joint["kind"], "ball")
        self.assertEqual(joint["break_torque"], 12000)
        raw["joints"][0]["angular_limits"] = [0, 0, 0]
        self.assertEqual(rig.constraints(raw, rows, "Skel", set())[0]["kind"], "weld")
        rows[1]["physics"]["simulate"] = False
        self.assertEqual(rig.constraints(raw, rows, "Skel", set()), [])

    def test_bridge_and_missing_reader(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "glb").mkdir()
            scene = SimpleNamespace(
                folder=root,
                physics_components={},
                warnings=set(),
                materials=SimpleNamespace(convert=lambda mat: {}, cache={}),
            )
            actor = SimpleNamespace(
                get_name=lambda: "Actor",
                get_actor_label=lambda: "Hero",
                get_class=lambda: SimpleNamespace(get_name=lambda: "SkeletalMeshActor"),
            )
            comp = SimpleNamespace(
                get_name=lambda: "Component",
                body_instance=SimpleNamespace(simulate_physics=True),
                get_collision_enabled=lambda: "QueryAndPhysics",
            )
            ue = SimpleNamespace(SkeletalMeshComponent=SimpleNamespace)
            data = {"actors": [], "constraints": [], "meshes": {}, "materials": {}}
            warnings = set()

            def invoke():
                return rig.collect(
                    ue, actor, [comp], scene, lambda *a: 1, data, prop, call, warnings
                )

            self.assertFalse(invoke())
            self.assertIn("--physics-bridges", str(warnings))
            ue.SchwartzRagdollLibrary = SimpleNamespace(
                read_ragdoll=lambda c: json.dumps(sample())
            )
            self.assertTrue(invoke())
            self.assertEqual(len(data["actors"]), 2)
            self.assertEqual(data["ragdolls"][0]["proxy_parts"], 0)
            keys = [a["name"] for a in data["actors"]]
            self.assertEqual(data["excluded_pairs"], [keys])
            self.assertEqual(list(scene.physics_components), keys)
            self.assertEqual(len(data["constraints"]), 1)

            # A controller bone may have no triangles even though its capsule
            # participates in the simulation. The tiny marker is visual only.
            raw = sample()
            raw["sections"][0]["indices"] = [0, 1, 2]
            ue.SchwartzRagdollLibrary.read_ragdoll = lambda c: json.dumps(raw)
            for value in data.values():
                value.clear()
            self.assertTrue(invoke())
            self.assertEqual(data["ragdolls"][0]["proxy_parts"], 1)
            marker = data["actors"][1]
            self.assertEqual(data["meshes"][marker["mesh"]]["bounds"][1], [0.05] * 3)
            self.assertEqual(marker["physics"]["radius"], 5)
            self.assertEqual(marker["physics"]["half_length"], 9)

            raw.pop("sections")
            for value in data.values():
                value.clear()
            self.assertTrue(invoke())
            self.assertEqual(data["ragdolls"][0]["proxy_parts"], 2)
            box = data["actors"][1]["mesh"]
            self.assertEqual(data["meshes"][box]["bounds"][1], [5, 5, 14])

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_RAGDOLL_SCENE"), "Set SCHWARTZ_RAGDOLL_SCENE"
    )
    def test_editor_round_trip(self):
        from tools.agent.unreal import convert_scene

        path = Path(os.environ["SCHWARTZ_RAGDOLL_SCENE"]).resolve()
        data = json.loads(path.read_text())
        (ragdoll,) = data["ragdolls"]
        self.assertGreater(ragdoll["bodies"], 2)
        self.assertGreater(ragdoll["joints"], 1)
        self.assertGreater(len(data["excluded_pairs"]), 0)
        parts = [actor for actor in data["actors"] if "bone" in actor]
        self.assertEqual(len(parts), ragdoll["bodies"])
        for joint in data["constraints"]:
            if joint["kind"] == "ball":
                self.assertTrue(
                    all(0 <= angle <= 180 for angle in joint["angular_limits"])
                )
                self.assertAlmostEqual(math.hypot(*joint["frame_x"]), 1, places=5)
                self.assertAlmostEqual(math.hypot(*joint["frame_y"]), 1, places=5)
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "converted"
            report = convert_scene(path, dest, 64)
            self.assertGreater(report["stats"]["dynamic_bodies"], 1)
            self.assertEqual(report["stats"]["joints"], ragdoll["joints"])
            self.assertGreater(report["stats"]["triangles"], 100)
            project = json.loads((dest / "schwartz.json").read_text())
            actors = {a["name"]: a for a in project["actors"]}
            joints = {j["name"]: j for j in project["chaos"]["joints"]}
            for source in data["constraints"]:
                cooked = joints[source["name"]]
                if source["kind"] == "ball":
                    self.assertEqual(cooked["angular_limits"], source["angular_limits"])
                    for key in ("frame_x", "frame_y"):
                        x, y, z = source[key]
                        self.assertEqual(cooked[key], [x, z, y])
            for source in parts:
                body = actors[source["label"]]
                physics = body["physics"]
                expected = source["physics"]
                self.assertEqual(physics["shape"], expected["shape"])
                if expected["simulate"]:
                    self.assertGreater(physics["mass"], 0)
                    self.assertAlmostEqual(physics["mass"], expected["mass_kg"])
                else:
                    self.assertEqual(physics["mass"], 0)
                x, y, z = source["p"]
                self.assertLess(
                    math.dist(body["at"], [x / 100, z / 100, y / 100]), 1e-5
                )
                if physics["shape"] == "capsule":
                    self.assertAlmostEqual(physics["radius"], expected["radius"] / 100)
                    self.assertAlmostEqual(
                        physics["half_length"], expected["half_length"] / 100
                    )


if __name__ == "__main__":
    unittest.main()
