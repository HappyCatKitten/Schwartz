"""Exercise authored vehicle translation without requiring Unreal or a GPU."""

import math
import sys
import tempfile
import unittest
from pathlib import Path

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE))

from tools.agent import chaos_vehicle, unreal_vehicle
from tools.agent.project import NAME, read, write
from tools.agent.scene import assemble
from tools.agent.unreal import convert_scene


def car():
    return dict(
        name="Car_0", label="Track Car", p=[50, 0, 60], mass=1200,
        max_torque=400, max_rpm=6000, gears=[3, 1], final_ratio=4, efficiency=.9,
        wheels=[
            dict(p=[x, y, 10], wheel_radius=40, wheel_width=26, max_steer_angle=30,
                 max_brake_torque=1000, spring_rate=300, suspension_damping_ratio=.6)
            for x, y in ((-120, 80), (120, 80), (-120, -80), (120, -80))
        ],
    )


class VehicleImport(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.out = self.root / "project"
        self.data = dict(
            version=1, source=dict(project="UE", map="/Game/Track", units="cm", up="Z"),
            actors=[], meshes={}, vehicles=[car()], gravity_z=-960,
        )

    def convert(self):
        write(self.root / "scene.json", self.data)
        report = convert_scene(self.root / "scene.json", self.out, size=8)
        return read(self.out / NAME), report

    def test_missing_plugin(self):
        self.assertEqual(unreal_vehicle.collect(object(), [None], None, None), {})
        self.assertFalse(chaos_vehicle.cook({}, []))

    def test_material_approximation_requires_missing_colour_and_neutral_slot(self):
        labels = ["M_Rim", "MI_Body", "Tire", "Trim"]
        rows = [[.5, .5, .5, 0, 1, .5, 0] for _ in labels]
        rows[0][0] = .8
        rows[2][5:] = [.9, .1]
        info = dict(material_names=labels, materials=rows)
        warnings = []
        chaos_vehicle.repair_materials(
            self.root, "Car", info, {"M_Rim", "Tire", "Trim"}, warnings
        )
        self.assertEqual(len(warnings), 2)
        self.assertEqual(rows[0][0], .8)
        self.assertEqual(rows[1][:3], [.5, .5, .5])
        self.assertLess(max(rows[2][:3]), .1)
        self.assertEqual(rows[2][5:], [.9, .1])
        self.assertEqual(read(self.root / "assets/Car/asset.json"), info)

    def test_four_corners_and_si_units(self):
        spec, wheels, _, _, _, _ = chaos_vehicle.configure(car(), 9.6)
        self.assertEqual([w["p"][:2] for w in wheels],
                         [[120,-80], [120,80], [-120,-80], [-120,80]])
        self.assertAlmostEqual(spec["track"], 1.6)
        self.assertAlmostEqual(spec["wheelbase"], 2.4)
        self.assertAlmostEqual(spec["radius"], .4)
        self.assertAlmostEqual(spec["drive_force"], 10800)
        self.assertAlmostEqual(spec["brake_force"], 10000)
        self.assertAlmostEqual(spec["max_speed"], math.tau * 10)
        self.assertAlmostEqual(spec["max_steer"], math.pi / 6)
        self.assertEqual(spec["stiffness"], 30000)
        self.assertAlmostEqual(spec["damping"], 3600)

    def test_vehicle_only_manifest_and_proxy_render_groups(self):
        doc, report = self.convert()
        self.assertEqual(report["stats"]["vehicles"], 1)
        self.assertEqual(report["stats"]["dynamic_bodies"], 1)
        self.assertEqual(report["stats"]["vehicle_instances"], 5)
        self.assertEqual(sum("proxy" in w for w in report["warnings"]), 5)
        self.assertEqual([a["asset"] for a in doc["actors"]], ["box"] + ["cylinder"] * 4)
        self.assertAlmostEqual(doc["actors"][0]["rotation"][1], -90)
        self.assertAlmostEqual(doc["actors"][1]["at"][0], 1.7)
        self.assertAlmostEqual(doc["actors"][1]["at"][2], -.8)
        world, _, scene = assemble(self.out, doc, self.root)
        self.assertAlmostEqual(world.settings[24], 9.6)
        (body,) = scene["chaos"]["bodies"]
        self.assertAlmostEqual(body[10], 1200)
        (vehicle,) = scene["chaos"]["vehicles"]
        self.assertEqual(len(vehicle), 22)
        self.assertEqual(vehicle[:10], ["Track-Car", "Track-Car", 1, 1, 2, 1, 3, 1, 4, 1])
        self.assertAlmostEqual(vehicle[10], 1.6)
        self.assertAlmostEqual(vehicle[11], 2.4)

    def test_spawn_does_not_put_inspection_camera_inside_car(self):
        self.data["actors"] = [dict(cls="PlayerStart", name="Start", p=[50, 0, 60])]
        doc, _ = self.convert()
        eye = doc["camera"]["position"]
        self.assertLess(eye[0], -3)
        self.assertGreater(eye[1], 2)
        self.assertGreater(doc["camera"]["target"][0], 0.5)

    def test_rotation_and_two_distinct_cars(self):
        self.data["vehicles"].append(dict(car(), q=[0, 0, .70710678, .70710678]))
        doc, _ = self.convert()
        second = doc["actors"][5]
        self.assertEqual(second["name"], "Track-Car-2")
        self.assertAlmostEqual(abs(second["rotation"][1]), 180)
        self.assertAlmostEqual(doc["actors"][6]["at"][0], 1.3)
        self.assertAlmostEqual(doc["actors"][6]["at"][2], 1.2)
        _, _, scene = assemble(self.out, doc, self.root)
        self.assertEqual(len(scene["chaos"]["vehicles"]), 2)

    def test_profile_rejects_bad_links_and_unsafe_limits(self):
        doc, _ = self.convert()
        spec = doc["chaos"]["vehicles"][0]
        meta = [dict(first=i, count=1) for i in range(5)]
        for field, value in (("chassis", "Track-Car-RR"), ("wheels", ["Track-Car-FL"]*4),
                             ("wheels", ["missing"]*4), ("wheels", []),
                             ("drive_force", math.inf), ("track", 0), ("max_steer", 1.4)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                chaos_vehicle.cook(dict(doc, chaos=dict(vehicles=[dict(spec, **{field:value})])), meta)
        spec["wheels"] = [None] * 4
        self.assertEqual(chaos_vehicle.cook(doc, meta)[0][2:10], [-1, 0] * 4)

    def test_malformed_dimensions(self):
        for raw in (dict(car(), wheels=[]), dict(car(), wheels=car()["wheels"][:1] * 4),
                    dict(car(), gears=[0]), dict(car(), mass=0), dict(car(), s=[2, 1, 1])):
            with self.assertRaises(ValueError):
                chaos_vehicle.configure(raw, 9.8)


if __name__ == "__main__":
    unittest.main()
