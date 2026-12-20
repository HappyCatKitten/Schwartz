"""Translate a bounded Enhanced Input walking graph from saved editor data.

Use the actual action objects and execution/data connections. Asset names, event
labels and developer-chosen function names are not movement conventions.
"""

import json


class Graph:
    def __init__(self, rows):
        if not isinstance(rows, list):
            raise ValueError("Player graph exceeded the input reader budget")
        self.nodes = {row["id"]: row for row in rows}
        self.inputs = {}
        for node in rows:
            for link in node["links"]:
                if not link["exec"]:
                    key = (link["to"], link["pin"])
                    self.inputs[key] = (
                        (node, link["from"]) if key not in self.inputs else (None, None)
                    )

    def source(self, node, pin):
        for _ in range(32):
            node, pin = self.inputs.get((node["id"], pin), (None, None))
            if not node or node["kind"] != "K2Node_Knot":
                return node, pin
            pin = "InputPin"
        return None, None

    def next(self, node, output):
        for _ in range(32):
            links = [e for e in node["links"] if e["exec"] and e["from"] == output]
            if len(links) != 1:
                return None
            node = self.nodes.get(links[0]["to"])
            if not node or node["kind"] != "K2Node_Knot":
                return node
            output = "OutputPin"
        return None

    def contexts(self):
        # Follow unconditional startup and Player 0's local branch. Do not
        # assume a context is active just because the project contains it.
        stack = [
            self.next(n, "then")
            for n in self.nodes.values()
            if n.get("event") == "ReceiveBeginPlay"
        ]
        visited = set()
        while stack:
            node = stack.pop()
            if not node or node["id"] in visited:
                continue
            visited.add(node["id"])
            if node["kind"] == "K2Node_ExecutionSequence":
                stack.extend(
                    self.next(node, link["from"])
                    for link in node["links"]
                    if link["exec"]
                )
            elif node["kind"] == "K2Node_IfThenElse":
                guard, _ = self.source(node, "Condition")
                if _call(guard, "Controller", "IsLocalPlayerController"):
                    stack.append(self.next(node, "then"))
            elif _call(node, "KismetSystemLibrary", "DelayUntilNextFrame"):
                stack.append(self.next(node, "then"))
            elif (
                node.get("call") == "AddMappingContext"
                and node.get("owner")
                == "/Script/EnhancedInput.EnhancedInputSubsystemInterface"
                and "context" in node
            ):
                yield node["context"]
                stack.append(self.next(node, "then"))

    def move(self, action):
        # Recognise two self AddMovementInput calls wired directly or through
        # one local function. Match X/Y to the actual right and forward vectors.
        call = self.next(action, "Triggered")
        if not call:
            return None
        entry = None
        if _call(call, "Pawn", "AddMovementInput"):
            step = call
        else:
            if not call.get("call") or (call["id"], "self") in self.inputs:
                return None
            matches = [
                n
                for n in self.nodes.values()
                if n["graph"] == call["call"] and n["kind"] == "K2Node_FunctionEntry"
            ]
            if len(matches) != 1:
                return None
            entry = matches[0]
            step = self.next(entry, "then")
        axes = {}
        for _ in range(2):
            if (
                not _call(step, "Pawn", "AddMovementInput")
                or (step["id"], "self") in self.inputs
            ):
                return None
            vector, _ = self.source(step, "WorldDirection")
            if not vector or (vector["id"], "self") in self.inputs:
                return None
            value, pin = self.source(step, "ScaleValue")
            if entry is not None and value is entry:
                value, pin = self.source(call, pin)
            if value is not action or pin not in ("ActionValue_X", "ActionValue_Y"):
                return None
            if _call(vector, "Actor", "GetActorRightVector"):
                axes[pin[-1]] = "right"
            elif _call(vector, "Actor", "GetActorForwardVector"):
                axes[pin[-1]] = "forward"
            step = self.next(step, "then")
        if step is None and set(axes.values()) == {"right", "forward"}:
            return axes
        return None

    def bindings(self):
        found = {}
        for node in self.nodes.values():
            if "action" not in node:
                continue
            start = self.next(node, "Started")
            if (
                _call(start, "Character", "Jump")
                and (start["id"], "self") not in self.inputs
            ):
                binding = "jump"
            else:
                binding = self.move(node)
            if binding:
                path = node["action"]
                if path in found and found[path] != binding:
                    raise ValueError("Conflicting movement graph bindings")
                found[path] = binding
        return found


def _call(node, owner, name):
    return (
        node
        and node.get("call") == name
        and node.get("owner") == "/Script/Engine." + owner
    )


def _direction(binding, modifiers):
    axis, sign = "X", 1
    for modifier in modifiers:
        kind = modifier.get_class().get_name()
        if kind == "InputModifierSwizzleAxis":
            order = modifier.get_editor_property("order").name
            if order != "YXZ":
                raise ValueError(f"Unsupported movement axis order {order}")
            axis = "Y" if axis == "X" else "X"
        elif kind == "InputModifierNegate":
            if modifier.get_editor_property(axis.lower()):
                sign *= -1
        else:
            raise ValueError(f"Unsupported walking modifier {kind}")
    role = binding[axis]
    return role if sign > 0 else {"right": "left", "forward": "back"}[role]


def _keys(context, bindings):
    # UE 5.7+ stores the base mappings in a nested struct.
    try:
        table = context.get_editor_property("default_key_mappings")
    except Exception:
        table = context
    for row in table.get_editor_property("mappings"):
        action = row.get_editor_property("action")
        if not action or action.get_path_name() not in bindings:
            continue
        key = str(row.get_editor_property("key").get_editor_property("key_name"))
        if not (
            len(key) == 1
            and "A" <= key <= "Z"
            or key in ("Left", "Right", "Up", "Down", "SpaceBar", "Enter", "BackSpace")
        ):
            continue
        binding = bindings[action.get_path_name()]
        modifiers = list(row.get_editor_property("modifiers")) + list(
            action.get_editor_property("modifiers")
        )
        triggers = list(row.get_editor_property("triggers")) + list(
            action.get_editor_property("triggers")
        )
        kinds = {t.get_class().get_name() for t in triggers}
        if binding == "jump":
            if modifiers or kinds not in (
                set(),
                {"InputTriggerPressed"},
                {"InputTriggerPressed", "InputTriggerReleased"},
            ):
                raise ValueError("Unsupported jump modifiers or triggers")
            role = "jump"
        else:
            if triggers:
                raise ValueError("Unsupported movement action triggers")
            role = _direction(binding, modifiers)
        yield key, role, action.get_path_name()


def collect(ue, pawn, controller):
    reader = getattr(ue, "SchwartzInputLibrary", None)
    if not reader:
        return None
    char = Graph(json.loads(reader.read_input_graph(pawn)))
    actions = char.bindings()
    if not actions:
        return None
    contexts = set(char.contexts())
    if controller:
        contexts.update(
            Graph(json.loads(reader.read_input_graph(controller))).contexts()
        )
    mappings, used = {}, []
    for path in sorted(contexts):
        context = ue.load_asset(path)
        if not context or not isinstance(context, ue.InputMappingContext):
            continue
        for key, role, asset in _keys(context, actions):
            if key in mappings and mappings[key]["role"] != role:
                raise ValueError(f"Conflicting walking actions for {key}")
            mappings[key] = {"role": role, "action": asset}
            if path not in used:
                used.append(path)
    if {r["role"] for r in mappings.values()} != {
        "forward",
        "back",
        "left",
        "right",
        "jump",
    }:
        raise ValueError("No complete static walking and jump context")
    return {"contexts": used, "mappings": mappings}
