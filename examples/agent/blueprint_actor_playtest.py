"""Generate checks for a converted ActorLab project using its instance names.

    python3 examples/agent/blueprint_actor_playtest.py ./ActorWeb > actor-steps.json
    ./schwartz --project ./ActorWeb playtest --steps "$PWD/actor-steps.json" --json

Both the custom event and the parameterless function version of BP_Pulse
should pass. The expected overrides come from the authored fixture, independent
of what the converter actually stored for each member.
"""

import argparse
import json
from pathlib import Path


def steps(doc):
    # Rebuilding ActorLab may change both UE object IDs. Resolve each instance
    # by its unique bound physics target, never by declaration or spawn order.
    owners = {}
    for actor in doc.get("gameplay_actors", []):
        bodies = actor.get("bodies", [])
        if len(bodies) != 1 or bodies[0] in owners:
            raise ValueError("Expected one distinct physics body per BP_Pulse actor")
        owners[bodies[0]] = actor["name"]
    if set(owners) != {"Cyan", "Amber"} or len(set(owners.values())) != 2:
        raise ValueError(
            "Expected two bound ActorLab instances targeting Cyan and Amber"
        )

    start = dict(rulesFired=0)
    launch = dict(rulesFired=2)
    airborne = dict(rulesFired=2)
    release = dict(rulesFired=2)
    repeat = dict(rulesFired=4, gameplayErrors=0)
    for target, owner in owners.items():
        heavy = target == "Amber"
        count = f"variable.{owner}.LaunchCount"
        body = f"body.{target}"
        start[count] = 0
        start[f"variable.{owner}.bHeavy"] = heavy
        start[body + ".simulating"] = False
        start[body + ".y"] = dict(min=0.55, max=0.57)
        launch[count] = airborne[count] = release[count] = 1
        launch[body + ".simulating"] = True
        # The first measured frame already includes one tick of gravity.
        speed = 4.2 if heavy else 6.5
        launch[body + ".speed"] = dict(min=speed - 0.25, max=speed)
        # 18 frames at 60 Hz. Allow for fixed-step integration and damping.
        height = 0.56 + speed * 0.3 - 0.5 * 9.8 * 0.3**2
        airborne[body + ".y"] = dict(
            min=round(height - 0.08, 3), max=round(height + 0.08, 3)
        )
        repeat[count] = 2
        repeat[body + ".speed"] = dict(min=4.8 if heavy else 9.4)
    return [
        dict(frames=2, expect=start),
        dict(frames=1, pressKey="KeyJ", expect=launch),
        dict(frames=17, expect=airborne),
        dict(frames=1, releaseKey="KeyJ", expect=release),
        dict(frames=1, pressKey="KeyJ", expect=repeat),
    ]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Generate an ActorLab playtest on stdout."
    )
    parser.add_argument("converted_folder", type=Path, metavar="CONVERTED_FOLDER")
    args = parser.parse_args()
    try:
        project = (args.converted_folder / "schwartz.json").read_text(encoding="utf-8")
        print(json.dumps(steps(json.loads(project)), indent=2))
    except (OSError, ValueError, KeyError) as exc:
        parser.error(str(exc))
