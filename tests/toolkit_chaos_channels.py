"""UE collision profiles cross editor extraction, conversion and browser simulation."""

import os
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from types import SimpleNamespace as Stub

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE))

from tools.agent import chaos_channels, unreal_channels
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


class Channels(unittest.TestCase):
    def test_native_and_reflected_settings(self):
        comp = Stub(
            get_path_name=lambda: "/Game/Wall",
            get_collision_object_type=lambda: Stub(value=2),
            get_collision_response_to_channel=lambda c: Stub(value=c.value % 3),
            get_collision_profile_name=lambda: "Wall",
            is_query_collision_enabled=lambda: True,
            is_physics_collision_enabled=lambda: False,
            get_editor_property=lambda key: key == "generate_overlap_events",
        )
        ue = Stub(CollisionChannel=[Stub(value=i) for i in range(8)])
        body = {"shape": "box", "collision": False}
        warnings = set()
        unreal_channels.collect(
            ue, {"W": comp}, {"actors": [{"name": "W", "physics": body}]}, warnings
        )
        self.assertTrue(body["collision"])
        self.assertFalse(body["simulate"])
        self.assertEqual(body["channels"]["block"], [2, 5])
        self.assertEqual(body["channels"]["overlap"], [1, 4, 7])
        self.assertIn("Python-visible", "".join(warnings))
        ue.SchwartzChannelsLibrary = Stub(
            read_channels=lambda _: [58] + [0] * 62 + [1, 2]
        )
        full = unreal_channels.read(ue, comp)
        self.assertEqual(full["object"], 58)
        self.assertEqual(full["block"], [63])
        self.assertEqual(full["overlap"], [62])
        self.assertTrue(full["events"])

    def test_actor_sensor_rejects_moving_parent_and_respects_component_scope(self):
        class Box(Stub):
            pass

        ue = Stub(
            CollisionChannel=[],
            PrimitiveComponent=Box,
            BoxComponent=Box,
            TriggerBox=Stub,
            SchwartzChannelsLibrary=Stub(read_channels=lambda _: [1, 0, 1]),
        )
        origin = Stub(x=0, y=0, z=0, w=1)
        owner = Stub(
            get_name=lambda: "Gate",
            get_actor_label=lambda: "Gate",
            get_class=lambda: Stub(get_name=lambda: "BP_Gate"),
        )

        def box(name, parent=None):
            return Box(
                get_name=lambda: name,
                get_owner=lambda: owner,
                get_editor_property=lambda k: k == "generate_overlap_events",
                is_query_collision_enabled=lambda: True,
                is_physics_collision_enabled=lambda: False,
                get_attach_parent=lambda: parent,
                is_simulating_physics=lambda: False,
                get_world_transform=lambda: Stub(translation=origin, rotation=origin),
                get_collision_profile_name=lambda: "Trigger",
                get_scaled_box_extent=lambda: Stub(x=8, y=9, z=10),
            )

        base = box("Base")
        zone = box("Sensor", base)
        owner.get_components_by_class = lambda cls: [base, zone]
        row = dict(actor="Gate", component="Sensor", event="begin_overlap", actions=[])
        data = dict(actors=[], gameplay_actors=[dict(name="Gate")], gameplay=[row])
        warnings = set()
        unreal_channels.collect(ue, {}, data, warnings, [owner])
        (sensor,) = data.pop("trigger_volumes")
        self.assertEqual(sensor["component"], "Sensor")
        self.assertFalse(sensor["actor_overlap"])
        row["actions"] = [
            dict(
                kind="delay",
                then=[
                    dict(
                        kind="set_simulate_physics",
                        actor="Gate",
                        component="Base",
                        simulate=True,
                    )
                ],
            )
        ]
        unreal_channels.collect(ue, {}, data, warnings, [owner])
        self.assertNotIn("trigger_volumes", data)
        self.assertIn("moving trigger Gate.Sensor", " ".join(warnings))

    def test_named_exclusions_survive_label_changes(self):
        rows = [
            dict(name="Wall", source="Static_0", physics={}),
            dict(name="Wall-2", source="Static_1", physics={}),
        ]
        doc = dict(actors=rows)
        stats = Counter()
        issues = []
        report = chaos_channels.attach(
            dict(
                excluded_pairs=[
                    ["Static_0", "Static_1"],
                    ["Static_1", "Static_0"],
                    ["Static_0", "Missing"],
                ]
            ),
            doc,
            rows,
            issues,
            stats,
        )
        self.assertEqual(report["excluded_pairs"], 1)
        self.assertEqual(stats["Unresolved collision exclusion"], 1)
        self.assertIn("Missing", issues[0])
        packet = chaos_channels.cook(doc["chaos"]["channels"], {"Wall", "Wall-2"})
        self.assertEqual(packet["excluded"], [["Wall", "Wall-2"]])

    def test_invalid_profiles_are_rejected(self):
        def cook(profile, **extra):
            return chaos_channels.cook({"filters": {"A": profile}, **extra}, {"A"})

        for change in (
            {"object": 64},
            {"object": True},
            {"query": 1},
            {"overlap": [-1]},
            {"block": [1, 1]},
            {"block": [1], "overlap": [1]},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                cook({"object": 0, **change})
        for pair in (["A", "A"], ["A", "Unknown"]):
            with self.assertRaises(ValueError):
                cook({"object": 0}, excluded=[pair])
        volume = dict(
            name="Trigger", shape="sphere", radius=0.7, at=[0, 0, 0], rotation=[0, 0, 0]
        )
        with self.assertRaises(ValueError):
            chaos_channels.cook(
                {"filters": {"Trigger": {"object": 0}}, "volumes": [volume]}, set()
            )


class TriggerProject(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.dest = self.root / "stage"
        textured_glb(self.root / "proxy.glb")
        base = dict(cls="StaticMeshActor", mesh="proxy")
        floor = dict(
            shape="box",
            half=[500, 650, 15],
            simulate=False,
            channels=dict(object=0, block=[5]),
        )
        ball = dict(
            shape="sphere",
            radius=61.5,
            mass_kg=4.25,
            linear_damping=0.08,
            simulate=True,
            channels=dict(object=5, events=True, block=[0, 1, 3, 63], overlap=[62]),
        )
        trigger = dict(
            name="TriggerBox_0",
            label="Trigger",
            shape="box",
            p=[0, -24, 225],
            half=[85, 85, 40],
            channels=dict(object=1, events=True, simulation=False, overlap=[5]),
        )
        path = self.root / "scene.json"
        write(
            path,
            dict(
                version=1,
                source=dict(project="Fixture", map="/Game/Map", units="cm", up="Z"),
                meshes={"proxy": dict(name="proxy", file="proxy.glb")},
                actors=[
                    dict(
                        base,
                        name="Static_0",
                        label="Floor",
                        p=[0, 0, -15],
                        physics=floor,
                    ),
                    dict(
                        base,
                        name="Static_1",
                        label="DropSphere",
                        p=[0, -24, 397],
                        physics=ball,
                    ),
                ],
                trigger_volumes=[trigger],
            ),
        )
        self.report = convert_scene(path, self.dest, size=8)
        self.doc = read(self.dest / NAME)

    def test_filter_packet(self):
        self.assertEqual(self.report["stats"]["channel_filters"], 3)
        self.assertEqual(self.report["stats"]["trigger_volumes"], 1)
        _, _, stage = assemble(self.dest, self.doc, self.root)
        packet = stage["chaos"]["channels"]
        self.assertEqual(
            packet["filters"][1], ["DropSphere", 5, 7, 11, 0, 0, 32768, 0, 0, 0, 16384]
        )
        self.assertEqual(packet["volumes"][0][:4], ["Trigger", 0, 2.25, -0.24])
        self.assertEqual(packet["volumes"][0][-4:], [1, 0.85, 0.4, 0.85])

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "enable browser tests"
    )
    def test_compiled_ball_passes_through_box(self):
        build(self.dest, agent=True)

        def assert_steps(steps):
            result = run_browser(
                {
                    "mode": "playtest",
                    "html": str(self.dest / ".schwartz/index.html"),
                    "width": 240,
                    "height": 136,
                    "output": str(self.root),
                    "steps": steps,
                },
                self.root,
            )
            self.assertTrue(result["passed"], result["steps"])

        assert_steps(read(ENGINE / "examples/agent/chaos_channels_playtest.json"))

        # No inspection at peak overlap. Both edges must still be observable.
        def step(frames, count):
            return {
                "frames": frames,
                "expect": {
                    "beginOverlap.Trigger/DropSphere": count,
                    "endOverlap.Trigger/DropSphere": count,
                    "overlap.Trigger/DropSphere": False,
                    "droppedOverlaps": 0,
                },
            }

        assert_steps([step(90, 1), step(1, 0)])


if __name__ == "__main__":
    unittest.main()
