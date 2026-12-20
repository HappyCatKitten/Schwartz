"""Check input extraction by reference, direction and physical key behaviour."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as Stub

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_input as ui
from tools.agent.chaos_character import validate
from tools.agent.checks import run_browser
from tools.agent.packager import build
from tools.agent.project import NAME, write, read
from tools.agent.unreal import convert_scene


def node(name, kind="K2Node_CallFunction", graph="Events", **kwargs):
    return dict(id=name, kind=kind, graph=graph, links=[], **kwargs)


def wire(a, b, output="then", pin="execute", execution=True):
    a["links"].append({"from": output, "to": b["id"], "pin": pin, "exec": execution})


def modifier(kind, **props):
    return Stub(
        get_class=lambda: Stub(get_name=lambda: "InputModifier" + kind),
        get_editor_property=props.__getitem__,
    )


class WalkingGraph(unittest.TestCase):
    def test_move_uses_saved_vectors_and_data_pins(self):
        path = "/Game/Custom.Input"
        action = node("evt", "K2Node_EnhancedInputAction", action=path)
        call = node("movement", call="LocalHelper")
        entry = node("start", "K2Node_FunctionEntry", "LocalHelper")
        right = node(
            "r",
            graph="LocalHelper",
            call="AddMovementInput",
            owner="/Script/Engine.Pawn",
        )
        forward = node(
            "f",
            graph="LocalHelper",
            call="AddMovementInput",
            owner="/Script/Engine.Pawn",
        )
        rv = node("rv", call="GetActorRightVector", owner="/Script/Engine.Actor")
        fv = node("fv", call="GetActorForwardVector", owner="/Script/Engine.Actor")
        reroute = node("knot", "K2Node_Knot")
        rows = [action, call, entry, right, forward, rv, fv, reroute]
        wire(action, call, "Triggered")
        wire(action, call, "ActionValue_Y", "P", False)
        wire(action, call, "ActionValue_X", "Q", False)
        wire(entry, right)
        wire(right, forward)
        wire(entry, reroute, "P", "InputPin", False)
        wire(reroute, right, "OutputPin", "ScaleValue", False)
        wire(entry, forward, "Q", "ScaleValue", False)
        wire(rv, right, "ReturnValue", "WorldDirection", False)
        wire(fv, forward, "ReturnValue", "WorldDirection", False)
        self.assertEqual(
            ui.Graph(rows).bindings(), {path: {"Y": "right", "X": "forward"}}
        )
        rv["owner"] = "/Game/Other"
        self.assertFalse(ui.Graph(rows).bindings())

    def test_only_contexts_activated_at_start(self):
        event = node("a", "K2Node_Event", event="ReceiveBeginPlay")
        gate = node("b", "K2Node_IfThenElse")
        guard = node(
            "c", call="IsLocalPlayerController", owner="/Script/Engine.Controller"
        )

        def activation(name):
            return node(
                name,
                call="AddMappingContext",
                owner="/Script/EnhancedInput.EnhancedInputSubsystemInterface",
                context=name,
            )

        bound, orphan = activation("active"), activation("unused")
        rows = [event, gate, guard, bound, orphan]
        wire(event, gate)
        wire(guard, gate, "ReturnValue", "Condition", False)
        wire(gate, bound)
        wire(gate, orphan, "else")
        self.assertEqual(list(ui.Graph(rows).contexts()), ["active"])
        guard["call"] = "SomeCondition"
        self.assertEqual(list(ui.Graph(rows).contexts()), [])

    def test_jump_matches_native_method_and_activation_edge(self):
        event = node("evt", "K2Node_EnhancedInputAction", action="/Game/Boost.Boost")
        jump = node("call", call="Jump", owner="/Script/Engine.Character")
        wire(event, jump, "Started")
        self.assertEqual(ui.Graph([event, jump]).bindings(), {event["action"]: "jump"})
        event["links"][0]["from"] = "Completed"
        self.assertFalse(ui.Graph([event, jump]).bindings())

    def test_ordered_modifiers_only(self):
        axis = {"X": "right", "Y": "forward"}
        swap = modifier("SwizzleAxis", order=Stub(name="YXZ"))
        negate = modifier("Negate", x=False, y=True)
        self.assertEqual(ui._direction(axis, [swap, negate]), "back")
        self.assertEqual(ui._direction(axis, [negate, swap]), "forward")
        with self.assertRaisesRegex(ValueError, "modifier"):
            ui._direction(axis, [modifier("DeadZone")])
        with self.assertRaisesRegex(ValueError, "bindings"):
            validate({"radius": 0.3, "keys": {"KeyA": "sprint"}})

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_TEST_BROWSER") == "1"
        and os.getenv("SCHWARTZ_CHARACTER_SCENE"),
        "Set SCHWARTZ_TEST_BROWSER and SCHWARTZ_CHARACTER_SCENE",
    )
    def test_nondefault_keys_shared_and_consumed(self):
        source = Path(os.environ["SCHWARTZ_CHARACTER_SCENE"])
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "game"
            convert_scene(source, out, size=8)
            doc = read(out / NAME)
            doc["character"]["keys"] = dict(
                KeyI="forward",
                ArrowUp="forward",
                KeyK="back",
                KeyL="right",
                KeyJ="left",
                KeyP="jump",
            )
            doc["gameplay"] = [
                dict(
                    event="key_pressed",
                    code="KeyI",
                    consume_input=False,
                    actions=[dict(kind="print_string", text="Walking")],
                ),
                dict(
                    event="key_pressed",
                    code="KeyL",
                    consume_input=True,
                    actions=[dict(kind="print_string", text="Consumed")],
                ),
            ]
            write(out / NAME, doc)
            page = build(out, agent=True)["html"]
            steps = [
                dict(frames=45, expect=dict(grounded=True)),
                dict(
                    pressKey="KeyL",
                    frames=12,
                    expect=dict(lastMessage="Consumed", distance=dict(max=0.1)),
                ),
                dict(
                    pressKey="KeyI",
                    frames=18,
                    expect=dict(lastMessage="Walking", distance=dict(min=1.1)),
                ),
                dict(pressKey="ArrowUp", frames=3, expect=dict(distance=dict(min=0.2))),
                dict(releaseKey="KeyI", frames=12, expect=dict(distance=dict(min=0.9))),
                dict(releaseKey="ArrowUp", frames=15),
                dict(pressKey="KeyP", frames=14, expect=dict(grounded=False)),
                dict(releaseKey="KeyP", frames=52, expect=dict(grounded=True)),
            ]
            check = run_browser(
                dict(
                    mode="playtest",
                    html=page,
                    steps=steps,
                    output=tmp,
                    width=240,
                    height=136,
                ),
                Path(tmp),
            )
            self.assertTrue(
                check["passed"], json.dumps([r["failed"] for r in check["steps"]])
            )


if __name__ == "__main__":
    unittest.main()
