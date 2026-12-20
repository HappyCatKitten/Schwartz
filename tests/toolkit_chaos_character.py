"""Standing Unreal Character defaults, placement, conversions and motor setup."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as Record
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import chaos_character, unreal_startup


class Character(Record):
    pass


class PlayerStart(Record):
    pass


class Mode(Record):
    pass


class CharacterTest(unittest.TestCase):
    def setUp(self):
        self.ue = Record(
            Pawn=Character,
            Character=Character,
            PlayerStart=PlayerStart,
            GameModeBase=Mode,
            CapsuleComponent="capsule",
            CharacterMovementComponent="movement",
            get_default_object=lambda cls: cls.cdo,
        )
        self.move = Record(
            max_walk_speed=540,
            jump_z_velocity=460,
            gravity_scale=0.8,
            max_step_height=40,
            default_land_movement_mode=Record(name="MOVE_WALKING"),
            walkable_floor_angle=60,
        )
        capsule = Record(
            get_scaled_capsule_radius=lambda: 35,
            get_scaled_capsule_half_height=lambda: 90,
        )
        pawn = Character(
            base_eye_height=65,
            get_component_by_class={"capsule": capsule, "movement": self.move}.get,
        )
        self.pawn = Record(cdo=pawn, get_path_name=lambda: "/Game/Avatar.Avatar_C")
        self.mode = Record(
            cdo=Mode(default_pawn_class=self.pawn),
            get_path_name=lambda: "/Game/Walk.Walk_C",
        )
        self.settings = Record(default_game_mode=self.mode)
        self.start = PlayerStart(
            get_world=lambda: Record(get_world_settings=lambda: self.settings),
            get_actor_location=lambda: Record(x=-400, y=225, z=190),
            get_actor_rotation=lambda: Record(yaw=-90, pitch=18),
            get_path_name=lambda: "/Game/Main.Start",
            get_name=lambda: "Start",
        )
        self.scene = Record(warnings=set())
        self.spawn = dict(name="Start", asset="spawn", at=[-4, 1.9, 2.25])
        self.doc = {
            "actors": [
                self.spawn,
                dict(name="Floor", asset="cube", physics={"mass": 0}),
            ]
        }
        self.issues = []

    def launch(self, *actors):
        with patch.dict(os.environ, SCHWARTZ_OCEAN_RESEARCH="0"):
            return unreal_startup.collect(
                self.ue, actors or [self.start], self.scene, {}, None, None
            )

    def test_map_defaults_drive_walk_and_jump_settings(self):
        data = {"startup": self.launch()}
        self.assertEqual(data["startup"]["status"], "spawned_character")
        self.assertEqual(
            chaos_character.attach(data, self.doc, self.issues), {"characters": 1}
        )
        spec = self.doc["character"]
        self.assertAlmostEqual(spec["feet"][1], 1)
        self.assertEqual((spec["feet"][0], spec["feet"][2]), (-4, 2.25))
        self.assertEqual(self.spawn["at"], spec["feet"])
        self.assertEqual(self.doc["camera"]["target"], [-4, 2.55, -3.75])
        self.assertAlmostEqual(spec["radius"], 0.35)
        self.assertAlmostEqual(spec["eye_height"], 1.55)
        self.assertAlmostEqual(spec["walkable_floor_z"], 0.5)
        self.assertEqual(spec["gravity_scale"], 0.8)
        world = Record(settings=[1.0] * 40)
        self.assertEqual(chaos_character.cook(spec, world), spec)
        self.assertAlmostEqual(world.settings[25], 5.4)
        self.assertAlmostEqual(world.settings[26], 4.6)
        self.assertEqual(world.settings[27], 0)

    def test_possessed_character_without_start_and_explicit_preview_camera(self):
        placed = self.pawn.cdo
        placed.auto_possess_player = Record(name="PLAYER_0")
        placed.get_actor_location = self.start.get_actor_location
        placed.get_actor_rotation = lambda: Record(yaw=90)
        placed.get_class = lambda: self.pawn
        placed.get_name = placed.get_path_name = lambda: "Placed"
        placed.jump_max_count = 0
        record = self.launch(placed)
        self.assertEqual(record["status"], "placed_character")
        self.doc["actors"].remove(self.spawn)
        self.doc["camera"] = {"position": [4, 8, -2]}
        chaos_character.attach({"startup": record}, self.doc, self.issues, "Camera")
        self.assertEqual(self.doc["camera"]["position"], [4, 8, -2])
        self.assertEqual(self.doc["actors"][-1]["asset"], "spawn")
        self.assertEqual(self.doc["actors"][-1]["rotation"], [0, -180, 0])
        self.assertEqual(self.doc["character"]["jump_speed"], 0)

    def test_nonwalking_mode_and_nonblocking_body_leave_flight_available(self):
        record = self.launch()
        self.move.default_land_movement_mode.name = "MOVE_FLYING"
        self.assertEqual(self.launch()["status"], "unresolved")
        self.doc["chaos"] = {
            "channels": {"filters": {"Floor": {"query": True, "overlap": [2]}}}
        }
        self.assertEqual(
            chaos_character.attach({"startup": record}, self.doc, self.issues), {}
        )
        self.assertNotIn("character", self.doc)
        self.assertIn("Pawn", self.issues[-1])

    def test_reject_invalid_defaults_and_tampered_project(self):
        record = self.launch()
        spec = chaos_character.convert(record["character"])
        for key, bad in (
            ("yaw", True),
            ("radius", 125),
            ("max_walk_speed", float("nan")),
            ("p", [1, 2]),
        ):
            with self.subTest(key=key):
                record["character"] = dict(self.launch()["character"], **{key: bad})
                self.assertEqual(
                    chaos_character.attach({"startup": record}, self.doc, self.issues),
                    {},
                )
                self.assertNotIn("character", self.doc)
        with self.assertRaises(ValueError):
            chaos_character.cook(dict(spec, jump_speed=-1), Record(settings=[0.0] * 40))

    @unittest.skipUnless(
        os.getenv("SCHWARTZ_CHARACTER_SCENE"),
        "Set SCHWARTZ_CHARACTER_SCENE to the WalkLab export",
    )
    def test_real_walklab_export(self):
        from tools.agent.unreal import convert_scene

        source = Path(os.environ["SCHWARTZ_CHARACTER_SCENE"]).resolve()
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "converted"
            report = convert_scene(source, out)
            doc = json.loads((out / "schwartz.json").read_text())
            self.assertEqual(report["stats"]["characters"], 1)
            self.assertEqual(doc["character"]["walk_speed"], 6.0)
            self.assertEqual(doc["character"]["jump_speed"], 4.2)
            profile = doc["chaos"]["channels"]["filters"]["WalkGate"]
            self.assertEqual((profile["block"], profile["overlap"]), ([], [2]))


if __name__ == "__main__":
    unittest.main()
