"""Small independent fixtures for the OceanResearch verifier and production adapter."""
from copy import deepcopy
import json
import math
import os
from pathlib import Path
import sys
import tempfile
import unittest

import ocean_verify as verify

ROOT = Path(os.getenv("SCHWARTZ_ROOT", Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(ROOT))
from tools.agent import unreal_ocean as adapter
from tools.agent.unreal import convert_scene


def literal(name, value):
    return dict(name=name, value=str(value), links=[])


def linked(name, origin, output):
    return dict(name=name, value="", links=[[origin, output]])


def fixture():
    # Deliberately scramble branch iteration and the indices of generated nodes.
    switch = "K2Node_SwitchEnum_8"
    initial = "K2Node_FunctionEntry_0"
    weather = {initial: [], switch: [linked("Selection", initial, "Weather")]}
    changes = {initial: [], switch: [linked("Selection", initial, "TargetWeather")]}
    apply = {"K2Node_VariableGet_8": []}
    for i in (4, 2, 1, 0, 5, 3):
        origin, output = switch, f"NewEnumerator{i}"
        weather[f"K2Node_FunctionResult_{13-i}"] = [
            linked("execute", origin, output), literal("Intensity", i/5)]
        for j, key in enumerate(reversed(verify.TARGETS)):
            name = f"K2Node_VariableSet_{301-j-17*i}"
            changes[name] = [linked("execute", origin, output), literal("Target"+key, i/8)]
            origin, output = name, "then"
    for i, key in enumerate(verify.RANGES):
        name = f"K2Node_CallFunction_{i}"
        apply[name] = [literal("A", i/10), literal("B", 1),
                       linked("Alpha", "K2Node_VariableGet_8", "WeatherIntensity")]
        apply[f"K2Node_VariableSet_{i}"] = [linked(key, name, "ReturnValue")]
    return dict(GetIntensityForWeather=weather, SetTransitionValues=changes, ApplyWeatherValues=apply)


def train():
    tag = "_31_" + "FA" * 16
    return (f"(Direction{tag}=(X=1,Y=-.25),Steepness{tag}=.1,Enabled{tag}=True,"
            f"Amplitude{tag}=25,Wavelength{tag}=2000,Speed{tag}=1.25)")


def boat():
    return [
        dict(actor="Boat_1", actor_cls="BP_Boat_C", mesh="hull"),
        dict(actor="Boat_1", actor_cls="BP_Boat_C", cls="CameraActor", name="Camera",
             settings={"field_of_view": 90.0, "aspect_ratio": 1.77},
             p=[-10, 0, 1], forward=[1, 0, 0]),
    ]


def record():
    states, ranges = verify.weather(fixture())
    hull = {verify.lower(key): 1 for key in verify.DRIVE + verify.FLOAT}
    hull.update(linearDamping=.2, angularDamping=1, fullSteeringSpeed=100, mass=1000,
                centerOfMass=[0, 0, 0], propeller=[-1, 0, 0], inertia=[120, 110, 115],
                points=[[i, 0, j] for i in (-1, 0, 1) for j in (-1, 1)])
    return dict(version=1, seaLevel=4, timeScale=1, maxRainSpawnRate=8000, boat=hull,
                waveA=verify.wave(train()), waveB=verify.wave(train()), weather=states,
                ranges=ranges, wake=[[-1, 0, -1], [-1, 0, 1]])


class Checks(unittest.TestCase):
    def test_exact_record(self):
        conf = record()
        adapter.validate(conf)
        for k in ("speed", "direction", "amplitude", "steepness", "wavelength"):
            altered = deepcopy(conf)
            del altered["waveB"][k]
            with self.assertRaises(ValueError):
                adapter.validate(altered)
        with self.assertRaises(ValueError):
            verify.equal({"speed": 1}, {"speed": True}, "Numeric types")

    def test_wave_struct(self):
        text = train()
        wave = verify.wave(text)
        self.assertEqual(adapter.wave(text), wave)
        self.assertEqual([wave["direction"], wave["amplitude"], wave["wavelength"]],
                         [[1, -.25], .25, 20.0])
        for bad in (text[:-1], text.replace("Direction", "Wrong"), text[:-1]+",Speed=2)",
                    text.replace("=25,", "=nan,"), text.replace("X=1", "X=NaN"),
                    text.replace("1.25", "1e999"), text.replace("True", "0")):
            for parse in (adapter.wave, verify.wave):
                with self.subTest(wave=bad, parser=parse.__module__), self.assertRaises(ValueError):
                    parse(bad)
        self.assertEqual(adapter.wave(text.replace("True", "False"))["amplitude"], 0)

    def test_branch_order(self):
        graph = fixture()
        observed = verify.weather(graph)
        self.assertEqual(observed, adapter.weather(verify.graph_adapter({"graphs": graph})))
        self.assertEqual([row["intensity"] for row in observed[0]], [0, .2, .4, .6, .8, 1])
        self.assertEqual(observed[0][4]["cloudCoverage"], .5)
        self.assertEqual(observed[1]["clarity"], [.5, 1])

    def test_ambiguous_or_malformed_weather(self):
        for section in fixture():
            graph = fixture()
            target = graph[section]
            prefix = "K2Node_FunctionResult_" if section == "GetIntensityForWeather" else "K2Node_VariableSet_"
            original = next(row for name, row in target.items() if name.startswith(prefix))
            target[prefix+"1000"] = original
            with self.subTest(graph=section), self.assertRaises(ValueError):
                verify.weather(graph)
            with self.assertRaises(ValueError):
                adapter.weather(verify.graph_adapter({"graphs": graph}))
        for invalid in ("dynamic", "not_finite", "wrong_output", "cycle"):
            graph = fixture()
            lerp = graph["ApplyWeatherValues"]["K2Node_CallFunction_3"]
            if invalid == "dynamic":
                lerp[1]["links"] = [["K2Node_VariableGet_8", "WeatherIntensity"]]
            elif invalid == "not_finite":
                lerp[0]["value"] = "NaN"
            elif invalid == "wrong_output":
                graph["ApplyWeatherValues"]["K2Node_VariableSet_3"][0]["links"][0][1] = "Other"
            else:
                node = "K2Node_VariableSet_301"
                graph["SetTransitionValues"][node][0]["links"] = [[node, "then"]]
            with self.subTest(case=invalid), self.assertRaises(ValueError):
                verify.weather(graph)
            with self.assertRaises(ValueError):
                adapter.weather(verify.graph_adapter({"graphs": graph}))

    def test_projection(self):
        rows = boat()
        self.assertEqual(adapter.boat_camera(rows), "Camera")
        for change in (dict(visible=False), dict(settings={}), dict(forward=[0, 0, 0]),
                       dict(actor="Other"), dict(p=[False, 1, 1]), dict(p=[math.inf, 1, 1]),
                       dict(settings={"aspect_ratio": 1.5, "field_of_view": 180})):
            with self.subTest(change=change), self.assertRaises(ValueError):
                adapter.boat_camera([rows[0], {**rows[1], **change}])

    def test_convert_rejects_lost_camera_before_loading_geometry(self):
        src = dict(version=1, source=dict(level=verify.LEVEL, map=verify.LEVEL,
                                         project="OceanResearch.uproject", up="Z", units="cm"),
                   actors=boat()[:1], ocean=record())
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            path = folder / "scene.json"
            path.write_text(json.dumps(src))
            with self.assertRaisesRegex(ValueError, "boat camera"):
                convert_scene(path, folder/"cooked")

    def test_duplicate_keys_and_invalid_values(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "scene.json"
            for bad in ('{"x":0,"x":1}', '{"x":NaN}', '{"x":1e999}', '{"x":-Infinity}'):
                path.write_text(bad)
                with self.subTest(data=bad), self.assertRaises(ValueError):
                    verify.read(path)


if __name__ == "__main__":
    unittest.main()
