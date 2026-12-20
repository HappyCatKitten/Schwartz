"""Exercise the data adapter and section remapping without an Unreal installation."""

import struct
import sys
import unittest
from copy import deepcopy
from pathlib import Path
from types import SimpleNamespace

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.agent import unreal_ocean as ocean
from tools.agent.ocean_scene import heightfield
from tools.agent.unreal_sections import restore_sections


def pin(value=0, source=None):
    return {"value": str(value), "from": [source] if source else []}


def fixture():
    # Node numbers and enum branch order deliberately differ.
    transition, intensity, apply = {}, {}, {}
    for branch in [3, 5, 1, 4, 2, 0]:
        key = f"K2Node_SwitchEnum_17.NewEnumerator{branch}"
        intensity[f"K2Node_FunctionResult_{13 - branch}"] = dict(
            execute=pin(source=key), Intensity=pin(branch / 5)
        )
        for i, field in enumerate(ocean.TARGETS):
            name = f"K2Node_VariableSet_{301 - i - branch * 17}"
            transition[name] = {
                "execute": pin(source=key),
                "Target" + field: pin(
                    -0.2 if field == "CloudCoverage" and not branch else branch / 5
                ),
            }
            key = name + ".then"
    for i, field in enumerate(ocean.RANGES):
        name = f"K2Node_CallFunction_{i}"
        apply[name] = dict(
            A=pin(0.5), B=pin(1), Alpha=pin(source="K2Node_VariableGet_5.WeatherIntensity")
        )
        apply[f"K2Node_VariableSet_{i}"] = {field: pin(source=name + ".ReturnValue")}
    return dict(
        GetIntensityForWeather=intensity, SetTransitionValues=transition, ApplyWeatherValues=apply
    )


def config():
    weather, ranges = ocean.weather(fixture())
    boat = {ocean.lower(key): 1 for key in ocean.DRIVE + ocean.FLOAT}
    boat.update(
        linearDamping=0.2,
        angularDamping=1,
        fullSteeringSpeed=100,
        mass=1000,
        centerOfMass=[0, 0, 0],
        propeller=[-1, 0, 0],
        inertia=[120, 110, 115],
        points=[[1, 1, 1]] * 6,
    )
    train = dict(direction=[1, 0], amplitude=0.2, wavelength=20, speed=1, steepness=0.1)
    return dict(
        version=1,
        seaLevel=4,
        timeScale=1,
        maxRainSpawnRate=8000,
        boat=boat,
        waveA=train,
        waveB=deepcopy(train),
        weather=weather,
        ranges=ranges,
        wake=[[-1, 0, 1], [-1, 0, -1]],
    )


class Ocean(unittest.TestCase):
    def test_wave_struct(self):
        suffix = "_3_" + "42" * 16
        fields = f"(Enabled{suffix}=True,Direction{suffix}=(X=1,Y=-.1),Amplitude{suffix}=78,Wavelength=2100,Speed=1.2,Steepness=.2)"
        self.assertEqual(
            ocean.wave(fields),
            dict(amplitude=0.78, wavelength=21, direction=[1, -0.1], speed=1.2, steepness=0.2),
        )
        self.assertEqual(ocean.wave(fields.replace("True", "False"))["amplitude"], 0)
        with self.assertRaises(ValueError):
            ocean.wave("(Wavelength=500)")

    def test_order_and_links(self):
        states, ranges = ocean.weather(fixture())
        self.assertEqual([w["intensity"] for w in states], [0, 0.2, 0.4, 0.6, 0.8, 1])
        self.assertEqual(states[0]["cloudCoverage"], -0.2)
        self.assertEqual(states[3]["stormCloudAmount"], 0.6)
        self.assertEqual(ranges["foam"], [0.5, 1.0])
        for failure in ("loop", "variable", "missing"):
            with self.subTest(failure):
                graph = fixture()
                if failure == "loop":
                    graph["SetTransitionValues"]["K2Node_VariableSet_301"]["execute"] = pin(
                        source="K2Node_VariableSet_301.then"
                    )
                elif failure == "variable":
                    graph["ApplyWeatherValues"]["K2Node_CallFunction_3"]["Alpha"] = pin(
                        source="Node.Time"
                    )
                else:
                    graph["GetIntensityForWeather"].pop("K2Node_FunctionResult_11")
                with self.assertRaises(ValueError):
                    ocean.weather(graph)

    def test_validation(self):
        src = config()
        self.assertIs(ocean.validate(src), src)
        for key, name, invalid in [
            ("waveA", "wavelength", 0),
            ("waveB", "speed", float("nan")),
            ("waveA", "direction", [0, 0]),
            ("boat", "points", [[1, 1, 1]] * 5),
            ("boat", "mass", True),
            ("boat", "buoyancyDamping", 1e8),
            ("boat", "minSteeringSpeed", 101),
            ("boat", "inertia", [0, 0, 1]),
            ("ranges", "roughness", [0.2, 1.1]),
            ("ranges", "speed", [0, 9]),
            ("waveA", "amplitude", 4),
        ]:
            with self.subTest(field=name):
                doc = deepcopy(src)
                doc[key][name] = invalid
                with self.assertRaises(ValueError):
                    ocean.validate(doc)
        bad = config()
        bad["weather"][0]["rainIntensity"] = -0.2
        with self.assertRaises(ValueError):
            ocean.validate(bad)

    def test_grounding_patch(self):
        v = np.array(
            [
                [4, 4, 4],
                [5, 7, 5],
                [4, 2, 5],
                [5, 1, 4],
                [0, 0, 0],
                [10, 0, 0],
                [0, 0, 10],
                [10, 0, 10],
            ]
        )
        tr = [1, 0, 0, -5, 1, -5, 0, 0, 0, 1, 1, 1]
        bed = heightfield(v, tr)
        self.assertEqual(bed, dict(x=-1, z=-1, dx=1, dz=1, width=2, depth=2, heights=[5, 2, 3, 8]))
        tr[7] = 30
        with self.assertRaises(ValueError):
            heightfield(v, tr)


class Sections(unittest.TestCase):
    def setUp(self):
        self.body = bytearray(112)
        self.doc = {
            "accessors": [
                dict(bufferView=0, componentType=5126, count=6, type="VEC3"),
                dict(bufferView=1, componentType=5123, count=6, type="SCALAR"),
            ],
            "bufferViews": [dict(byteStride=16, byteLength=96), dict(byteOffset=96, byteLength=12)],
        }
        self.parts = [dict(attributes=dict(POSITION=0), indices=1, material=3)]
        self.pos = [SimpleNamespace(x=i * 100, y=i * 200, z=i * 300) for i in range(6)]
        for i in range(6):
            struct.pack_into("<3f", self.body, 16 * i, i, 3 * i, 2 * i)

    def repair(self):
        return restore_sections(
            self.doc,
            self.parts,
            self.body,
            [3, 3],
            lambda i: (self.pos[i * 3 : i * 3 + 3], [2, 0, 1]),
        )

    def test_remap(self):
        self.assertEqual(self.repair(), 1)
        self.assertEqual(struct.unpack_from("<6H", self.body, 96), (2, 0, 1, 5, 3, 4))
        self.assertEqual(restore_sections(self.doc, self.parts, self.body, [3], None), 0)

    def test_bad_section(self):
        self.pos[0].y = 30
        with self.assertRaisesRegex(ValueError, "vertex order"):
            self.repair()
        self.doc["bufferViews"][1]["byteLength"] = 4
        with self.assertRaisesRegex(ValueError, "buffer range"):
            self.repair()


if __name__ == "__main__":
    unittest.main()
