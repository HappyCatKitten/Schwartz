"""Bind Level Blueprint and placed Actor Blueprint chains to cooked objects."""

import re

from .chaos import attached_bodies, flag, xyz
from .project import number, vector
from .unreal_flow import Flow, actor_name, walk_actions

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


def _priority(rule, actor):
    if "input_priority" not in rule and "input_priority" not in actor:
        return None  # The level/pawn input stack is not reconstructed.
    value = rule.get("input_priority", actor.get("input_priority"))
    if (
        type(value) is not int
        or not -(2**31) <= value < 2**31
        or value != actor.get("input_priority", value)
    ):
        raise ValueError("Invalid or inconsistent input priority")
    return value


def _keyboard_conflicts(source, actors, from_ue):
    """Resolve static input consumption before discarding unsupported actions.

    UE consumes a key after processing an entire input component. A consuming
    Pressed binding can therefore mask Released on a lower component too.
    Never infer equal-priority stack order from the actor export order.
    """
    groups = {}
    for rule in _rules(source):
        if not isinstance(rule, dict) or rule.get("event") not in EDGES:
            continue
        key = rule.get("key" if from_ue else "code")
        owner = rule.get("owner")
        if isinstance(key, str) and (owner is None or isinstance(owner, str)):
            groups.setdefault(key, []).append((owner, rule))
    blockers = []
    for owner, actor in actors.items():
        if flag(actor, "block_input"):
            blockers.append((owner, {}))
        # A consuming binding can mask another actor even when its own
        # action chain could not be exported by the native reader.
        unsupported = actor.get("unsupported_keys", [])
        if not isinstance(unsupported, list):
            raise ValueError(f"Invalid unsupported key bindings on {owner}")
        for lost in unsupported:
            if not isinstance(lost, dict) or not isinstance(lost.get("key"), str):
                raise ValueError(f"Invalid unsupported key binding on {owner}")
            if lost["key"] in groups:
                groups[lost["key"]].append((owner, lost))
    rejected = {}
    for key, bindings in groups.items():
        priorities, consumers = {}, set()
        try:
            for owner, rule in bindings + blockers:
                priority = _priority(rule, actors.get(owner, {})) if owner else None
                if priorities.setdefault(owner, priority) != priority:
                    raise ValueError("Conflicting input priorities on the same actor")
                if flag(rule, "consume_input", True):
                    consumers.add(owner)
            if not consumers or len(priorities) == 1:
                continue
            if None in priorities.values():
                raise ValueError("Ambiguous input stack for a consumed key")
            top = max(priorities[owner] for owner in consumers)
            tied = sum(p == top for p in priorities.values()) > 1
            for owner, priority in priorities.items():
                if priority < top:
                    rejected[key, owner] = "Consumed by a higher priority actor"
                elif tied and priority == top:
                    rejected[key, owner] = "Ambiguous equal-priority input consumption"
        except ValueError as exc:
            for owner, _ in bindings:
                rejected[key, owner] = str(exc)
    return rejected


def _inventory(source, from_ue):
    """Use native object names, never editor labels or generated mesh names."""
    if "gameplay_actors" in source:
        rows = source["gameplay_actors"]
    elif from_ue:
        # A hand-authored interchange file may omit the native inventory.
        # Repeated events on one actor are normal, case aliases are ambiguous.
        owners = {
            rule["owner"]
            for rule in _rules(source)
            if isinstance(rule, dict) and isinstance(rule.get("owner"), str)
        }
        rows = [dict(name=owner) for owner in owners]
    else:
        return None
    if not isinstance(rows, list):
        raise ValueError("Expected an Actor Blueprint inventory")
    named = {}
    for row in rows:
        try:
            name = actor_name(row.get("name") if isinstance(row, dict) else None)
        except ValueError:
            if from_ue:
                # Unsupported inventory entries can have no playable rules.
                # Validate each rule's owner independently during binding.
                continue
            raise
        key = name.casefold()
        if key in named:
            if from_ue:
                named[key] = None  # Neither duplicate is a safe event target.
                continue
            raise ValueError(f"Duplicate Actor Blueprint instance {name}")
        named[key] = row
    return {row["name"]: row for row in named.values() if row is not None}


def _targets(actors):
    """Reconstruct the native-to-cooked links for self actions after editing."""
    bodies, triggers = {}, {}
    for owner, instance in actors.items():
        names, volumes = instance.get("bodies", []), instance.get("triggers", [])
        if not isinstance(names, list) or not isinstance(volumes, list):
            raise ValueError(f"Invalid actor bindings for {owner}")
        for body in names:
            if not isinstance(body, str) or body in bodies:
                raise ValueError(f"Invalid or duplicate body binding for {owner}")
            bodies[body] = owner
        for volume in volumes:
            if not isinstance(volume, dict) or not isinstance(
                volume.get("trigger"), str
            ):
                raise ValueError(f"Invalid trigger binding for {owner}")
            component = (
                actor_name(volume["component"]) if "component" in volume else None
            )
            if (owner, component) in triggers:
                raise ValueError(f"Duplicate trigger binding for {owner}")
            triggers[owner, component] = volume["trigger"]
    return bodies, triggers


def _members(rows, actors, errors):
    """Reject malformed instance defaults without discarding unrelated events."""
    if not isinstance(rows, list) or len(rows) > 4096:
        raise ValueError("Expected up to 4096 Blueprint variables")
    groups = {None: []}
    for row in rows:
        if not isinstance(row, dict) or "owner" not in row:
            groups[None].append(row)
        else:
            try:
                owner = actor_name(row["owner"])
            except ValueError:
                if errors is None:
                    raise
                continue
            groups.setdefault(owner, []).append(row)
    if len(groups) == 1:
        return Flow(groups[None])
    members, names = [], set()
    for owner, group in groups.items():
        try:
            if owner and actors is not None and owner not in actors:
                raise ValueError(f"Unknown Actor Blueprint instance {owner}")
            variables = Flow(group).variables
            keys = {v["name"].casefold() for v in variables}
            if keys & names:
                raise ValueError(f"Ambiguous variable in Actor Blueprint {owner}")
            members.extend(variables)
            names.update(keys)
        except ValueError as exc:
            if errors is None:
                raise
            errors[owner] = str(exc)
    return Flow(members)


class _Bindings:
    def __init__(self, doc, data=None, mapped=()):
        chaos = doc.get("chaos", {})
        volumes = chaos.get("channels", {}).get("volumes", [])
        self.from_ue = data is not None
        source = data if self.from_ue else doc
        self.actors = _inventory(source, self.from_ue)
        self.rejected_keys = _keyboard_conflicts(
            source, self.actors or {}, self.from_ue
        )
        self.errors = {}
        self.flow = _members(
            source.get("gameplay_variables", []),
            self.actors,
            self.errors if self.from_ue else None,
        )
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
            # OnActorOverlap requires a single unambiguous volume. Component
            # events may select one exact volume on a compound actor.
            triggers = []
            for raw, volume in zip(data.get("trigger_volumes", []), volumes):
                actor = raw.get("actor", raw["name"])
                key = volume["name"]
                triggers.append(
                    (
                        (actor, None),
                        key if raw.get("actor_overlap", True) is True else None,
                    )
                )
                if raw.get("component"):
                    triggers.append(((actor, raw["component"]), key))
            self.trigger_names = _unique(triggers)
            self.body_names = _unique(
                ((row.get("actor"), row.get("component")), a["name"])
                for row, a in mapped
                if "physics" in a
            )
        elif self.actors is not None:
            self.body_owners, self.trigger_names = _targets(self.actors)

    def action(self, raw, owner=None):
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
            actor, component = raw.get("actor"), raw.get("component")
            if not (
                isinstance(actor, str)
                and actor
                and isinstance(component, str)
                and component
            ):
                raise ValueError("Expected a placed component")
            if owner and actor != owner:
                raise ValueError(f"Expected a component of {owner}")
            target = (
                f"{actor}.{component}"
                if kind == "fire_impulse"
                else self.body_names.get((actor, component))
            )
        if kind == "fire_impulse":
            if target not in self.fields or (
                owner and not target.startswith(owner + ".")
            ):
                raise ValueError(f"Unknown radial field {target}")
            return dict(kind=kind, target=target)
        if kind in ("set_simulate_physics", "add_impulse"):
            if (
                owner
                and not self.from_ue
                and (self.actors is None or self.body_owners.get(target) != owner)
            ):
                raise ValueError(f"Body {target} does not belong to {owner}")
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
        owner = actor_name(raw["owner"]) if "owner" in raw else None
        if owner in self.errors:
            raise ValueError(self.errors[owner])
        if owner:
            if self.actors is not None and owner not in self.actors:
                raise ValueError(f"Unknown Actor Blueprint instance {owner}")
            out["owner"] = owner
        if event in OVERLAPS:
            component = None
            if "component" in raw:
                component = actor_name(raw["component"])
                out["component"] = component
            if self.from_ue:
                actor = raw.get("actor")
                if owner and actor != owner:
                    raise ValueError(f"Expected an overlap on {owner}")
                trigger = self.trigger_names.get((actor, component))
            else:
                trigger = raw.get("trigger")
                if owner and (
                    self.actors is None
                    or self.trigger_names.get((owner, component)) != trigger
                ):
                    raise ValueError(f"Trigger {trigger} does not belong to {owner}")
            if trigger not in self.triggers:
                raise ValueError(f"Missing or ambiguous trigger {trigger}")
            out["trigger"] = trigger
        elif event in EDGES:
            code = KEYS.get(raw.get("key")) if self.from_ue else raw.get("code")
            if code not in KEYS.values():
                raise ValueError(f"Unsupported keyboard key {raw.get('key', code)}")
            key = raw["key"] if self.from_ue else code
            if reason := self.rejected_keys.get((key, owner)):
                raise ValueError(f"{key}: {reason}")
            if "consume_input" in raw:
                out["consume_input"] = flag(raw, "consume_input")
            if owner:
                priority = _priority(raw, (self.actors or {}).get(owner, {}))
                if priority is not None:
                    out["input_priority"] = priority
            out["code"] = code
        elif event != "begin_play":
            raise ValueError(f"Unsupported event {event}")
        actions = raw.get("actions")
        if not isinstance(actions, list) or not 1 <= len(actions) <= 64:
            raise ValueError("Expected 1–64 actions per event")
        out["actions"] = self.flow.actions(
            actions, lambda action: self.action(action, owner), owner=owner
        )
        return out


def _rules(source):
    rules = source["gameplay"]
    if not isinstance(rules, list) or len(rules) > 512:
        raise ValueError("Expected up to 512 Level Blueprint rules")
    return rules


def _instances(rules):
    """Keep enough binding data to reject a stale or redirected target at cook."""
    actors = {}
    for rule in rules:
        if not (owner := rule.get("owner")):
            continue
        instance = actors.setdefault(owner, dict(name=owner))
        if "trigger" in rule:
            trigger = {k: rule[k] for k in ("trigger", "component") if k in rule}
            triggers = instance.setdefault("triggers", [])
            if trigger not in triggers:
                triggers.append(trigger)
        for action in walk_actions(rule["actions"]):
            if action["kind"] in ("add_impulse", "set_simulate_physics"):
                bodies = instance.setdefault("bodies", [])
                if action["target"] not in bodies:
                    bodies.append(action["target"])
    return actors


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
            owner = raw.get("owner") if isinstance(raw, dict) else None
            graph = f"Actor Blueprint {owner}" if owner else "Level Blueprint"
            issues.append(f"Skipped {graph} chain {i + 1}. {exc}")
            skipped[
                "Unbound Actor Blueprint chain"
                if owner
                else "Unbound Level Blueprint chain"
            ] += 1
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
    instances = _instances(accepted)
    if instances:
        doc["gameplay_actors"] = list(instances.values())
        stats["gameplay_actors"] = len(instances)
    variables = [
        v
        for v in bindings.flow.variables
        if "owner" not in v or v["owner"] in instances
    ]
    if variables:
        doc["gameplay_variables"] = variables
        stats["gameplay_variables"] = len(variables)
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
    # Input is delivered top down. Preserve source order for equal priorities
    # and keep the order of non-key events unaffected.
    return sorted(rows, key=lambda rule: rule.get("input_priority", 0), reverse=True)
