"""Type-check Blueprint flow without evaluating any project-supplied code.

Expressions are JSON scalars, variable reads, or operations on other expressions.
The same representation survives import and cooking. A read observes the current
value at execution time, including after a delay. A sequence starts each step in
order; a delay defers only its own continuation. Both branch arms are checked,
including arms unreachable under the initial values.
"""

import math

_NUMERIC = ("int", "float")
_MAX_ACTIONS = 64
_MAX_DEPTH = 16


def walk_actions(actions):
    """Visit validated action nodes in preorder, including every continuation."""
    for action in actions:
        yield action
        kind = action["kind"]
        if kind in ("branch", "delay"):
            yield from walk_actions(action["then"])
        if kind == "branch":
            yield from walk_actions(action["else"])
        elif kind == "sequence":
            for step in action["steps"]:
                yield from walk_actions(step)


def _literal(value):
    # JSON booleans are distinct from integers, even though bool subclasses int.
    if type(value) is bool:
        return "bool"
    if type(value) is int and -(2**31) <= value < 2**31:
        return "int"
    if type(value) is float and math.isfinite(value):
        return "float"
    if isinstance(value, str) and len(value) <= 2048:
        value.encode("utf-8")  # Reject unpaired surrogates before project write.
        return "string"
    raise ValueError(
        "Expected bool, int32, finite float or string up to 2048 characters"
    )


def _assign(name, expected, actual):
    if actual != expected and (expected, actual) != ("float", "int"):
        raise ValueError(f"Variable {name} needs {expected}, got {actual}")


def actor_name(value):
    """Unreal object name, distinct from a possibly duplicated display label."""
    if (
        not isinstance(value, str)
        or not 1 <= len(value) <= 256
        or value != value.strip()
        or not value.isprintable()
        or "." in value
    ):
        raise ValueError("Invalid Blueprint actor name")
    return value


def _local(key, owner, label):
    """Validate a member or latent node and remove the exact instance prefix."""
    prefix = owner + "." if owner else ""
    if isinstance(key, str) and key.startswith(prefix):
        local = key[len(prefix) :]
        if 1 <= len(local) <= 128 and local == local.strip() and local.isprintable():
            return local
    raise ValueError(f"Invalid Blueprint {label} for {owner or 'level'}")


def _result(op, types):
    """Infer a result without coercions except widening integers to floats."""
    size = len(types)
    numeric = all(t in _NUMERIC for t in types)
    if op == "not" and types == ["bool"]:
        return "bool"
    if op in ("and", "or") and size >= 2 and all(t == "bool" for t in types):
        return "bool"
    if op in ("eq", "ne") and size == 2 and (numeric or types[0] == types[1]):
        return "bool"
    if op in ("lt", "le", "gt", "ge") and size == 2 and numeric:
        return "bool"
    if numeric and (
        (op == "sub" and size == 2) or (op in ("add", "mul") and size >= 2)
    ):
        return "float" if "float" in types else "int"
    raise ValueError(f"Unsupported Blueprint operation or operand types for {op}")


class Flow:
    """Bind instance-specific defaults and validate each event chain as one unit.

    Names must be unique ignoring case, as in Unreal. Reads and writes use the
    declared spelling. Per-event budgets include all descendants across steps
    and branches. The caller sums count across accepted events for the level.
    """

    def __init__(self, variables):
        if not isinstance(variables, list) or len(variables) > 4096:
            raise ValueError("Expected up to 4096 Blueprint variables")
        self.count = 0
        self.variables = []
        self._types = {}
        names = set()
        for row in variables:
            if not isinstance(row, dict):
                raise ValueError("Expected a Blueprint variable")
            owner = actor_name(row["owner"]) if "owner" in row else None
            name, kind, value = row.get("name"), row.get("type"), row.get("value")
            _local(name, owner, "variable name")
            scope = self._types.setdefault(owner, {})
            if len(scope) >= 256:
                raise ValueError("Expected up to 256 variables per Blueprint instance")
            if name.casefold() in names:
                raise ValueError(f"Duplicate Blueprint variable {name}")
            _assign(name, kind, _literal(value))
            names.add(name.casefold())
            scope[name] = kind
            member = dict(name=name, type=kind, value=value)
            if owner:
                member["owner"] = owner
            self.variables.append(member)

    def _type(self, name, owner):
        scope = self._types.get(owner, {})
        if not isinstance(name, str) or name not in scope:
            label = f"Actor {owner}" if owner else "Level"
            raise ValueError(f"Unknown {label} Blueprint variable {name}")
        return scope[name]

    def _expr(self, value, owner, depth=0):
        self._expr_nodes += 1
        if self._expr_nodes > 256 or depth > _MAX_DEPTH:
            raise ValueError(
                "Exceeded 256 expression nodes per event or 16 nested operations"
            )
        if not isinstance(value, dict):
            return value, _literal(value)
        if value.keys() == {"get"}:
            return dict(get=value["get"]), self._type(value["get"], owner)
        args = value.get("args")
        if (
            not value.keys() <= {"op", "args", "numeric"}
            or not isinstance(value.get("op"), str)
            or not isinstance(args, list)
            or not 1 <= len(args) <= 64
        ):
            raise ValueError("Expected a Blueprint expression with 1–64 operands")
        op = value["op"]
        pairs = [self._expr(arg, owner, depth + 1) for arg in args]
        result = _result(op, [kind for _, kind in pairs])
        expr = dict(op=op, args=[arg for arg, _ in pairs])
        if result in _NUMERIC:
            # JavaScript parses 1.0 and 1 identically. Recompute the numeric
            # mode from operands even when recooking an annotated expression.
            expr["numeric"] = result
        return expr, result

    def actions(self, raw, leaf, *, owner=None):
        """Return a fresh tree with basic actions lowered through leaf(action).

        count is for this chain only. A rejected chain contributes no actions.
        """
        self.count = self._expr_nodes = 0
        if owner is not None:
            actor_name(owner)

        def block(rows, depth=0, allow_empty=False):
            if depth > _MAX_DEPTH:
                raise ValueError("Exceeded 16 levels of nested Blueprint actions")
            if (
                not isinstance(rows, list)
                or (not rows and not allow_empty)
                or self.count + len(rows) > _MAX_ACTIONS
            ):
                raise ValueError(
                    "Expected 1–64 actions per event including nested actions"
                )
            self.count += len(rows)
            return [lower(row, depth + 1) for row in rows]

        def lower(row, depth):
            if not isinstance(row, dict):
                raise ValueError("Invalid gameplay action")
            kind = row.get("kind")
            if kind == "set_variable":
                name = row.get("name")
                expected = self._type(name, owner)
                value, actual = self._expr(row.get("value"), owner)
                _assign(name, expected, actual)
                return dict(kind=kind, name=name, value=value)
            if kind == "branch":
                condition, actual = self._expr(row.get("condition"), owner)
                if actual != "bool":
                    raise ValueError("Branch condition must be bool")
                yes = block(row.get("then"), depth, allow_empty=True)
                no = block(row.get("else"), depth, allow_empty=True)
                if not yes and not no:
                    raise ValueError("Expected a connected branch output")
                return {"kind": kind, "condition": condition, "then": yes, "else": no}
            if kind == "sequence":
                steps = row.get("steps")
                if not isinstance(steps, list) or not 1 <= len(steps) <= _MAX_ACTIONS:
                    raise ValueError("Expected 1–64 sequence steps")
                return dict(kind=kind, steps=[block(step, depth) for step in steps])
            if kind == "delay":
                seconds = row.get("seconds")
                if type(seconds) not in (int, float) or not 0 <= seconds <= 3600:
                    raise ValueError("Delay needs 0–3600 seconds")
                delay = dict(
                    kind=kind, seconds=seconds, then=block(row.get("then"), depth)
                )
                # One physical Delay node can be reached from multiple events.
                if "id" in row:
                    key = row["id"]
                    # The separator belongs to the owner prefix only, keeping
                    # a level Delay distinct from every instance of that node.
                    if "." in _local(key, owner, "delay identity"):
                        raise ValueError("Invalid Blueprint delay identity")
                    delay["id"] = key
                return delay
            return leaf(row)

        try:
            return block(raw)
        except (ValueError, TypeError):
            self.count = 0
            raise
