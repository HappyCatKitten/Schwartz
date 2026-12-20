"""Bind compiled Level Blueprint chains to cooked game objects."""

import re

from .chaos import attached_bodies, flag, xyz
from .project import number, vector
from .unreal_flow import Flow, walk_actions

KEYS = {c: "Key" + c for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ"}
KEYS.update(
    {
        word: f"Digit{i}"
        for i, word in enumerate(
            "Zero One Two Three Four Five Six Seven Eight Nine".split()
        )
    }
)
KEYS.update(
    SpaceBar="Space",
    Enter="Enter",
    Left="ArrowLeft",
    Right="ArrowRight",
    Up="ArrowUp",
    Down="ArrowDown",
    BackSpace="Backspace",
)
OVERLAPS = ("begin_overlap", "end_overlap")
EDGES = ("key_pressed", "key_released")


def _level(value):
    # Destinations are package *identifiers*. Only the generated launcher can
    # resolve them, and only to a successfully converted map in this build.
    if (
        not isinstance(value, str)
        or len(value) > 512
        or not re.fullmatch(r"(?:/Game/(?:[\w-]+/)*)?[\w-]+", value, re.I)
    ):
        raise ValueError("OpenLevel needs a map name or /Game package")
    return value


def _unique(items):
    result = {}
    for key, value in items:
        result[key] = value if key not in result else None
    return result


class _Bindings:
    def __init__(self, doc, data=None, mapped=()):
        chaos = doc.get("chaos", {})
        volumes = chaos.get("channels", {}).get("volumes", [])
        self.from_ue = data is not None
        self.flow = Flow((data if self.from_ue else doc).get("gameplay_variables", []))
        self.triggers = {v["name"] for v in volumes}
        self.attached = attached_bodies(chaos)
        self.fields = {f["name"] for f in chaos.get("fields", [])}
        self.masses = {
            a["name"]: a["physics"].get("mass", 0)
            for a in doc["actors"]
            if "physics" in a
        }
        self.movable = {}
        if self.from_ue:
            # Static actors must remain static. Only movable, physics-enabled
            # components may be activated by an imported SetSimulatePhysics.
            for row, actor in mapped:
                source = row.get("physics") or {}
                key = actor["name"]
                if (
                    key in self.masses
                    and not self.masses[key]
                    and isinstance(source, dict)
                    and source.get("movable") is True
                    and chaos.get("channels", {})
                    .get("filters", {})
                    .get(key, {})
                    .get("simulation", True)
                ):
                    self.movable[key] = source.get("mass_kg")
            self.trigger_names = _unique(
                (raw["name"], v["name"])
                for raw, v in zip(data.get("trigger_volumes", []), volumes)
            )
            self.body_names = _unique(
                ((row.get("actor"), row.get("component")), a["name"])
                for row, a in mapped
                if "physics" in a
            )

    def action(self, raw):
        if not isinstance(raw, dict):
            raise ValueError("Invalid gameplay action")
        kind = raw.get("kind")
        if kind == "print_string":
            text = raw.get("text")
            if not isinstance(text, str) or len(text) > 2048:
                raise ValueError("PrintString needs at most 2048 characters")
            return dict(kind=kind, text=text)
        if kind == "open_level":
            return dict(kind=kind, level=_level(raw.get("level")))
        target = raw.get("target")
        if (
            kind in ("fire_impulse", "add_impulse", "set_simulate_physics")
            and self.from_ue
        ):
            owner, component = raw.get("actor"), raw.get("component")
            if not (
                isinstance(owner, str)
                and owner
                and isinstance(component, str)
                and component
            ):
                raise ValueError("Expected a placed component")
            target = (
                f"{owner}.{component}"
                if kind == "fire_impulse"
                else self.body_names.get((owner, component))
            )
        if kind == "fire_impulse":
            if target not in self.fields:
                raise ValueError(f"Unknown radial field {target}")
            return dict(kind=kind, target=target)
        if kind in ("set_simulate_physics", "add_impulse"):
            mass = self.masses.get(target, 0)
            if target in self.movable:
                if target in self.attached:
                    raise ValueError(f"{target} cannot activate while constrained")
                measured = self.movable[target]
                mass = number(
                    measured if measured is not None else 1,
                    0.0001,
                    1e9,
                    "activation mass",
                )
            if kind == "set_simulate_physics":
                if target in self.attached or mass <= 0 or "simulate" not in raw:
                    raise ValueError(
                        f"SetSimulatePhysics requires an unconstrained movable prop, got {target}"
                    )
                return dict(kind=kind, target=target, simulate=flag(raw, "simulate"))
            if mass <= 0:
                raise ValueError(
                    f"AddImpulse needs a unique simulated body, got {target}"
                )
            amount = raw.get("impulse")
            impulse = (
                xyz(amount, 0.01)
                if self.from_ue
                else vector(amount, -1e6, 1e6, "impulse")
            )
            velocity = flag(raw, "velocity_change")
            delta = max(map(abs, impulse)) / (1 if velocity else mass)
            if delta > 99999:
                raise ValueError("Impulse exceeds the physics velocity budget")
            if not self.from_ue and velocity:
                impulse = [v * mass for v in impulse]
            return dict(
                kind=kind,
                target=target,
                impulse=impulse,
                velocity_change=velocity and self.from_ue,
            )
        raise ValueError(f"Unsupported action {kind}")

    def rule(self, raw):
        if not isinstance(raw, dict):
            raise ValueError("Expected a Level Blueprint event")
        event = raw.get("event")
        out = dict(event=event)
        if event in OVERLAPS:
            trigger = (
                self.trigger_names.get(raw.get("actor"))
                if self.from_ue
                else raw.get("trigger")
            )
            if trigger not in self.triggers:
                raise ValueError(f"Missing or ambiguous trigger {trigger}")
            out["trigger"] = trigger
        elif event in EDGES:
            code = KEYS.get(raw.get("key")) if self.from_ue else raw.get("code")
            if code not in KEYS.values():
                raise ValueError(f"Unsupported keyboard key {raw.get('key', code)}")
            out["code"] = code
        elif event != "begin_play":
            raise ValueError(f"Unsupported event {event}")
        actions = raw.get("actions")
        if not isinstance(actions, list) or not 1 <= len(actions) <= 64:
            raise ValueError("Expected 1–64 actions per event")
        out["actions"] = self.flow.actions(actions, self.action)
        return out


def _rules(source):
    rules = source["gameplay"]
    if not isinstance(rules, list) or len(rules) > 512:
        raise ValueError("Expected up to 512 Level Blueprint rules")
    return rules


def attach(data, doc, mapped, issues, skipped):
    try:
        bindings = _Bindings(doc, data, mapped)
    except (ValueError, TypeError) as exc:
        issues.append(f"Skipped Level Blueprint with invalid member variables. {exc}")
        skipped["Invalid Level Blueprint variables"] += len(_rules(data))
        return {}
    accepted, count = [], 0
    for i, raw in enumerate(_rules(data)):
        try:
            rule = bindings.rule(raw)
            if count + bindings.flow.count > 4096:
                raise ValueError("Exceeded 4096 actions per level")
        except (ValueError, TypeError) as exc:
            issues.append(f"Skipped Level Blueprint chain {i + 1}. {exc}")
            skipped["Unbound Level Blueprint chain"] += 1
            continue
        accepted.append(rule)
        count += bindings.flow.count
    if not accepted:
        return {}
    activated = {
        a["target"]
        for rule in accepted
        for a in walk_actions(rule["actions"])
        if a["kind"] in ("add_impulse", "set_simulate_physics")
    }
    for actor in doc["actors"]:
        key = actor["name"]
        if key in activated and key in bindings.movable:
            mass = bindings.movable[key]
            if mass is None:
                issues.append(
                    f"{key} had no measured physics mass. Assigned 1 kg for activation."
                )
            actor["physics"].update(mass=mass or 1, start_frozen=True)
    # OnActorBegin/EndOverlap fire once per owning actor, even if several
    # mesh components enter one volume. Keep per-component physics telemetry.
    if any(rule["event"] in OVERLAPS for rule in accepted):
        groups = {}
        for row, actor in mapped:
            if row.get("actor") and "physics" in actor:
                groups.setdefault(row["actor"], []).append(actor["name"])
        if compound := [names for names in groups.values() if len(names) > 1]:
            doc["chaos"]["channels"]["actor_groups"] = compound
    doc["gameplay"] = accepted
    stats = dict(gameplay_rules=len(accepted), gameplay_actions=count)
    if bindings.flow.variables:
        doc["gameplay_variables"] = bindings.flow.variables
        stats["gameplay_variables"] = len(bindings.flow.variables)
    if frozen := len(activated.intersection(bindings.movable)):
        stats["start_frozen"] = frozen
    return stats


def cook(doc):
    # Validate a second time after editing. A stale body reference must not
    # silently redirect an impulse to a different object.
    bindings = _Bindings(doc)
    rows = [bindings.rule(r) for r in _rules(doc)]
    if sum(1 for r in rows for _ in walk_actions(r["actions"])) > 4096:
        raise ValueError("Exceeded 4096 actions per level")
    return rows
