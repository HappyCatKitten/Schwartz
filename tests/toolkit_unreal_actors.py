"""Offline Actor Blueprint binding, owner isolation and stale project checks."""

import sys
import unittest
from collections import Counter
from copy import deepcopy
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_gameplay as game
from tools.agent.unreal_flow import Flow, walk_actions

NAMES = ("BP_Crate_C_1", "BP_Crate_C_10")
NOTICE = dict(kind="print_string", text="ready")


def member(owner, value):
    return dict(owner=owner, name=owner + ".Heavy", type="bool", value=value)


def event(owner):
    local = owner + ".Heavy"
    flip = dict(
        kind="set_variable", name=local, value=dict(op="not", args=[dict(get=local)])
    )
    impulse = dict(
        kind="add_impulse", actor=owner, component="Root", impulse=[0, 0, 500]
    )
    wait = dict(kind="delay", id=owner + ".Shared", seconds=0.1, then=[flip])
    branch = {
        "kind": "branch",
        "condition": dict(get=local),
        "then": [impulse],
        "else": [wait],
    }
    return dict(
        owner=owner, event="key_pressed", key="J", consume_input=False, actions=[branch]
    )


class ActorBlueprint(unittest.TestCase):
    def setUp(self):
        self.data = dict(
            gameplay_actors=[
                {"name": name, "class": "BP_Crate_C", "label": "Crate"}
                for name in NAMES
            ],
            gameplay_variables=[member(NAMES[0], True), member(NAMES[1], False)],
            gameplay=[event(name) for name in NAMES],
        )
        self.doc = dict(
            actors=[
                dict(name=label, physics=dict(mass=1)) for label in ("Crate", "Crate-2")
            ]
        )
        self.mapped = [
            (dict(actor=name, component="Root"), actor)
            for name, actor in zip(NAMES, self.doc["actors"])
        ]
        self.issues, self.skipped = [], Counter()

    def attach(self):
        return game.attach(self.data, self.doc, self.mapped, self.issues, self.skipped)

    def test_instance_overrides_survive_same_class_same_label(self):
        stats = self.attach()
        self.assertEqual(self.issues, [])
        self.assertEqual(
            stats,
            dict(
                gameplay_rules=2,
                gameplay_actions=8,
                gameplay_variables=2,
                gameplay_actors=2,
            ),
        )
        self.assertEqual(
            self.doc["gameplay_variables"], self.data["gameplay_variables"]
        )
        for index, rule in enumerate(game.cook(self.doc)):
            owner = NAMES[index]
            self.assertEqual(rule["owner"], owner)
            self.assertEqual(rule["code"], "KeyJ")
            branch, impulse, delay, flip = walk_actions(rule["actions"])
            self.assertEqual(branch["condition"], dict(get=owner + ".Heavy"))
            self.assertEqual(impulse["target"], self.doc["actors"][index]["name"])
            self.assertEqual(impulse["impulse"], [0, 5, 0])
            self.assertEqual(delay["id"], owner + ".Shared")
            self.assertEqual(flip["name"], owner + ".Heavy")
            self.assertEqual(flip["value"]["args"], [dict(get=owner + ".Heavy")])

    def test_import_never_guesses_or_partially_activates_cross_owner_targets(self):
        a, b = NAMES
        self.data["gameplay_variables"].append(
            dict(name="Heavy", type="bool", value=False)
        )
        self.data["gameplay"].extend(
            [
                dict(
                    event="begin_play",
                    actions=[dict(kind="set_variable", name=a + ".Heavy", value=True)],
                ),
                dict(
                    owner=a,
                    event="begin_play",
                    actions=[
                        NOTICE,
                        dict(kind="set_variable", name="Heavy", value=True),
                    ],
                ),
                dict(owner=a, event="begin_play", actions=event(b)["actions"]),
                dict(
                    owner=a,
                    event="begin_play",
                    actions=[dict(kind="fire_impulse", actor=b, component="Field")],
                ),
                dict(owner="Missing", event="begin_play", actions=[NOTICE]),
            ]
        )
        self.data["gameplay"][0]["actions"][0]["then"][0]["actor"] = b
        self.doc["chaos"] = dict(fields=[dict(name=b + ".Field")])
        stats = self.attach()
        self.assertEqual(stats["gameplay_rules"], 1)
        self.assertEqual(
            self.skipped,
            Counter(
                {"Unbound Actor Blueprint chain": 5, "Unbound Level Blueprint chain": 1}
            ),
        )
        self.assertEqual([r["owner"] for r in game.cook(self.doc)], [b])
        self.assertTrue(any("Missing" in s for s in self.issues))

    def test_recook_detects_cross_instance_edits_deep_in_branches(self):
        self.attach()
        for field in ("body", "delay", "read", "write"):
            edited = deepcopy(self.doc)
            _, impulse, delay, flip = walk_actions(edited["gameplay"][0]["actions"])
            if field == "body":
                impulse["target"] = "Crate-2"
            elif field == "delay":
                delay["id"] = NAMES[1] + ".Shared"
            elif field == "read":
                flip["value"]["args"][0]["get"] = NAMES[1] + ".Heavy"
            else:
                flip["name"] = NAMES[1] + ".Heavy"
            with self.subTest(field=field), self.assertRaises(ValueError):
                game.cook(edited)

    def test_bad_member_does_not_remove_other_instances_or_level(self):
        self.data["gameplay_variables"][0]["value"] = 1
        self.data["gameplay"].append(dict(event="begin_play", actions=[NOTICE]))
        stats = self.attach()
        self.assertEqual(stats["gameplay_actors"], 1)
        self.assertEqual(stats["gameplay_variables"], 1)
        self.assertEqual(
            [r.get("owner") for r in game.cook(self.doc)], [NAMES[1], None]
        )
        self.assertIn(NAMES[0], self.issues[0])

    def test_component_and_actor_overlaps_require_unambiguous_exact_matches(self):
        a, b = NAMES
        self.data["trigger_volumes"] = [
            dict(
                name=owner + "." + part,
                actor=owner,
                component=part,
                actor_overlap=owner == b,
            )
            for owner, part in ((a, "Left"), (a, "Right"), (b, "Left"))
        ]
        self.doc["chaos"] = dict(
            channels=dict(volumes=[dict(name=n) for n in ("Gate", "Gate-2", "Gate-3")])
        )

        def overlap(owner, part=None):
            rule = dict(
                event="begin_overlap", owner=owner, actor=owner, actions=[NOTICE]
            )
            if part:
                rule["component"] = part
            return rule

        self.data["gameplay"] = [
            overlap(a),
            overlap(a, "Right"),
            overlap(b),
            overlap(b, "Right"),
            dict(overlap(b, "Left"), actor=a),
        ]
        self.attach()
        rows = game.cook(self.doc)
        self.assertEqual(
            [(r["trigger"], r.get("component")) for r in rows],
            [("Gate-2", "Right"), ("Gate-3", None)],
        )
        self.assertEqual(self.skipped["Unbound Actor Blueprint chain"], 3)
        self.doc["gameplay"][0]["trigger"] = "Gate-3"
        with self.assertRaisesRegex(ValueError, "does not belong"):
            game.cook(self.doc)

    def test_sole_trigger_can_still_be_ineligible_for_actor_level_events(self):
        a = NAMES[0]
        self.data["trigger_volumes"] = [
            dict(name=a + ".Zone", actor=a, component="Zone", actor_overlap=False)
        ]
        self.doc["chaos"] = dict(channels=dict(volumes=[dict(name="Gate")]))
        rule = dict(owner=a, event="end_overlap", actor=a, actions=[NOTICE])
        self.data["gameplay"] = [rule, dict(rule, component="Zone")]
        self.assertEqual(self.attach()["gameplay_rules"], 1)
        self.assertEqual(game.cook(self.doc)[0]["component"], "Zone")

    def test_names_and_budget_are_scoped_per_instance(self):
        a, b = NAMES
        rows = [
            dict(owner=o, name=f"{o}.V{i}", type="int", value=i)
            for o in NAMES
            for i in range(256)
        ]
        self.assertEqual(len(Flow(rows).variables), 512)
        for bad in (
            rows + [member(a, False)],
            rows * 9,
            [member("A.B", False)],
            [dict(member(a, True), owner=b)],
            [member(a, True), dict(name=a + ".heavy", type="bool", value=True)],
        ):
            with self.assertRaises(ValueError):
                Flow(bad)
        with self.assertRaisesRegex(ValueError, "delay identity"):
            Flow([]).actions(
                [dict(kind="delay", id=a + ".Shared", seconds=1, then=[NOTICE])], dict
            )

    def test_inventory_case_aliases_and_invalid_entries_are_isolated(self):
        a, b = NAMES
        self.data["gameplay_actors"].extend([dict(name=a.lower()), dict(name="A.B")])
        self.data["gameplay_variables"].append(member("A.B", False))
        self.data["gameplay"].append(dict(event="begin_play", actions=[NOTICE]))
        self.attach()
        self.assertEqual([r.get("owner") for r in game.cook(self.doc)], [b, None])
        self.assertEqual(self.skipped["Unbound Actor Blueprint chain"], 1)

    def test_optional_raw_inventory_and_malformed_cooked_links(self):
        del self.data["gameplay_actors"]
        self.attach()
        self.assertEqual(len(game.cook(self.doc)), 2)
        for extra in (
            dict(bodies="Crate"),
            dict(bodies=["Crate-2"]),
            dict(triggers=[None]),
        ):
            edited = deepcopy(self.doc)
            edited["gameplay_actors"][0].update(extra)
            with self.assertRaises(ValueError):
                game.cook(edited)


class InputConsumption(unittest.TestCase):
    def bind(self, rules, inventory=None):
        src, doc = dict(gameplay=rules), dict(actors=[])
        if inventory is not None:
            src["gameplay_actors"] = inventory
        self.issues = []
        game.attach(src, doc, [], self.issues, Counter())
        self.doc = doc
        return game.cook(doc) if "gameplay" in doc else []

    @staticmethod
    def key(owner, priority, consume=True, edge="key_pressed", key="J"):
        row = dict(event=edge, key=key, consume_input=consume, actions=[NOTICE])
        if owner:
            row["owner"] = owner
        if priority is not None:
            row["input_priority"] = priority
        return row

    def test_consumption_is_per_component_and_applies_to_both_edges(self):
        rows = self.bind(
            [
                self.key("Low", -1, False, edge="key_released"),
                self.key("Owner", 0),
                self.key("Owner", 0, False, edge="key_released"),
                self.key("First", 10, False),
                self.key("Low", -1, key="K"),
            ]
        )
        self.assertEqual(
            [(r["owner"], r["event"]) for r in rows],
            [
                ("First", "key_pressed"),
                ("Owner", "key_pressed"),
                ("Owner", "key_released"),
                ("Low", "key_pressed"),
            ],
        )
        self.assertEqual(len(self.issues), 1)
        self.assertIn("higher priority", self.issues[0])

    def test_unknown_order_and_consuming_ties_never_fan_out(self):
        level = self.key(None, None)
        unknown = self.key("Unknown", None)
        del unknown["consume_input"]
        for pair in (
            [level, self.key("Known", 3)],
            [self.key("Known", 3), unknown],
            [self.key("A", 2), self.key("B", 2, False)],
        ):
            self.assertEqual(self.bind(pair), [])
            self.assertTrue(all("Ambiguous" in issue for issue in self.issues))
        rows = self.bind([self.key("A", 2), self.key("B", 2), self.key("C", 4, False)])
        self.assertEqual([r["owner"] for r in rows], ["C"])

    def test_nonconsuming_shared_key_and_edited_conflict(self):
        rows = self.bind([self.key("A", 2, False), self.key("B", 2, False)])
        self.assertEqual([r["owner"] for r in rows], ["A", "B"])
        self.doc["gameplay"][0]["consume_input"] = True
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            game.cook(self.doc)

    def test_active_blockers_and_unexportable_consumers(self):
        rules = [
            self.key("Low", 1),
            self.key("Low", 1, key="K"),
            self.key("High", 10, False),
        ]
        inventory = [
            dict(name="Low"),
            dict(name="High"),
            dict(name="Blocker", input_priority=5, block_input=True),
        ]
        self.assertEqual([r["owner"] for r in self.bind(rules, inventory)], ["High"])
        inventory[-1] = dict(
            name="Unsupported",
            input_priority=5,
            unsupported_keys=[dict(key="J", consume_input=True)],
        )
        rows = self.bind(rules, inventory)
        self.assertEqual(
            [(r["owner"], r["code"]) for r in rows], [("High", "KeyJ"), ("Low", "KeyK")]
        )

    def test_failed_high_priority_binding_still_consumes(self):
        invalid = dict(self.key("High", 5), actions=[dict(kind="unsupported")])
        self.assertEqual(self.bind([invalid, self.key("Low", 0)]), [])
        self.assertEqual(len(self.issues), 2)


if __name__ == "__main__":
    unittest.main()
