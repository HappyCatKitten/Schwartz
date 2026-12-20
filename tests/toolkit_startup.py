"""GameMode and PlayerStart resolution without entering the Unreal runtime."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as Record
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import unreal_project, unreal_startup


class Pawn(Record):
    pass


class Start(Record):
    pass


class Mode(Record):
    pass


def cls(path, cdo):
    return Record(
        get_path_name=lambda: path, get_name=lambda: path.split(".")[-1], default=cdo
    )


class Startup(unittest.TestCase):
    def setUp(self):
        pawn = Pawn(get_component_by_class=lambda value: object())
        self.base = Mode(default_pawn_class=cls("/Game/Car.Car_C", pawn))
        self.config = "/Game/Race.Race_C"
        self.mode = cls(self.config, self.base)
        self.settings = Record(default_game_mode=None)
        self.start = Start(
            get_world=lambda: Record(get_world_settings=lambda: self.settings),
            get_name=lambda: "Start0",
            get_path_name=lambda: "/Game/Map.Start0",
            get_actor_location=lambda: (20, 40, 100),
            get_actor_rotation=lambda: Record(yaw=35, pitch=10, roll=5),
        )
        self.car = Pawn(get_name=lambda: "Vehicle01")
        self.editor = Record(
            spawn_actor_from_class=Mock(return_value=self.car),
            destroy_actor=Mock(return_value=True),
        )
        self.ue = Record(
            Pawn=Pawn,
            PlayerStart=Start,
            GameModeBase=Mode,
            Rotator=Record,
            EditorActorSubsystem=object(),
            ChaosWheeledVehicleMovementComponent=object(),
            get_editor_subsystem=lambda cls: self.editor,
            load_class=Mock(return_value=self.mode),
            get_default_object=lambda obj: obj.default,
        )
        self.scene = Record(warnings=set())
        self.vehicles = {"Parked": {"label": "Background"}}
        self.read = Mock(return_value={"Vehicle01": {"label": "Temporary"}})
        env = patch.dict(os.environ, SCHWARTZ_GAME_MODE=self.config)
        env.start()
        self.addCleanup(env.stop)

    def launch(self, *actors):
        return unreal_startup.collect(
            self.ue, actors, self.scene, self.vehicles, self.read, None
        )

    def test_project_default_vehicle_spawns_once_and_precedes_other_vehicles(self):
        record = self.launch(self.start)
        self.assertEqual(record["status"], "spawned_vehicle")
        self.assertEqual(record["source"], "project")
        self.ue.load_class.assert_called_once_with(None, self.config)
        self.editor.spawn_actor_from_class.assert_called_once_with(
            self.base.default_pawn_class,
            (20, 40, 100),
            Record(yaw=35),
            transient=True,
        )
        self.editor.destroy_actor.assert_called_once_with(self.car)
        self.assertEqual(list(self.vehicles), ["Vehicle01", "Parked"])
        self.assertEqual(self.vehicles["Vehicle01"]["label"], "PlayerVehicle")

    def test_map_precedence_and_stable_start_path(self):
        self.settings.default_game_mode = cls("/Game/Override.Override_C", self.base)
        other = Start(get_path_name=lambda: "/Game/Map.Start1")
        record = self.launch(other, self.start)
        self.assertEqual(record["source"], "map")
        self.assertEqual(record["player_start"], "Start0")
        self.assertEqual(record["game_mode"], "/Game/Override.Override_C")
        self.assertTrue(any("Multiple PlayerStarts" in m for m in self.scene.warnings))
        self.ue.load_class.assert_not_called()

    def test_world_settings_fallback_excludes_partial_exports(self):
        self.vehicles.clear()
        source = Record(get_world=self.start.get_world)
        self.settings.get_name = lambda: "WorldSettings"
        self.settings.get_actor_location = lambda: (0, 0, 0)
        self.settings.get_actor_rotation = lambda: Record(yaw=0)
        with patch.dict(os.environ, SCHWARTZ_REGION_CM="[1,2,3,4,5,6]"):
            self.assertIsNone(self.launch(source))
        with patch.dict(os.environ, SCHWARTZ_REGION_CM=""):
            result = self.launch(source)
        self.assertEqual(result["player_start"], "WorldSettings")
        self.assertEqual(result["status"], "spawned_vehicle")

    def test_placed_possessed_pawn_wins(self):
        pawn = Pawn(
            get_name=lambda: "Pilot",
            get_path_name=lambda: "Pilot",
            auto_possess_player=Record(name="PLAYER_0"),
            get_class=lambda: cls("/Game/Car.Car_C", None),
        )
        self.vehicles["Pilot"] = {"label": "Pilot"}
        record = self.launch(self.start, pawn)
        self.assertEqual(record["status"], "placed_vehicle")
        self.assertEqual(next(iter(self.vehicles)), "Pilot")
        self.editor.spawn_actor_from_class.assert_not_called()

    def test_no_start_and_no_template(self):
        self.assertIsNone(self.launch())
        self.base.default_pawn_class = None
        self.assertEqual(self.launch(self.start)["status"], "no_default_pawn")
        self.base.default_pawn_class = cls(
            "/Script/Engine.Character", Pawn(get_component_by_class=lambda c: None)
        )
        self.assertEqual(self.launch(self.start)["status"], "unsupported_pawn")
        self.editor.spawn_actor_from_class.assert_not_called()

    def test_unavailable_class_or_failed_adapter_does_not_remove_level(self):
        os.environ["SCHWARTZ_GAME_MODE"] = "/Game/../../script.py"
        self.assertEqual(self.launch(self.start)["status"], "unresolved")
        self.ue.load_class.assert_not_called()
        os.environ["SCHWARTZ_GAME_MODE"] = "BlueprintGeneratedClass'/Game/Race.Race_C'"
        self.read.side_effect = RuntimeError("test adapter")
        self.assertEqual(self.launch(self.start)["status"], "unresolved")
        self.assertEqual(list(self.vehicles), ["Parked"])
        self.editor.destroy_actor.assert_called_once_with(self.car)

    def test_ocean_adapter_supplies_startup_without_loading_game_mode(self):
        scene = Record(warnings=set())
        with patch.dict(os.environ, SCHWARTZ_OCEAN_RESEARCH="1"):
            startup = unreal_startup.collect(None, [], scene, {}, None, None)
        self.assertIsNone(startup)
        self.assertTrue(any("game mode" in w for w in scene.warnings))

    def test_content_only_reads_project_class_path_without_copying_config(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "Project" / "Game.uproject"
            (source.parent / "Config").mkdir(parents=True)
            (source.parent / "Content").mkdir()
            (source.parent / "Config/DefaultEngine.ini").write_text(
                "[/Script/EngineSettings.GameMapsSettings]\n"
                "GlobalDefaultGameMode=None\nGlobalDefaultGameMode="
                + self.config
                + "\n"
                "[Other]\nRandomSetting=True\n"
            )
            source.write_text('{"FileVersion":3}')
            staged = root / "Stage"
            dest = root / "Result"
            staged.mkdir()
            dest.mkdir()
            descriptor = unreal_project._stage_content(
                source, staged, ["ChaosVehiclesPlugin"]
            )
            self.assertNotIn(
                "GlobalDefaultGameMode",
                (staged / "Config/DefaultEngine.ini").read_text(),
            )
            self.assertNotIn(
                "RandomSetting", (staged / "Config/DefaultEngine.ini").read_text()
            )
            (dest / "scene.json").write_text("{}")
            with (
                patch.dict(os.environ, clear=True),
                patch.object(
                    unreal_project.subprocess, "run", return_value=Record(returncode=0)
                ) as run,
            ):
                unreal_project._run_editor(
                    "editor", descriptor, "/Game/Level", dest, original_project=source
                )
            self.assertEqual(
                run.call_args.kwargs["env"]["SCHWARTZ_GAME_MODE"], self.config
            )

    @unittest.skipUnless(
        os.environ.get("SCHWARTZ_STARTUP_SCENE"),
        "pass an exported StartupLab scene.json",
    )
    def test_real_project_spawn(self):
        doc = json.loads(Path(os.environ["SCHWARTZ_STARTUP_SCENE"]).read_text())
        self.assertEqual(doc["startup"]["status"], "spawned_vehicle")
        self.assertEqual(doc["startup"]["source"], "project")
        self.assertEqual(len(doc["vehicles"]), 1)
        vehicle = doc["vehicles"][0]
        self.assertEqual(vehicle["p"], [0, 0, 85])
        self.assertAlmostEqual(vehicle["q"][2], 0.173648, places=5)
        self.assertEqual(len(vehicle["wheels"]), 4)
        self.assertEqual(vehicle["label"], "PlayerVehicle")
        self.assertEqual(sum(a["cls"] == "PlayerStart" for a in doc["actors"]), 1)


if __name__ == "__main__":
    unittest.main()
