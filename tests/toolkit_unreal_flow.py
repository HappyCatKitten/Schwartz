"""Offline regression tests for Level Blueprint control flow and scalar typing."""

import json
import sys
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_gameplay
from tools.agent.unreal_flow import Flow, walk_actions

VARIABLES = [
    dict(name="Ready", type="bool", value=False),
    dict(name="Score", type="int", value=-1),
    dict(name="Rate", type="float", value=1),
    dict(name="Title", type="string", value="Level 1"),
]
MESSAGE = dict(kind="print_string", text="Hello")


def assign(name, value):
    return dict(kind="set_variable", name=name, value=value)


def op(name, *args):
    return dict(op=name, args=list(args))


def branch(condition, yes, no):
    return {"kind": "branch", "condition": condition, "then": yes, "else": no}


class FlowTests(unittest.TestCase):
    def setUp(self):
        self.flow = Flow(VARIABLES)

    def rejected(self, *chains):
        for chain in chains:
            with self.subTest(chain=chain), self.assertRaises(ValueError):
                self.flow.actions(chain, dict)
            self.assertEqual(self.flow.count, 0)

    def test_preorder_walk_and_leaf_bindings_in_unselected_arms(self):
        wait = dict(kind="delay", seconds=0.25, then=[MESSAGE])
        decide = branch(
            dict(get="Ready"), [wait], [dict(kind="open_level", level="Other")]
        )
        sequence = dict(kind="sequence", steps=[[decide], [assign("Ready", True)]])
        chain = [sequence, MESSAGE]
        tree = self.flow.actions(chain, lambda leaf: dict(leaf, bound=True))
        nodes = list(walk_actions(tree))
        self.assertEqual(
            [x["kind"] for x in nodes],
            [
                "sequence",
                "branch",
                "delay",
                "print_string",
                "open_level",
                "set_variable",
                "print_string",
            ],
        )
        self.assertEqual(
            [x.get("bound", False) for x in nodes],
            [False, False, False, True, True, False, True],
        )
        self.assertNotIn("bound", MESSAGE)
        self.assertEqual(self.flow.count, len(nodes))
        self.assertEqual(self.flow.actions([MESSAGE], dict), [MESSAGE])
        self.assertEqual(self.flow.count, 1)
        self.rejected([branch(False, [assign("Missing", 1)], [MESSAGE])])

    def test_declarations_have_bounded_scalars_and_unique_names(self):
        self.assertEqual(self.flow.variables, VARIABLES)
        self.assertIsNot(self.flow.variables[0], VARIABLES[0])
        score = VARIABLES[1]
        rows = [dict(score, name=f"N{i}") for i in range(256)]
        self.assertEqual(Flow(rows).variables, rows)
        for raw in (
            None,
            {},
            [None],
            [{}],
            [dict(score, type="vector")],
            [score, dict(score, name="score")],
            rows + [score],
            [dict(score, value=True)],
            [dict(score, value=3.0)],
            [dict(score, value=2**31)],
            [dict(score, value=-(2**31) - 1)],
            [dict(VARIABLES[0], value=1)],
            [dict(VARIABLES[3], value="x" * 2049)],
            *(
                [dict(score, name=name)]
                for name in ("", None, [], "A\nB", "x" * 129, " Name")
            ),
            *(
                [dict(VARIABLES[2], value=v)]
                for v in (float("inf"), float("nan"), None, [], 10**500)
            ),
        ):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                Flow(raw)

    def test_math_annotation_recomputed_on_recook(self):
        mixed = op("add", op("sub", dict(get="Score"), 2), 1.0, dict(get="Rate"))
        mixed["numeric"] = "int"
        integer = dict(op("mul", 2**30, 3), numeric="float")
        tree = self.flow.actions(
            [assign("Rate", mixed), assign("Score", integer)], dict
        )
        self.assertEqual(tree[0]["value"]["numeric"], "float")
        self.assertEqual(tree[0]["value"]["args"][0]["numeric"], "int")
        self.assertEqual(tree[1]["value"]["numeric"], "int")
        self.assertEqual(self.flow.actions(json.loads(json.dumps(tree)), dict), tree)
        self.assertEqual(mixed["numeric"], "int")
        self.assertEqual(integer["numeric"], "float")

    def test_valid_comparisons_and_logic_with_one_sided_branches(self):
        condition = op(
            "and",
            op("or", dict(get="Ready"), op("not", False), False),
            op("eq", dict(get="Title"), "Level 1"),
            op("ne", True, False),
            *(
                op(name, dict(get="Score"), 2.5)
                for name in ("lt", "le", "gt", "ge", "eq", "ne")
            ),
        )
        rows = [
            branch(condition, [], [MESSAGE]),
            branch(True, [MESSAGE], []),
            assign("Title", "x" * 2048),
            assign("Rate", dict(get="Score")),
        ]
        self.assertEqual(self.flow.actions(rows, dict), rows)

    def test_invalid_assignments_and_operations_are_rejected(self):
        self.rejected(
            [assign("Missing", True)],
            [assign("Score", dict(get="score"))],
            [assign("Score", dict(get="Rate"))],
            [assign("Score", False)],
            [assign("Title", "x" * 2049)],
            [assign("Ready", op("add", 1, 2))],
            [assign("Title", op("add", "a", "b"))],
            [assign("Score", op("mul", True, 1))],
            [assign("Rate", op("sub", 1, 2, 3))],
            [assign("Score", op("div", 1, 2))],
            [assign("Rate", float("inf"))],
            *(
                [branch(expr, [MESSAGE], [])]
                for expr in (
                    1,
                    None,
                    {},
                    [],
                    dict(get="Score"),
                    dict(get="Missing"),
                    dict(get=[]),
                    dict(get="Ready", op="not", args=[False]),
                    dict(op="not", args="a"),
                    op("not", True, False),
                    op("and", True),
                    op("or", 1, False),
                    op("eq", 1, True),
                    op("ne", 0, "0"),
                    op("gt", "a", "b"),
                    op("lt", False, True),
                    op("ge", 1),
                    op("le", 1, 2, 3),
                    op("exec", True),
                )
            ),
        )

    def test_blocks_and_delays_require_valid_continuations(self):
        delay = dict(kind="delay", seconds=0, then=[MESSAGE])
        self.assertEqual(self.flow.actions([delay], dict), [delay])
        identified = dict(delay, id="Shared")
        self.assertEqual(self.flow.actions([identified], dict), [identified])
        for bad in ("", 42, "a" * 129, "\n", None):
            with self.assertRaisesRegex(ValueError, "delay identity"):
                self.flow.actions([dict(delay, id=bad)], dict)
        self.rejected(
            [],
            {},
            [None],
            [branch(True, [], [])],
            [branch(True, {}, [MESSAGE])],
            [dict(kind="sequence", steps=[])],
            [dict(kind="sequence", steps=[[]])],
            [dict(kind="sequence", steps=[MESSAGE])],
            [dict(delay, then=[])],
            *(
                [dict(delay, seconds=x)]
                for x in (False, -0.01, 3601, float("nan"), float("inf"), "1")
            ),
        )

    def test_action_and_expression_budgets_include_all_children(self):
        full = branch(True, [MESSAGE] * 32, [MESSAGE] * 31)
        self.flow.actions([full], dict)
        self.assertEqual(self.flow.count, 64)
        self.rejected([full, MESSAGE], [dict(kind="sequence", steps=[[MESSAGE]] * 64)])
        # Four (operator + 63 scalars) trees fit exactly in 256 expression nodes.
        rows = [assign("Ready", op("and", *([True] * 63)))] * 4
        self.flow.actions(rows, dict)
        self.rejected(
            rows + [assign("Ready", True)], [assign("Ready", op("and", *([True] * 65)))]
        )
        nested, condition = MESSAGE, True
        for _ in range(16):
            nested = dict(kind="delay", seconds=0.1, then=[nested])
            condition = op("not", condition)
        self.flow.actions([nested, assign("Ready", condition)], dict)
        self.rejected(
            [dict(kind="sequence", steps=[[nested]])],
            [assign("Ready", op("not", condition))],
        )


class FlowBindingTests(unittest.TestCase):
    def test_nested_impulse_activates_movable_body_and_rebinds_after_edit(self):
        body = dict(name="Prop", physics=dict(mass=0))
        source = dict(
            actor="Box", component="Mesh", physics=dict(movable=True, mass_kg=10)
        )
        impulse = dict(
            kind="add_impulse",
            actor="Box",
            component="Mesh",
            impulse=[0, 0, 200],
            velocity_change=True,
        )
        wait = dict(kind="delay", seconds=0.1, then=[impulse])
        rule = dict(event="begin_play", actions=[branch(dict(get="Ready"), [wait], [])])
        broken = dict(event="begin_play", actions=[MESSAGE, assign("Missing", False)])
        data = dict(gameplay_variables=VARIABLES, gameplay=[broken, rule])
        doc, skipped = dict(actors=[body]), Counter()
        stats = unreal_gameplay.attach(data, doc, [(source, body)], [], skipped)
        self.assertEqual(skipped["Unbound Level Blueprint chain"], 1)
        self.assertEqual(
            stats,
            dict(
                gameplay_rules=1,
                gameplay_actions=3,
                gameplay_variables=4,
                start_frozen=1,
            ),
        )
        self.assertEqual(body["physics"], dict(mass=10, start_frozen=True))
        body["physics"]["mass"] = 20
        nodes = list(walk_actions(unreal_gameplay.cook(doc)[0]["actions"]))
        self.assertEqual(nodes[-1]["impulse"], [0, 40, 0])
        doc["gameplay_variables"] = []
        with self.assertRaisesRegex(ValueError, "Unknown Level Blueprint variable"):
            unreal_gameplay.cook(doc)

    def test_level_budget_counts_nested_nodes_and_skips_whole_excess_chain(self):
        rule = dict(
            event="begin_play", actions=[branch(True, [MESSAGE] * 32, [MESSAGE] * 31)]
        )
        data = dict(gameplay=[rule] * 65)
        doc, skipped = dict(actors=[]), Counter()
        stats = unreal_gameplay.attach(data, doc, [], [], skipped)
        self.assertEqual(stats, dict(gameplay_rules=64, gameplay_actions=4096))
        self.assertEqual(skipped["Unbound Level Blueprint chain"], 1)
        self.assertEqual(len(unreal_gameplay.cook(doc)), 64)
        doc["gameplay"].append(rule)
        with self.assertRaisesRegex(ValueError, "4096"):
            unreal_gameplay.cook(doc)


if __name__ == "__main__":
    unittest.main()
