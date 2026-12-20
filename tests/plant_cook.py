"""Run with python3 tests/plant_cook.py using the showcase build dependencies."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import cv2
import numpy as np
from PIL import Image

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from landscape_cook import coverage_scales, painted_mesh, plant_flags, prepare_layers


class PlantCookTests(unittest.TestCase):
    def test_only_transmitting_cards_are_plants(self):
        card=dict(hasCutout=True,twoSided=True)
        self.assertEqual(plant_flags(dict(card,name="ship_pinnace_sails")),0)
        self.assertEqual(plant_flags(dict(name="tree_bark",twoSided=True)),0)
        self.assertEqual(plant_flags(dict(card,name="tree_leaves",hasSubsurface=True)),128)
        self.assertEqual(plant_flags(dict(card,name="shrub",subsurfaceGain=1.5)),128|512)
        self.assertEqual(plant_flags(dict(card,name="flower_gazania",subsurfaceGain=1.)),256|512)
        self.assertEqual(plant_flags(dict(card,name="flower_gazania",subsurfaceGain=0.)),0)

    def test_heights_anchor_roots_and_leave_trunks_rigid(self):
        attrs=dict(POSITION=np.array([[0,-1,0],[1,0,0],[0,1,0],[0,3,1]]),
                   NORMAL=np.tile([0,0,1],(4,1)),TANGENT=np.tile([1,0,0,1],(4,1)),
                   TEXCOORD_0=np.ones((4,2)))
        tri=np.array([[0,1,2],[1,2,3]])
        parts=[(attrs,tri,0),(attrs,tri,1)]
        layers=[dict(hasCutout=True,hasSubsurface=True,twoSided=True),dict(hasCutout=False)]
        with patch("landscape_cook.glb_primitives",return_value=parts):
            v,_=painted_mesh("test.glb",[0,1],layers)
        np.testing.assert_allclose(v[:,9],[0,0,.032,.08,0,0,0,0])
        np.testing.assert_array_equal(v[:,11],[32]*4+[33]*4)

    def test_compact_coverage_and_subsurface_response(self):
        layer=dict(index=0,name="flower_heliophila",hasCutout=True,twoSided=True,
                   a="a.png",b="b.png",c="c.png",alphaCutoff=.3333,
                   subsurfaceGain=1.5,subsurfacePower=2)
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)
            (path/"compact").mkdir()
            Image.new("RGBA",(8,8),(0,0,128,255)).save(path/"c.png")
            Image.new("RGBA",(4,4),(0,0,128,1)).save(path/"compact/c.png")
            data=prepare_layers({"layers":[layer]},path)
        self.assertEqual(data["materials"][0][8],773)
        self.assertEqual(data["layers"][0]["coverage"],{"8x8":[1]*4,"4x4":[1]*3})
        self.assertEqual(data["layers"][0]["transmission"],[2,1.5])
        self.assertEqual(data["materials"][0][6:8],[1.,0.])

    def test_filtered_leaf_area(self):
        # Tilted leaves with narrow gaps and islands crossing repeat seams.
        alpha=np.ones((256,256),np.uint8)
        for i in range(13):
            for j in range(7):
                cv2.ellipse(alpha,(i*20,j*36),(6,15),26,0,360,255,-1)
        cutoff=.3333
        scales=coverage_scales(alpha,cutoff)
        self.assertEqual((scales[0],scales[-1]),(1.,1.))
        target=(alpha>=255*cutoff).mean()
        errors=[]
        for scale in scales[1:-2]:
            alpha=np.rint(alpha.reshape(len(alpha)//2,2,-1,2).mean((1,3)))
            # Integrate at 4x4 positions per texel across repeat seams.
            samples=(np.arange(len(alpha)*4,dtype=np.float32)+.5)/4-.5
            x,y=np.meshgrid(samples,samples)
            def area(gain):
                a=np.clip(np.rint(alpha*gain),0,255)
                grid=cv2.remap(a,x,y,cv2.INTER_LINEAR,borderMode=cv2.BORDER_WRAP)
                return (grid>=255*cutoff).mean()
            errors.append([abs(area(gain)-target) for gain in (1.,scale)])
        before,after=np.mean(errors,axis=0)
        self.assertLess(after,.015)
        self.assertLess(after,before*.3)


if __name__=="__main__":
    unittest.main()
