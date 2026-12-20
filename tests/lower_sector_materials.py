"""Run with python3 tests/lower_sector_materials.py and the showcase dependencies."""
from pathlib import Path
import runpy
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"
RECIPE = EXAMPLES / "showcase/materials/lower"
sys.path.insert(0, str(RECIPE))
from material_parameters import DECALS, SPECIAL

textures = runpy.run_path(RECIPE / "cook.py")
stage = runpy.run_path(EXAMPLES / "lower-sector/cook.py")


class LowerSectorMaterials(unittest.TestCase):
    def record(self, name="Decal_WallGraphic1", associated=True, **transform):
        actor = dict(material="/Game/" + name, size=[128., 256., 256.],
                     s=[1, 1, 1], q=[0, 0, 0, 1], p=[0, 0, 0])
        actor.update(transform)
        index = dict(decals=DECALS)
        if associated:
            index["decalAlpha"] = "premultiplied-linear"
        row = stage["decal_record"](actor, {"materials": {}}, index, 37.)
        self.assertEqual(len(row), 24)
        return row

    def test_projector_depth_on_source_receivers(self):
        # Actual source transforms. The floor is 0.5 cm below zero. Both
        # Wall01_L0 GLBs present a broad front face at Z = -3.062344 m.
        road = self.record(p=[-705, 1100, -90], q=[-.5, -.5, .5, -.5],
                           s=[.709468897, 2.30273183, 6.25436328])
        wall = self.record(p=[900, -294.196392, 230], q=[-.5, .5, -.5, .5],
                           s=[-.100949523, .71610329, 2.32037897])

        def opacity(row, point):
            depth = abs(np.dot(row[:4], [*point, 1.]))
            return np.clip(row[20] * (1. - depth), 0., 1.)

        self.assertAlmostEqual(opacity(road, [-7.05, -.005, 11]), .0578, places=4)
        self.assertAlmostEqual(opacity(wall, [5, 2, -3.062344]), .2735, places=4)
        self.assertEqual(opacity(road, [-7.05, -.9, 11]), 1.)
        self.assertEqual(opacity(road, [-7.05, .02, 11]), 0.)
        self.assertEqual(wall[19], -1)  # Roughness from recovered red.

    def test_associated_alpha_marker_and_emission(self):
        glyph = self.record("Decal_CC0")
        np.testing.assert_allclose(glyph[16:19], np.array([.216254, .940253, 1.]) * .37)
        self.assertEqual(glyph[20:22], [4, 1])
        self.assertEqual(self.record(associated=False)[20:22], [4, 0])

    def test_colored_transparent_edges_survive_lossless_webp(self):
        # Half full-intensity red over transparent blue. The linear-energy
        # result is half red, represented by 188 after sRGB encoding.
        art = np.array([[[255, 0, 0, 255], [0, 0, 255, 0]]], dtype=np.uint8)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            Image.fromarray(art).save(root / "test.png")
            textures["cook_decal"](root, root, 1, dict(name="test", file="test.webp"))
            with Image.open(root / "test.webp") as image:
                self.assertEqual(image.getpixel((0, 0)), (188, 0, 0, 128))

    def test_native_size_still_associates_before_gpu_mips(self):
        image = np.array([[[255, 255, 255, 64]]], dtype=np.uint8)
        pixel = textures["resize_decal"](image, 1)[0, 0]
        np.testing.assert_array_equal(pixel, [137, 137, 137, 64])

    def test_actor_override_uses_exported_parent_and_vector(self):
        actor = dict(name="Panel", mesh="wall", materials=["/Game/MI_Paint"])
        scene = dict(meshes={"wall": {"materials": ["/Game/Default"]}}, materials={
            "/Game/MI_Paint": {"parent": "/Game/Panels", "vector": {"PaintColor": [.4, .2, .8, 1]}}
        })
        index = dict(instances={"MI_Paint": {"layer": 2, "paintColor": [1, 1, 1]}})
        slots = {"Default": 0, "Panels": 1}
        resolve = stage["mesh_material"]
        self.assertEqual(resolve(actor, scene, index, slots), ("MI_Paint", 1, [.4, .2, .8]))
        actor["materials"] = []
        self.assertEqual(resolve(actor, scene, index, slots), ("Default", 0, [1, 1, 1]))

    def test_explicit_array_order(self):
        order = stage["ordered_layers"]
        layers = [dict(index=1), dict(index=0)]
        self.assertEqual(order(layers), layers[::-1])
        with self.assertRaises(ValueError):
            order([dict(index=1), dict(index=1)])

    def test_glass_pane_keeps_imported_geometry_and_opaque_fallback(self):
        source = stage["actor"](110, 133, [3.05, 7.45, 21.15], size=[.005508, 2.991107, 3.302796])
        before = source.copy()
        pane = stage["glass_actor"](source, SPECIAL["Glass"], np.full(3, .5))
        np.testing.assert_array_equal(source, before)
        np.testing.assert_array_equal(pane[:3], [110, 133, 1028])
        np.testing.assert_array_equal(pane[3:12], source[3:12])
        np.testing.assert_array_equal(pane[19:27], source[19:27])
        np.testing.assert_array_equal(pane[28:], source[28:])
        rgb = pane[12:15]
        linear = np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055)**2.4)
        np.testing.assert_allclose(linear, [.103382, .269869, .317708], atol=1e-7)
        np.testing.assert_allclose(pane[15:19], [.22, .6, 1.52, -1])
        self.assertAlmostEqual(pane[27], 5.508, places=5)

    def test_source_sun_illuminance(self):
        lux = stage["source_sun_illuminance"]
        self.assertAlmostEqual(lux(dict(light_color=[58, 61, 60, 255], intensity=.3)),
                               .013689816, places=8)
        self.assertAlmostEqual(lux(dict(light_color=[255, 255, 255, 0], intensity=3.)), 3.)

    def test_sky_and_sun_use_different_normalization(self):
        tint = stage["light_tint"]
        sky = tint(dict(light_color=[153, 228, 247, 255]))
        sun = tint(dict(light_color=[58, 61, 60, 255]), normalize=True)
        np.testing.assert_allclose(sky, [.31854678, .77582222, .93011086])
        np.testing.assert_allclose(sun, [.92721650, 1.02262339, .99021502])
        self.assertAlmostEqual(np.dot(sun, [.2126, .7152, .0722]), 1.)
        for settings in ({}, {"light_color": [0, 0, 0, 255]}):
            self.assertEqual(tint(settings), [1, 1, 1])
            self.assertEqual(tint(settings, normalize=True), [1, 1, 1])

    def test_rect_light_preserves_full_dimensions_roll_and_linear_power(self):
        source = Rotation.from_euler("XYZ", [32, -40, 78], degrees=True)
        settings = dict(light_color=[255, 158, 100, 255], intensity=.01, cast_shadows=True,
                        intensity_units="<LightUnits.CANDELAS: 1>", source_width=32,
                        source_height=1, attenuation_radius=400)
        a = dict(name="Panel", cls="RectLight", q=source.as_quat(), p=[30, 50, 20], settings=settings)
        r = stage["local_light"](5, a, 325)
        np.testing.assert_array_equal(r[:3], [5, 15, 512])
        np.testing.assert_allclose(r[3:6], [.3, .2, .5])
        np.testing.assert_allclose(r[9:12], [.32, .01, 1])
        self.assertAlmostEqual(r[27], 4)
        self.assertAlmostEqual(r[17], 3.25)
        np.testing.assert_allclose(r[12:15]**2, [1., .34191442, .12743768], atol=1e-6)
        # Forward and up can be derived independently from the source axes.
        pose = Rotation.from_euler("YXZ", r[[7, 6, 8]], degrees=True)
        forward = source.apply([1., 0., 0.])[[0, 2, 1]]
        up = source.apply([0., 0., 1.])[[0, 2, 1]]
        np.testing.assert_allclose(pose.apply([0., 0., -1.]), forward, atol=1e-6)
        np.testing.assert_allclose(pose.apply([0., 1., 0.]), up, atol=1e-6)
        np.testing.assert_allclose(pose.apply([1., 0., 0.]), np.cross(forward, up), atol=1e-6)

    def test_local_light_types_shadow_opt_out_and_overflow(self):
        settings = dict(light_color=[255, 255, 255, 255], intensity=.3, cast_shadows=False,
                        intensity_units="CANDELAS", source_width=64, source_height=64,
                        outer_cone_angle=42, attenuation_radius=200)
        for kind, flags in (("PointLight", 4), ("SpotLight", 260), ("RectLight", 516)):
            a = dict(name=kind, cls=kind, q=[0, 0, 0, 1], p=[0, 0, 0], settings=settings)
            row = stage["local_light"](42, a, 1200)
            self.assertEqual(row[2], flags)
            self.assertLessEqual(row[17], 250)
            np.testing.assert_allclose(row[12:15]**2 * row[17], [360]*3, rtol=1e-6)


if __name__ == "__main__":
    unittest.main()
