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

    def test_actor_report_distinguishes_extracted_events_and_bound_actions(self):
        instance = dict(
            name="Actor_1",
            label="Pulse </script>",
            events=3,
            imported=2,
            unsupported=["Event Tick <unsupported>"],
        )
        self.data.update(
            gameplay_actors=[instance],
            gameplay=[
                dict(event="begin_play", owner="Actor_1", actions=[self.start]),
                dict(
                    event="key_pressed",
                    key="K",
                    owner="Actor_1",
                    actions=[dict(self.toggle, component="Missing")],
                ),
            ],
        )
        _, report = self.convert()
        self.assertEqual(report["stats"]["blueprint_instances"], 1)
        self.assertEqual(report["stats"]["blueprint_bound"], 1)
        self.assertEqual(report["stats"]["blueprint_unbound"], 2)
        self.assertEqual(report["gameplay_actors"][0]["bound"], 1)
        self.assertEqual(len(report["gameplay_actors"][0]["unsupported"]), 2)
        report_page(self.root, report)
        html = (self.root / "index.html").read_text()
        self.assertNotIn("Pulse </script>", html)
        self.assertIn("1 of 3 actor event paths bound", html)
        self.assertIn("Actor_1 · begin play", html)

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_per_component_and_actor_overlaps_ignore_own_mesh(self):
        settings = dict(object=5, query=True, simulation=True, events=True, overlap=[1])
        self.raw["physics"].update(simulate=True, channels=settings)
        self.raw["p"] = [-65, 0, 300]
        self.data["actors"].extend(
            [
                dict(self.raw, name="Actor_1.2", component="Extra", p=[65, 0, 300]),
                dict(
                    self.raw,
                    name="Gate_1",
                    actor="Gate_1",
                    label="Mount",
                    p=[0, 0, 300],
                ),
            ]
        )
        self.data["trigger_volumes"] = [
            dict(
                name="Gate_1.Zone",
                actor="Gate_1",
                component="Zone",
                label="Gate",
                p=[0, 0, 300],
                shape="box",
                half=[110, 100, 100],
                channels=dict(
                    object=1, query=True, simulation=False, events=True, overlap=[5]
                ),
            )
        ]
        self.data["gameplay_actors"] = [dict(name="Gate_1", events=2, imported=2)]
        self.data["gameplay_variables"] = []
        self.data["gameplay"] = []
        for field in ("Bodies", "Actors"):
            key = "Gate_1." + field
            self.data["gameplay_variables"].append(
                dict(name=key, owner="Gate_1", type="int", value=0)
            )
            rule = dict(
                owner="Gate_1",
                event="begin_overlap",
                actor="Gate_1",
                actions=[
                    dict(
                        kind="set_variable",
                        name=key,
                        value=dict(op="add", args=[{"get": key}, 1]),
                    )
                ],
            )
            if field == "Bodies":
                rule["component"] = "Zone"
            self.data["gameplay"].append(rule)
        doc, _ = self.convert()
        self.assertIn(["Gate", "Mount"], doc["chaos"]["channels"]["excluded"])
        page = build(self.dest, agent=True)["html"]
        steps = [
            dict(
                frames=5,
                expect={
                    "variable.Gate_1.Bodies": 2,
                    "variable.Gate_1.Actors": 1,
                    "beginOverlap.Gate/Mount": 0,
                    "rulesFired": 3,
                    "gameplayErrors": 0,
                },
            )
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
        self.assertTrue(result["passed"], [step["failed"] for step in result["steps"]])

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
        self.assertNotIn("Math.imul(x,y)", Path(page).read_text())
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

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_browser_sequence_late_reads_reentry_and_overflow(self):
        def set_value(name, value):
            return dict(kind="set_variable", name=name, value=value)

        def message(text):
            return dict(self.start, text=text)

        self.data["gameplay_variables"] = [
            dict(name="Ready", type="bool", value=False),
            dict(name="N", type="int", value=2147483647),
            dict(name="F", type="float", value=1.5),
        ]
        branch = {
            "kind": "branch",
            "condition": {"get": "Ready"},
            "then": [self.toggle, self.push, dict(kind="open_level", level="Next")],
            "else": [message("Too soon")],
        }
        self.data["gameplay"] = [
            dict(
                event="begin_play",
                actions=[
                    dict(
                        kind="sequence",
                        steps=[
                            [
                                dict(
                                    kind="delay",
                                    seconds=0,
                                    then=[
                                        dict(
                                            kind="delay",
                                            seconds=0,
                                            then=[message("Second tick")],
                                        )
                                    ],
                                )
                            ],
                            [message("First tick")],
                        ],
                    )
                ],
            ),
            dict(
                event="key_pressed",
                key="K",
                actions=[
                    dict(kind="delay", id="Shared", seconds=0.5, then=[branch]),
                    set_value("N", dict(op="add", args=[{"get": "N"}, 1])),
                ],
            ),
            dict(
                event="key_released",
                key="K",
                actions=[
                    dict(kind="delay", id="Shared", seconds=0.5, then=[branch]),
                    set_value("Ready", True),
                    set_value("F", dict(op="mul", args=[{"get": "F"}, 3])),
                ],
            ),
            dict(
                event="key_pressed",
                key="I",
                actions=[
                    set_value("F", dict(op="mul", args=[1e300, 1e300])),
                    message("Must not run"),
                ],
            ),
        ]
        _, report = self.convert()
        report_page(self.root, report)
        html = (self.root / "index.html").read_text()
        self.assertIn("if Ready then", html)
        self.assertIn("open level Next", html)
        page = build(self.dest, agent=True)["html"]
        steps = [
            dict(expect=dict(lastMessage="First tick", pendingDelays=1)),
            dict(expect=dict(lastMessage="Second tick", pendingDelays=0)),
            dict(
                pressKey="KeyK",
                frames=14,
                expect={
                    "variable.N": -2147483648,
                    "pendingDelays": 1,
                    "variable.Ready": False,
                },
            ),
            dict(releaseKey="KeyK", expect={"variable.Ready": True, "variable.F": 4.5}),
            dict(
                pressKey="KeyK",
                frames=10,
                expect={
                    "variable.N": -2147483647,
                    "pendingDelays": 1,
                    "nextLevel": "",
                },
            ),
            dict(
                frames=8,
                expect={
                    "pendingDelays": 0,
                    "nextLevel": "Next",
                    "body.Prop.simulating": True,
                    "body.Prop.speed": {"min": 3.9},
                    "lastMessage": "Second tick",
                },
            ),
            dict(
                pressKey="KeyI",
                expect={
                    "variable.F": 4.5,
                    "gameplayErrors": 1,
                    "lastMessage": "Second tick",
                },
            ),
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
        self.assertTrue(result["passed"], [step["failed"] for step in result["steps"]])


if __name__ == "__main__":
    unittest.main()
