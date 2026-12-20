"""World Partition, plugin discovery and source staging contracts. No editor required."""
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace as Record
from unittest import TestCase, main
from unittest.mock import patch

from tools.agent import unreal_inventory as inv, unreal_partition as wp, unreal_project as project
from tools.agent import cli


class Packages(TestCase):
    def setUp(self):
        outer = tempfile.TemporaryDirectory()
        self.addCleanup(outer.cleanup)
        self.root = Path(outer.name)
        self.src = self.root / "source" / "Test.uproject"
        self.src.parent.mkdir()
        self.src.write_text(json.dumps(dict(
            Modules=[dict(Name="Weather")],
            Plugins=[dict(Name=name, Enabled=True) for name in ("Installed", "Absent", "Local")],
        )))
        self.editor = self.root / "Engine/Binaries/Linux/UnrealEditor-Cmd"
        self.editor.parent.mkdir(parents=True)
        self.editor.touch(mode=0o700)
        for path in (self.root / "Engine/Plugins/Editor/Installed/Installed.uplugin",
                     self.src.parent / "Plugins/Local/Local.uplugin"):
            path.parent.mkdir(parents=True)
            path.write_text("{}")
        self.content = self.src.parent / "Content"
        for path in ("Maps/Block.umap", "Maps/Hall.umap",
                     "__ExternalActors__/Maps/Block/S/1/A.uasset",
                     "__ExternalActors__/Maps/Block/T/2/B.uasset",
                     "__ExternalActors__/Maps/Hall/A.uasset",
                     "__ExternalObjects__/Maps/Hall/B.uasset"):
            file = self.content / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(b"fixture")
        self.dst = self.root / "export"

    def test_inventory(self):
        with patch.dict(os.environ, UE_EDITOR=str(self.editor)):
            result = project.scan(self.src)
        data = result["packages"]
        self.assertEqual(data["external_actors_by_map"], {"/Game/Maps/Block": 2, "/Game/Maps/Hall": 1})
        self.assertEqual(data["external_objects"], 1)
        self.assertEqual(data["bytes"], 42)
        descriptors = result["dependencies"]["descriptors"]
        self.assertEqual(descriptors["project"], ["Local"])
        self.assertEqual(descriptors["engine"], ["Installed"])
        self.assertIn("Absent", descriptors["not_found"])
        with patch.object(project, "_editor", return_value=None):
            unverified = project.scan(self.src)["dependencies"]["descriptors"]
            self.assertFalse(unverified["not_found"])
            self.assertIn("Installed", unverified["unchecked"])

    def test_link_and_lfs(self):
        (self.content / "link.uasset").symlink_to(self.src)
        (self.content / "small.uasset").write_text("version https://git-lfs.github.com/spec/v1\n")
        data = project.scan(self.src)["packages"]
        self.assertEqual((data["linked"], data["lfs_pointers"]), (1,1))
        with patch.object(project, "_run_editor") as run:
            with self.assertRaisesRegex(ValueError, "Git LFS"):
                project.export_project(self.src, "/Game/Maps/Hall", self.dst, content_only=True)
            run.assert_not_called()
        self.assertFalse(self.dst.exists())

    def test_staged_receipt(self):
        def files():
            return {f.relative_to(self.src.parent): f.read_bytes()
                    for f in self.src.parent.rglob("*") if f.is_file()}

        def command(editor, staged, level, target, **kw):
            self.assertEqual(kw["region_cm"], [-1,-2,-3,1,2,3])
            self.assertNotEqual(staged, self.src)
            self.assertNotIn("Modules", json.loads(staged.read_bytes()))
            (target / "scene.json").write_text(json.dumps(dict(
                version=1, actors=[], source=dict(map=level, partition=dict(
                    available=True, requested=2, unobserved=1, observed=1)))))
        before = files()
        with patch.dict(os.environ, UE_EDITOR=str(self.editor)), patch.object(
                project, "_run_editor", side_effect=command):
            out = project.export_project(self.src, "/Game/Maps/Block", self.dst,
                                         content_only=True, region_cm="-1,-2,-3,1,2,3")
        self.assertEqual(before, files())
        receipt = json.loads((self.dst / "scene.json").read_bytes())["source"]["audit"]
        self.assertEqual(receipt, out["source_audit"])
        self.assertEqual(receipt["map_external_actors"], 2)
        self.assertIn("Local", receipt["omitted"])
        self.assertIn("Weather", receipt["modules"])
        self.assertNotIn(str(self.root), json.dumps(receipt))
        self.assertIn("1 requested", " ".join(out["warnings"]))

    def test_argparse(self):
        args = cli.normalized(["unreal", "export", "City.uproject", "--out", "a",
                               "--region-cm", "-100,-20,-2,100,20,2"])
        opt = cli.command_tree()[0].parse_args(args)
        self.assertEqual(inv.parse_region(opt.region_cm), [-100,-20,-2,100,20,2])
        for arg in ("", "1", "1,2,3,1,4,5", "NaN,0,0,1,2,3", "0,0,0,1,2,inf", [1,2,3]):
            with self.assertRaisesRegex(ValueError,"region-cm"):
                inv.parse_region(arg)


def actor(k, **kw):
    code = Record(a=k, b=1, c=-2, d=3)
    return Record(guid=code, actor_guid=code, name=str(k), **kw)


class Selection(TestCase):
    def setUp(self):
        self.items = [actor(1), actor(2), actor(3, is_spatially_loaded=False),
                      actor(4, actor_is_editor_only=True), actor(5, runtime_grid="Far")]
        self.all = [self.items[0], self.items[2], actor(6)]
        self.box = Record(set_editor_property=lambda key,truth:setattr(self.box,key,truth))
        self.api = Record(ActorDesc=object, Actor=object, EditorActorSubsystem=object,
                          get_editor_subsystem=lambda k:self, WorldPartitionBlueprintLibrary=self,
                          Vector=lambda *v:tuple(v), Box=lambda **kw:self.box)
        self.loaded = []

    def get_actor_descs(self):
        return self.items

    def get_all_level_actors(self):
        return self.all

    def get_intersecting_actor_descs(self, box):
        return self.items[1:2]+self.items[4:]

    def load_actors(self, ids):
        self.loaded.extend(ids)
        self.all.append(self.items[1])

    def test_default_observes_only(self):
        with patch.dict(os.environ, SCHWARTZ_REGION_CM=""):
            actors, result = wp.actors_and_coverage(self.api)
        self.assertEqual(self.loaded, [])
        self.assertEqual(actors,self.all)
        self.assertEqual(result["observed"],2)
        self.assertEqual(result["unobserved"],2)

    def test_requested_and_missing(self):
        with patch.dict(os.environ, SCHWARTZ_REGION_CM="[1,2,3,4,5,6]"):
            actors, result = wp.actors_and_coverage(self.api)
        self.assertTrue(self.box.is_valid)
        self.assertEqual([x.a for x in self.loaded], [2,3,5])
        self.assertEqual([a.name for a in actors], ["3","6","2"])
        self.assertEqual(result["observed"],2)
        self.assertEqual(result["outside"],1)
        self.assertEqual(result["unobserved"],1)
        self.assertEqual(result["missing_sample"][0]["grid"],"Far")
        self.assertEqual(wp.guid(self.loaded[0]),"0000000200000001fffffffe00000003")

    def test_refuse_fallback(self):
        self.api.WorldPartitionBlueprintLibrary = None
        with patch.dict(os.environ, SCHWARTZ_REGION_CM="[1,2,3,4,5,6]"), self.assertRaisesRegex(
                RuntimeError,"partitioned map"):
            wp.actors_and_coverage(self.api)

    def test_mesh_bounds_still_apply_when_runtime_streaming_is_off(self):
        self.items[0].is_spatially_loaded = False
        self.items[0].native_class = Record(get_name=lambda: "StaticMeshActor")
        self.items[2].native_class = Record(get_name=lambda: "DirectionalLight")
        with patch.dict(os.environ, SCHWARTZ_REGION_CM="[1,2,3,4,5,6]"):
            actors, result = wp.actors_and_coverage(self.api)
        self.assertNotIn(self.items[0], actors)
        self.assertIn(self.items[2], actors)
        self.assertEqual(result["intersecting"], 2)


if __name__ == "__main__":
    main()
