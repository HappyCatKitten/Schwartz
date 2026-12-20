"""Object-filtered radial forces from editor query to runtime ignore bits."""

import sys
import unittest
from collections import Counter
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.agent import chaos, chaos_fields, unreal_channels


def field(**options):
    return dict(
        name="Shock", center=[0, 0, 0], radius=10, force=20, impulse=40, **options
    )


class EditorTypes(unittest.TestCase):
    def test_native_uses_resolved_slots_including_project_types(self):
        reader = SimpleNamespace(read_radial_channels=lambda comp: [14, 5, 5, 2])
        ue = SimpleNamespace(SchwartzChannelsLibrary=reader)
        self.assertEqual(
            unreal_channels.radial_filter(ue, object(), set()),
            {"object_channels": [2, 5, 14]},
        )

    def test_python_omits_trace_slots_and_warns_about_unknown_queries(self):
        warnings = set()
        queries = [SimpleNamespace(value=i) for i in [2, 3, 4, 5, 6]]
        comp = SimpleNamespace(get_editor_property=lambda key: queries)
        self.assertEqual(
            unreal_channels.radial_filter(None, comp, warnings),
            {"object_channels": [2, 5, 6, 7]},
        )
        self.assertIn("--physics-bridges", next(iter(warnings)))
        queries[:] = [SimpleNamespace(value=6)]
        with self.assertRaises(ValueError):
            unreal_channels.radial_filter(None, comp, set())
        with self.assertRaises(ValueError):
            unreal_channels.radial_filter(None, object(), set())


class FieldMasks(unittest.TestCase):
    def test_convert_recook_and_retarget_without_weakening_ignores(self):
        slots = {
            "Owner": 5,
            "Crate": 5,
            "Latch": 5,
            "Pawn": 2,
            "Car": 6,
            "Hidden": 5,
            "Ext": 63,
        }
        actors = [
            dict(name=key, asset="cube", physics=dict(shape="sphere", radius=1, mass=1))
            for key in slots
        ]
        actors[1]["physics"]["ignore_radial_force"] = True
        actors[2]["physics"]["ignore_radial_impulse"] = True
        doc = dict(actors=actors, chaos={})
        data = {"fields": [field(object_channels=[5], ignored=["source"])]}
        chaos_fields.attach(data, [({"name": "source"}, actors[0])], doc, [], Counter())
        profile = doc["chaos"]
        profile["channels"] = {
            "filters": {
                name: dict(object=slot, query=name != "Hidden", block=[], overlap=[])
                for name, slot in slots.items()
            }
        }

        def masks():
            world = SimpleNamespace(settings=[0] * 25)
            metadata = [dict(first=i, count=1) for i in range(len(actors))]
            return dict(chaos.cook(doc, world, metadata)["fields"][0][1])

        self.assertEqual(
            masks(),
            {
                "Owner": 3,
                "Crate": 1,
                "Latch": 2,
                "Pawn": 3,
                "Car": 3,
                "Hidden": 3,
                "Ext": 3,
            },
        )
        profile["fields"][0]["object_channels"] = [2, 6, 63]
        self.assertEqual(masks(), {"Owner": 3, "Crate": 3, "Latch": 3, "Hidden": 3})
        profile["channels"]["filters"]["Pawn"]["object"] = 5
        self.assertEqual(masks()["Pawn"], 3)

    def test_missing_profiles_and_empty_filters_exclude_legacy_unchanged(self):
        bodies = {"Box": {}}
        self.assertEqual(chaos_fields.cook([field()], bodies)[0][1], [])
        for slots in ([], [5]):
            with self.subTest(slots=slots):
                self.assertEqual(
                    chaos_fields.cook([field(object_channels=slots)], bodies)[0][1],
                    [["Box", 3]],
                )

    def test_invalid_channels_rejected_at_import_and_cook(self):
        for slots in ([True], [64], [-1], [3, 3], "5", None):
            with self.subTest(slots=slots):
                bad = field(object_channels=slots)
                with self.assertRaises(ValueError):
                    chaos_fields.cook([bad], {"Box": {}})
                skipped = Counter()
                chaos_fields.attach({"fields": [bad]}, [], {"actors": []}, [], skipped)
                self.assertEqual(skipped["Invalid radial field"], 1)


if __name__ == "__main__":
    unittest.main()
