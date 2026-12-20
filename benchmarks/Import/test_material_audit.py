"""Small deterministic tests for both the CPU sheets and the independent byte audit."""

import json
from pathlib import Path
import tempfile
import unittest

import numpy as np
from PIL import Image

from material_audit import check_decal_image, check_hose, check_uv, compare_map, factors
from material_views import HERE, linear, local, rasterizer, sample, srgb, swatch


class MaterialAudit(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.tmp = Path(folder.name)

    def test_inline_red_not_neutral_or_decoded_twice(self):
        old = [dict(actor=k, linearBase=[.5]*3) for k in ("left", "right")]
        new = [dict(actor=k, linearBase=[.584314, .098039, .039216]) for k in ("left", "right")]
        check_hose(old, new)
        for value in ([.5]*3, [.300544, .009721, .003035]):
            with self.assertRaisesRegex(ValueError, "linear inline"):
                check_hose(old, [new[0], dict(actor="right", linearBase=value)])

    def test_normal_sign_and_byte_exactness(self):
        actual = np.array([[[12, 208], [125, 3]]], "u1")
        self.assertEqual(compare_map("normal", actual, actual.copy()), 4)
        flipped = actual.copy()
        flipped[..., 1] = 255-flipped[..., 1]
        with self.assertRaisesRegex(ValueError, "normal"):
            compare_map("normal", actual, flipped)

    def test_emission_and_scalar_glass(self):
        material = dict(name="window", alphaMode="BLEND", extras=dict(schwartzGlassIOR=1.5),
                        pbrMetallicRoughness=dict(baseColorFactor=[1, 1, 1, .6]))
        row = [1, 1, 1, -1, 1, 1, 1, 0, 0, .5, 1, 1]
        factors(material, row, dict(ior=1.5, opacity=.6))
        with self.assertRaisesRegex(ValueError, "transmission"):
            factors(material, row, None)
        with self.assertRaisesRegex(ValueError, "PBR"):
            factors(dict(material, emissiveFactor=[.1, 0, .4]), row, dict(ior=1.5, opacity=.6))

    def test_spare_uv_is_measured_independently(self):
        packed = self.tmp / "mesh.npz"
        uv = np.array([[0, 0], [1, 0], [0, 1]], "<f4")
        np.savez(packed, v=np.zeros((3, 12), "f4"), TEXCOORD_2=uv)
        doc = dict(accessors=[dict(componentType=5126, count=3, type="VEC2", bufferView=0)],
                   bufferViews=[dict(byteLength=24)])
        prim = dict(attributes=dict(TEXCOORD_2=0))
        result = check_uv(doc, uv.tobytes(), prim, packed, "panel")
        self.assertEqual(result["editableUV2"], 3)
        with self.assertRaisesRegex(ValueError, "TEXCOORD_2"):
            check_uv(doc, (uv+.1).tobytes(), prim, packed, "panel")

    def test_channel_mask_is_independent_of_tint(self):
        image = {"uri": "stripe.png"}
        (self.tmp / "glb").mkdir()
        Image.new("RGBA", (1, 1), (255, 128, 0, 0)).save(self.tmp / "glb" / image["uri"])
        params = dict(BASE_COLOR=dict(image=image, channel="R"),
                      OPACITY=dict(image=image, channel="G", factor=[.5]))
        packed = self.tmp / "stripe.png"
        Image.new("RGBA", (1, 1), (137, 137, 137, 64)).save(packed)
        sources = {image["uri"]: dict(srgb=False)}
        self.assertEqual(check_decal_image(packed, self.tmp, params, sources), ("G", 4))
        params["OPACITY"]["channel"] = "R"
        with self.assertRaisesRegex(ValueError, "differs"):
            check_decal_image(packed, self.tmp, params, sources)

    def test_linear_filter_and_identity(self):
        values = np.arange(256, dtype="u1")
        np.testing.assert_array_equal(srgb(linear(values)), values)
        pixels = np.array([[[1], [0]]], "f4")
        np.testing.assert_allclose(sample(pixels, np.array([[0, 0], [.5, 1]], "f4")), [[.5], [.5]])
        np.testing.assert_allclose(sample(pixels, np.array([[0, 0]], "f4"), False), [[1]])
        self.assertNotEqual(swatch("decal/Stripe"), swatch("Stripe"))
        with self.assertRaises(ValueError):
            local(self.tmp, "..", "texture.png")

    def test_visible_triangle_and_near_plane(self):
        raster = rasterizer(self.tmp)
        points = np.array([[-1,-1,2,0,0], [1,-1,2,1,0], [0,1,2,.5,1]], "f8")
        ix = np.array([[0, 1, 2]], "u4")
        depth = np.zeros((9, 9), "f4")
        uv = np.zeros((9, 9, 2), "f4")
        ids = np.full((9, 9), -1, "i4")

        def draw(verts, label):
            return raster(verts, 3, ix, 1, 6, 9, 9, depth, uv, ids, label)

        self.assertEqual(draw(points, 1), 0)
        self.assertEqual(ids[4, 4], 1)
        np.testing.assert_allclose(uv[4, 4], [.5, .5])
        self.assertAlmostEqual(depth[4, 4], .5)
        points[:, 2] += 1
        self.assertEqual(draw(points, 2), 0)
        self.assertEqual(ids[4, 4], 1)
        points[2, 2] = -1
        self.assertEqual(draw(points, 3), 0)
        self.assertIn(3, ids)
        ix[0, 2] = 3
        self.assertNotEqual(draw(points, 4), 0)

    def test_recorded_benchmarks(self):
        report = json.loads((HERE / "material-inputs.json").read_text())
        lower, ocean = report["lower"], report["ocean"]
        self.assertEqual(lower["bindings"], 1348)
        self.assertEqual(lower["neutral"], [])
        self.assertEqual((lower["decals"]["projectors"], lower["decals"]["images"]), (51, 12))
        self.assertEqual((lower["after"]["paintMask"], lower["after"]["glass"],
                          lower["after"]["flicker"]), (73, 6, 3))
        self.assertEqual({x["role"] for x in ocean["neutral"]}, {"grid", "bed", "hull"})
        for d in (lower, ocean):
            self.assertEqual(d["UVPairs"]["editableUV2"], d["UVPairs"]["editableUV3"])
            self.assertTrue(d["valuesChecked"] > 0)
        sheets = json.loads((HERE / "material-views.json").read_text())
        for view in ("Street", "Bridge"):
            for key, decals in (("before", False), ("after", True)):
                counts = sheets[key]["visibleSamples"][view]
                self.assertEqual(any(k.startswith("decal/") and n for k,n in counts.items()), decals)


if __name__ == "__main__":
    unittest.main()
