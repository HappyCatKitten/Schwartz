"""Test the editor adapter offline. Set SCHWARTZ_CHAOS_SCENE to an exported CollisionLab scene.json."""

import json
import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace as Record

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent.unreal_chaos_export import body_settings, collect, constraint, gravity


def vector(x, y, z):
    return Record(x=x, y=y, z=z)


def body(name, **shapes):
    mesh = Record(
        body_setup=Record(agg_geom=Record(**shapes)),
        get_bounds=lambda: Record(
            origin=vector(1, 2, 3), box_extent=vector(90, 50, 60)
        ),
    )
    props = Record(
        simulate_physics=True,
        enable_gravity=False,
        collision_enabled="QUERY_AND_PHYSICS",
        override_mass=True,
        mass_in_kg_override=2.5,
        linear_damping=0.1,
        angular_damping=0.23,
        phys_material_override=Record(friction=0.6, restitution=0.2),
    )
    return Record(
        static_mesh=mesh,
        body_instance=props,
        get_path_name=lambda: name,
        is_simulating_physics=lambda: False,
        get_mass=lambda: 0.0,
    )


class Joint:
    def __init__(self, a, b=None):
        self.endpoints = a, "None", b, "None"
        self.profile = Record(
            linear_limit=Record(
                x_motion="LCM_LOCKED", y_motion="LCM_LOCKED", z_motion="LCM_LOCKED"
            ),
            twist_limit=Record(twist_motion="ACM_FREE"),
            cone_limit=Record(swing1_motion="ACM_LOCKED", swing2_motion="ACM_LOCKED"),
            angular_breakable=True,
            angular_break_threshold=11,
            linear_breakable=False,
            linear_break_threshold=77,
        )
        self.constraint_instance = Record(profile_instance=self.profile)

    def get_constrained_components(self):
        return self.endpoints

    def get_name(self):
        return "Pin"

    def get_class(self):
        return Record(get_name=lambda: "PhysicsConstraintComponent")

    def get_world_location(self):
        return vector(10, -5, 23)

    def get_forward_vector(self):
        return vector(0, 1, 0)

    def get_up_vector(self):
        return vector(0, 0, 1)

    def get_right_vector(self):
        return vector(-1, 0, 0)


class ExportTests(unittest.TestCase):
    def test_authored_flags_and_local_shapes(self):
        comp = body(
            "arm", box_elems=[Record(x=30, y=15, z=66, center=vector(-12, 4, 1))]
        )
        data = body_settings(comp)
        self.assertTrue(data["simulate"])
        self.assertFalse(data["gravity"])
        self.assertEqual(data["center"], [-12, 4, 1])
        self.assertEqual(data["half"], [15, 7.5, 33])
        self.assertEqual(data["mass_kg"], 2.5)
        self.assertEqual((data["friction"], data["restitution"]), (0.6, 0.2))
        self.assertEqual((data["linear_damping"], data["angular_damping"]), (0.1, 0.23))
        comp.body_instance.override_mass = False
        self.assertNotIn("mass_kg", body_settings(comp))
        sphere = body("orb", sphere_elems=[Record(radius=25, center=vector(2, 3, 5))])
        self.assertEqual(body_settings(sphere)["radius"], 25)
        sphere.static_mesh.body_setup.agg_geom.convex_elems = [Record()]
        approx = body_settings(sphere)
        self.assertIn("compound", approx["approximation"])
        self.assertEqual(approx["half"], [90, 50, 60])

    def test_query_modes_do_not_simulate(self):
        comp = body("orb", sphere_elems=[Record(radius=25, center=vector(2, 3, 5))])
        for mode in (
            "NO_COLLISION",
            "<CollisionEnabled.QUERY_ONLY: 1>",
            "PROBE_ONLY",
            "QUERY_AND_PROBE",
        ):
            comp.get_collision_enabled = lambda mode=mode: mode
            result = body_settings(comp)
            self.assertFalse(result["collision"])
            self.assertFalse(result["simulate"])
        comp.get_collision_enabled = lambda: "PHYSICS_ONLY"
        self.assertTrue(body_settings(comp)["simulate"])

    def test_world_anchors_axes_and_break_thresholds(self):
        joint = Joint(body("left"))
        names = {"left": ["arm.2"]}
        warnings = set()
        hinge = constraint(joint, "pin", names, warnings)
        self.assertEqual((hinge["a"], hinge["b"]), ("arm.2", None))
        self.assertEqual(hinge["kind"], "hinge")
        self.assertEqual(hinge["axis"], [0, 1, 0])
        self.assertEqual(hinge["p"], [10, -5, 23])
        self.assertEqual(hinge["break_torque"], 11)
        self.assertNotIn("break_force", hinge)
        profile = joint.profile
        profile.twist_limit.twist_motion = "ACM_LOCKED"
        profile.linear_breakable = True
        weld = constraint(joint, "pin", names, warnings)
        self.assertEqual(weld["kind"], "weld")
        self.assertEqual(weld["break_force"], 77)
        profile.cone_limit.swing1_motion = "ACM_FREE"
        self.assertEqual(constraint(joint, "pin", names, warnings)["axis"], [0, 0, 1])
        profile.cone_limit.swing2_motion = "ACM_LIMITED"
        self.assertEqual(constraint(joint, "pin", names, warnings)["kind"], "ball")
        self.assertTrue(warnings)
        profile.linear_limit.z_motion = "LCM_FREE"
        with self.assertRaisesRegex(ValueError, "translating"):
            constraint(joint, "pin", names, warnings)

    def test_angular_stops_keep_unreal_axis_order(self):
        joint = Joint(body("left"))
        names = {"left": ["arm.2"]}
        warnings = set()
        profile = joint.profile
        profile.twist_limit.twist_motion = "ACM_LIMITED"
        profile.twist_limit.twist_limit_degrees = 23
        pin = constraint(joint, "pin", names, warnings)
        self.assertEqual(pin["kind"], "ball")
        self.assertEqual(pin["angular_limits"], [23, 0, 0])
        self.assertEqual(pin["frame_x"], [0, 1, 0])
        self.assertEqual(pin["frame_y"], [-1, 0, 0])
        profile.cone_limit.swing1_motion = "ACM_FREE"
        profile.cone_limit.swing2_motion = "ACM_LIMITED"
        profile.cone_limit.swing2_limit_degrees = 51
        pin = constraint(joint, "pin", names, warnings)
        self.assertEqual(pin["angular_limits"], [23, 51, 180])
        self.assertFalse(warnings)

    def test_hidden_joint_and_missing_endpoint(self):
        shape = [Record(radius=15, center=vector(0, 0, 0))]
        anchor, bob = (
            body("fixed", sphere_elems=shape),
            body("moving", sphere_elems=shape),
        )
        joint = Joint(anchor, bob)
        actor = Record(
            get_class=lambda: Record(get_name=lambda: "PhysicsConstraintActor"),
            hidden=True,
            get_name=lambda: "Joint",
            get_components_by_class=lambda cls: [joint],
        )
        engine = Record(PhysicsConstraintComponent=Joint, ActorComponent=Record)
        data = {
            "warnings": [],
            "unsupported": {},
            "skipped": {"hidden actor": 1},
            "actors": [{"name": "a"}, {"name": "b"}],
        }
        collect(engine, [actor], {"a": anchor, "b": bob}, data)
        self.assertEqual(data["constraints"][0]["b"], "b")
        self.assertEqual(data["skipped"], {})
        self.assertFalse(data["warnings"])
        # A filtered-out component must never be treated as an anchor to the world.
        collect(engine, [actor], {"a": anchor}, data)
        self.assertEqual(data["constraints"], [])
        self.assertIn("one exported body", data["warnings"][0])

    def test_project_and_level_gravity(self):
        settings = Record(global_gravity_set=True, global_gravity_z=0.0)
        actor = Record(get_world=lambda: Record(get_world_settings=lambda: settings))
        engine = Record(
            PhysicsSettings=Record,
            get_default_object=lambda cls: Record(default_gravity_z=-456),
        )
        self.assertEqual(gravity(engine, [actor]), 0.0)
        settings.global_gravity_set = False
        self.assertEqual(gravity(engine, [actor]), -456)

    def test_optional_plugins_and_unsupported_components(self):
        def part(name):
            return Record(get_class=lambda: Record(get_name=lambda: name))

        actor = part("ImportedBlueprint")
        actor.get_components_by_class = lambda cls: [
            part("ChaosWheeledVehicleMovementComponent"),
            part("ChaosClothComponent"),
            part("GeometryCollectionComponent"),
        ]
        data = {"warnings": [], "actors": []}
        collect(Record(ActorComponent=Record), [actor], {}, data)
        self.assertNotIn("gravity_z", data)
        self.assertEqual(data["constraints"], [])
        self.assertEqual(len(data["warnings"]), 3)

    @unittest.skipUnless(os.getenv("SCHWARTZ_CHAOS_SCENE"), "Set SCHWARTZ_CHAOS_SCENE")
    def test_real_collision_lab(self):
        data = json.loads(Path(os.environ["SCHWARTZ_CHAOS_SCENE"]).read_text())
        rows = {r["label"]: r for r in data["actors"] if "physics" in r}
        self.assertEqual(
            {name for name, r in rows.items() if r["physics"]["simulate"]},
            {"DropBox", "DropSphere", "Pendulum", "BreakBlock"},
        )
        self.assertEqual(rows["DropBox"]["physics"]["mass_kg"], 11.5)
        self.assertEqual(rows["Floor"]["physics"]["half"], [50, 50, 50])
        self.assertAlmostEqual(rows["DropSphere"]["physics"]["radius"], 50, places=4)
        self.assertEqual(data["gravity_z"], -980)
        hinge, weld = sorted(data["constraints"], key=lambda j: j["kind"])
        self.assertEqual(weld["kind"], "weld")
        self.assertAlmostEqual(weld["break_force"], 40)
        self.assertEqual(weld["b"], rows["BreakBlock"]["name"])
        self.assertEqual(hinge["kind"], "hinge")
        self.assertEqual(hinge["axis"], [1, 0, 0])
        self.assertEqual(
            (hinge["a"], hinge["b"]), (rows["Pivot"]["name"], rows["Pendulum"]["name"])
        )


if __name__ == "__main__":
    unittest.main()
