"""Resolve player zero's initial pawn from editor data, without entering PIE."""

import math
import os
import re


def prop(obj, key, fallback=None):
    try:
        return obj.get_editor_property(key)
    except Exception:
        return getattr(obj, key, fallback)


def player_zero(pawn):
    mode = prop(pawn, "auto_possess_player")
    return str(getattr(mode, "name", mode)).replace("_", "").casefold() == "player0"


def load_mode(u, value):
    """Accept an object path, never a shell argument, module or script filename."""
    value = value.strip().strip('"')
    if "'" in value:
        prefix, _, path = value.partition("'")
        if prefix not in (
            "Class",
            "BlueprintGeneratedClass",
            "/Script/Engine.BlueprintGeneratedClass",
        ) or not path.endswith("'"):
            raise ValueError("Invalid game mode class reference")
        value = path[:-1]
    if not re.fullmatch(r"/[\w-]+(?:/[\w-]+)+(?:\.[\w-]+)?", value):
        raise ValueError("Invalid game mode class path")
    if "." not in value:
        if value.startswith("/Script/"):
            raise ValueError("Expected /Script/Module.Class")
        value += "." + value.rsplit("/", 1)[-1] + "_C"
    mode = u.load_class(None, value)
    if not mode:
        raise ValueError(f"Could not load {value}")
    return mode


def prefer(vehicles, player):
    # The browser player follows the first cooked vehicle.
    others = list(vehicles.items())
    chosen = vehicles[player]
    vehicles.clear()
    vehicles[player] = chosen
    vehicles.update((name, record) for name, record in others if name != player)


def character(u, pawn, anchor, record, warnings, controller=None):
    """Read the standing capsule and native movement defaults without starting PIE."""
    move = pawn.get_component_by_class(u.CharacterMovementComponent)
    capsule = pawn.get_component_by_class(u.CapsuleComponent)
    if not move or not capsule:
        raise ValueError("The character needs a capsule and CharacterMovement")
    mode = prop(move, "default_land_movement_mode")
    if mode is not None and not str(getattr(mode, "name", mode)).endswith("WALKING"):
        raise ValueError("Default land movement is not walking")
    p = anchor.get_actor_location()
    floor = prop(move, "walkable_floor_angle", 44.765)
    record["character"] = {
        "p": [p.x, p.y, p.z],
        "yaw": anchor.get_actor_rotation().yaw,
        "radius": capsule.get_scaled_capsule_radius(),
        "half_height": capsule.get_scaled_capsule_half_height(),
        "base_eye_height": prop(pawn, "base_eye_height", 64),
        "max_walk_speed": prop(move, "max_walk_speed"),
        "jump_z_velocity": prop(move, "jump_z_velocity")
        if prop(pawn, "jump_max_count", 1)
        else 0,
        "gravity_scale": prop(move, "gravity_scale", 1),
        "max_step_height": prop(move, "max_step_height", 45),
        "walkable_floor_z": max(0, math.cos(math.radians(floor))),
    }
    record["status"] = "placed_character" if pawn is anchor else "spawned_character"
    if getattr(u, "SchwartzInputLibrary", None):
        import runpy
        from pathlib import Path

        try:
            reader = runpy.run_path(str(Path(__file__).with_name("unreal_input.py")))
            keyboard = reader["collect"](u, pawn.get_class(), controller)
            if keyboard:
                record["keyboard"] = keyboard
        except Exception as exc:
            warnings.add(f"Skipped Enhanced Input keyboard mapping. {exc}")
    if record.get("keyboard"):
        warnings.add(
            "Walking uses saved keyboard mappings. Other actions, runtime context changes and custom movement need a port."
        )
    else:
        warnings.add(
            "Character uses the first-person walking controller. Port Blueprint input, abilities and custom movement separately."
        )
    return record


def collect(u, actors, scene, vehicles, read_vehicles, patch_glb):
    """Resolve the first walking character or four-wheel pawn, or report a fallback."""
    # The explicit ocean adapter supplies its own pawn, camera and controller.
    # Loading the project mode pulls in widgets that call an unstaged C++ module.
    if os.getenv("SCHWARTZ_OCEAN_RESEARCH") == "1":
        scene.warnings.add(
            "Ocean adapter owns player startup. Skipped the project game mode and UI."
        )
        return None
    placed = sorted(
        (
            a
            for a in actors
            if isinstance(a, u.Pawn)
            and not prop(a, "is_editor_only_actor")
            and player_zero(a)
        ),
        key=lambda a: a.get_path_name(),
    )
    if placed:
        first = placed[0]
        if len(placed) > 1:
            scene.warnings.add(
                "Several pawns possess Player 0. Selected the first by actor path."
            )
        record = {
            "source": "auto_possess",
            "pawn": first.get_class().get_path_name(),
            "actor": first.get_name(),
        }
        if first.get_name() in vehicles:
            prefer(vehicles, first.get_name())
            record["status"] = "placed_vehicle"
        elif isinstance(first, getattr(u, "Character", ())):
            try:
                return character(u, first, first, record, scene.warnings)
            except Exception as exc:
                record.update(status="unresolved", reason=str(exc))
                scene.warnings.add(f"Could not resolve the placed character. {exc}")
        else:
            record["status"] = "unsupported_pawn"
            scene.warnings.add("The placed Player 0 pawn requires a controller port.")
        return record

    starts = sorted(
        (
            a
            for a in actors
            if isinstance(a, u.PlayerStart) and not prop(a, "is_editor_only_actor")
        ),
        key=lambda a: a.get_path_name(),
    )
    # When no start is present, GameModeBase falls back to WorldSettings.
    # A regional export can omit the matching starts, so never synthesize an
    # origin pawn there. Keep existing driveable vehicles in a no-start level.
    if not starts and (not actors or vehicles or os.getenv("SCHWARTZ_REGION_CM")):
        return None
    info = {"start_count": len(starts)}
    spawned = None
    try:
        anchor = starts[0] if starts else actors[0]
        settings = anchor.get_world().get_world_settings()
        start = starts[0] if starts else settings
        info["player_start"] = start.get_name()
        mode = prop(settings, "default_game_mode")
        info["source"] = "map"
        if mode is None:
            configured = os.environ.get("SCHWARTZ_GAME_MODE", "").strip()
            if configured.strip('"').casefold() in ("", "none"):
                return None
            info["source"] = "project"
            mode = load_mode(u, configured)
        info["game_mode"] = mode.get_path_name()
        base = u.get_default_object(mode)
        if not isinstance(base, u.GameModeBase):
            raise ValueError("Class is not a GameModeBase")
        pawn = prop(base, "default_pawn_class")
        if not pawn or prop(base, "start_players_as_spectators", False):
            return dict(info, status="no_default_pawn")
        info["pawn"] = pawn.get_path_name()
        template = u.get_default_object(pawn)
        if isinstance(template, getattr(u, "Character", ())):
            if not starts:
                raise ValueError("Walking character requires a PlayerStart")
            if len(starts) > 1:
                scene.warnings.add(
                    "Multiple PlayerStarts. Selected the first by path without occupancy checks."
                )
            return character(
                u,
                template,
                start,
                info,
                scene.warnings,
                prop(base, "player_controller_class"),
            )
        movement = getattr(u, "ChaosWheeledVehicleMovementComponent", None)
        if (
            not isinstance(template, u.Pawn)
            or not movement
            or not template.get_component_by_class(movement)
        ):
            scene.warnings.add(
                f"Default pawn {pawn.get_name()} requires a gameplay port."
            )
            return dict(info, status="unsupported_pawn")
        if not starts:
            scene.warnings.add(
                "No PlayerStart. Using the world settings location for the default vehicle."
            )
        elif len(starts) > 1:
            scene.warnings.add(
                "Multiple PlayerStarts. Selected the first by path without occupancy checks."
            )
        # GameModeBase's default spawn preserves location and yaw only.
        editor = u.get_editor_subsystem(u.EditorActorSubsystem)
        spawned = editor.spawn_actor_from_class(
            pawn,
            start.get_actor_location(),
            u.Rotator(yaw=start.get_actor_rotation().yaw),
            transient=True,
        )
        if spawned is None:
            raise ValueError("The editor could not create the default vehicle")
        name = spawned.get_name()
        if name in vehicles:
            raise ValueError("Duplicate vehicle name at PlayerStart")
        found = read_vehicles(u, [spawned], scene, patch_glb)
        if name not in found:
            raise ValueError("Vehicle configuration is unsupported")
        found[name]["label"] = "PlayerVehicle"
        vehicles.update(found)
        prefer(vehicles, name)
        info.update(actor=name, status="spawned_vehicle")
        scene.warnings.add(
            "Created PlayerVehicle from GameMode defaults. Custom spawn and possession logic require porting."
        )
    except Exception as exc:
        info.update(status="unresolved", reason=str(exc))
        scene.warnings.add(f"Could not resolve the startup pawn. {exc}")
    finally:
        if spawned is not None:
            editor.destroy_actor(spawned)
    return info
