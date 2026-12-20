"""Offline Level Blueprint binding, project routing and compiled event playback."""

import json
import os
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_batch, unreal_gameplay as game
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene
from tools.agent.unreal_report import report_page

if __package__:
    from .toolkit_assets import textured_glb
else:
    from toolkit_assets import textured_glb


class GameplayTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.dest = self.root / "web"
        textured_glb(self.root / "box.glb")
        self.raw = dict(
            name="Actor_1",
            actor="Actor_1",
            label="Prop",
            component="Mesh",
            cls="StaticMeshActor",
            mesh="box",
            p=[0, 0, 300],
            physics=dict(
                shape="sphere",
                radius=25,
                mass_kg=10,
                gravity=False,
                simulate=False,
                movable=True,
            ),
        )
        self.start = dict(kind="print_string", text="Ready </script>")
        self.toggle = dict(
            kind="set_simulate_physics",
            actor="Actor_1",
            component="Mesh",
            simulate=True,
        )
        self.push = dict(
            kind="add_impulse",
            actor="Actor_1",
            component="Mesh",
            impulse=[0, 0, 400],
            velocity_change=True,
        )
        self.data = dict(
            version=1,
            source=dict(project="UE", map="/Game/Lab", units="cm", up="Z"),
            meshes={"box": dict(name="box", file="box.glb")},
            actors=[self.raw],
            gameplay=[
                dict(event="begin_play", actions=[self.start]),
                dict(event="key_pressed", key="K", actions=[self.toggle, self.push]),
                dict(
                    event="key_released",
                    key="K",
                    actions=[dict(self.toggle, simulate=False)],
                ),
                dict(
                    event="key_pressed",
                    key="N",
                    actions=[dict(kind="open_level", level="Next")],
                ),
            ],
        )

    def convert(self):
        write(self.root / "scene.json", self.data)
        report = convert_scene(self.root / "scene.json", self.dest, size=8)
        return read(self.dest / NAME), report

    def test_literal_actions_convert_to_metres_and_rebind_after_edit(self):
        doc, report = self.convert()
        self.assertEqual(report["stats"]["gameplay_rules"], 4)
        self.assertEqual(report["stats"]["gameplay_actions"], 5)
        self.assertEqual(doc["gameplay"][1]["actions"][1]["impulse"], [0, 4, 0])
        doc["actors"][0]["physics"]["mass"] = 20
        _, _, scene = assemble(self.dest, doc, self.root)
        self.assertEqual(scene["chaos"]["start_frozen"], ["Prop"])
        self.assertEqual(scene["gameplay"][1]["actions"][1]["impulse"], [0, 80, 0])
        report_page(self.root, report)
        html = (self.root / "index.html").read_text()
        self.assertIn("Ready &lt;/script&gt;", html)
        self.assertNotIn("Ready </script>", html)
        doc["actors"][0]["name"] = "Renamed"
        with self.assertRaisesRegex(ValueError, "unconstrained movable prop"):
            game.cook(doc)

    def test_no_partial_chains_and_no_guessing_actor_bindings(self):
        self.data["actors"].append(dict(self.raw, name="Actor_1.2"))
        self.data["gameplay"] += [
            dict(event="begin_play", actions=[self.start, {"kind": "unknown"}]),
            dict(event="key_pressed", key="MouseX", actions=[self.start]),
            dict(event="begin_overlap", actor="Gone", actions=[self.start]),
        ]
        doc, report = self.convert()
        self.assertEqual(len(doc["gameplay"]), 2)
        self.assertEqual(report["skipped"]["Unbound Level Blueprint chain"], 5)
        self.assertTrue(all(not a["physics"]["mass"] for a in doc["actors"]))

    def test_frozen_joint_does_not_prevent_other_gameplay_or_invalidate_level(self):
        doc = dict(
            actors=[dict(name="Prop", physics=dict(mass=0))],
            chaos=dict(joints=[dict(a="Prop", b="Other")]),
        )
        skipped = Counter()
        self.data["gameplay"][1]["actions"] = [self.push]
        game.attach(self.data, doc, [(self.raw, doc["actors"][0])], [], skipped)
        self.assertEqual(len(doc["gameplay"]), 2)
        self.assertEqual(doc["actors"][0]["physics"], dict(mass=0))
        self.assertEqual(skipped["Unbound Level Blueprint chain"], 2)

    def test_static_or_constrained_props_cannot_be_activated(self):
        self.raw["physics"]["movable"] = False
        doc, _ = self.convert()
        self.assertEqual(len(doc["gameplay"]), 2)
        doc["actors"][0]["physics"]["mass"] = 10
        doc["chaos"]["joints"] = [dict(a="Prop", b=None)]
        doc["gameplay"] = [
            dict(
                event="begin_play",
                actions=[
                    dict(kind="set_simulate_physics", target="Prop", simulate=False)
                ],
            )
        ]
        with self.assertRaisesRegex(ValueError, "unconstrained movable prop"):
            game.cook(doc)

    def test_trigger_and_field_bind_exact_component_names(self):
        doc = dict(
            actors=[],
            chaos=dict(
                fields=[dict(name="Owner.Force")],
                channels=dict(volumes=[dict(name="Zone-2")]),
            ),
        )
        rules = [
            dict(
                event="begin_overlap",
                actor="T",
                actions=[dict(kind="fire_impulse", actor="Owner", component="Force")],
            )
        ]
        skipped = Counter()
        game.attach(
            dict(trigger_volumes=[dict(name="T")], gameplay=rules), doc, [], [], skipped
        )
        row = game.cook(doc)[0]
        self.assertEqual(row["trigger"], "Zone-2")
        self.assertEqual(row["actions"][0]["target"], "Owner.Force")
        doc["chaos"]["fields"].clear()
        with self.assertRaisesRegex(ValueError, "Unknown radial"):
            game.cook(doc)

    def test_routes_are_whitelisted_and_ambiguous_names_stay_unresolved(self):
        names = ["West", "/Game/East/West", "next", "Missing"]
        summary = dict(
            maps=[
                dict(id="a", map="/Game/West", travel=names),
                dict(id="b", map="/Game/East/West", error="failed"),
                dict(id="c", map="/Game/Later/Next"),
            ],
            warnings=[],
        )
        launches = [dict(id="a")]
        unreal_batch._link_levels(summary, launches)
        self.assertEqual(launches[0]["routes"], {"next": "c"})
        self.assertEqual(len(summary["warnings"]), 3)
        for level in [
            "../West",
            "https://example.com",
            "/Game/../West",
            "Next?cheat",
            "",
        ]:
            with self.assertRaisesRegex(ValueError, "OpenLevel"):
                game.cook(
                    dict(
                        actors=[],
                        gameplay=[
                            dict(
                                event="begin_play",
                                actions=[dict(kind="open_level", level=level)],
                            )
                        ],
                    )
                )

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_actor_overlap_counts_first_and_last_component_only(self):
        channels = dict(object=5, query=True, simulation=True, events=True, overlap=[1])
        self.raw["physics"].update(simulate=True, channels=channels)
        self.raw["p"][0] = -40
        self.data["actors"].append(
            dict(self.raw, name="Actor_1.2", component="Other", p=[40, 0, 300])
        )
        self.data["trigger_volumes"] = [
            dict(
                name="T",
                label="Gate",
                p=[0, 0, 300],
                shape="box",
                half=[90, 90, 50],
                channels=dict(
                    object=1, query=True, simulation=False, events=True, overlap=[5]
                ),
            )
        ]
        self.data["gameplay"] = [
            dict(
                event="begin_overlap",
                actor="T",
                actions=[dict(self.start, text="entered")],
            ),
            dict(
                event="end_overlap", actor="T", actions=[dict(self.start, text="left")]
            ),
            dict(event="key_pressed", key="K", actions=[self.push]),
            dict(
                event="key_released",
                key="K",
                actions=[dict(self.push, component="Other")],
            ),
        ]
        doc, _ = self.convert()
        self.assertEqual(doc["chaos"]["channels"]["actor_groups"], [["Prop", "Prop-2"]])
        page = build(self.dest, agent=True)["html"]
        steps = [
            {
                "frames": 2,
                "expect": {
                    "beginOverlap.Gate/Prop": 1,
                    "beginOverlap.Gate/Prop-2": 1,
                    "rulesFired": 1,
                    "lastMessage": "entered",
                },
            },
            {
                "frames": 24,
                "pressKey": "KeyK",
                "expect": {
                    "endOverlap.Gate/Prop": 1,
                    "rulesFired": 2,
                    "lastMessage": "entered",
                },
            },
            {
                "frames": 24,
                "releaseKey": "KeyK",
                "expect": {
                    "endOverlap.Gate/Prop-2": 1,
                    "rulesFired": 4,
                    "lastMessage": "left",
                },
            },
        ]
        result = run_browser(
            dict(
                mode="playtest",
                html=page,
                steps=steps,
                output=str(self.root),
                width=240,
                height=136,
            ),
            self.root,
        )
        self.assertTrue(result["passed"], json.dumps(result["steps"])[:2000])

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_browser_physics_toggle_impulse_release_and_travel(self):
        self.convert()
        page = build(self.dest, agent=True)["html"]
        steps = [
            {
                "frames": 4,
                "expect": {
                    "body.Prop.simulating": False,
                    "rulesFired": 1,
                    "lastMessage": "Ready </script>",
                },
            },
            {
                "frames": 15,
                "pressKey": "KeyK",
                "expect": {
                    "body.Prop.simulating": True,
                    "body.Prop.y": {"min": 3.9, "max": 4.1},
                    "actionsFired": 3,
                },
            },
            {
                "frames": 60,
                "releaseKey": "KeyK",
                "expect": {
                    "body.Prop.simulating": False,
                    "body.Prop.speed": 0,
                    "body.Prop.y": {"min": 3.9, "max": 4.1},
                },
            },
            {"pressKey": "KeyN", "expect": {"nextLevel": "Next", "rulesFired": 4}},
        ]
        result = run_browser(
            dict(
                mode="playtest",
                html=page,
                steps=steps,
                output=str(self.root),
                width=240,
                height=136,
            ),
            self.root,
        )
        self.assertTrue(result["passed"], json.dumps(result["steps"])[:2000])


if __name__ == "__main__":
    unittest.main()
