"""Run with python3 tests/toolkit_protocol.py. SCHWARTZ_TEST_BROWSER=1 adds a real render."""

import base64
from contextlib import asynccontextmanager
from io import BytesIO
import json
import os
from pathlib import Path
import tempfile
import unittest

from mcp import ClientSession, StdioServerParameters, types
from mcp.client.stdio import stdio_client
from PIL import Image

ENGINE = Path(__file__).resolve().parents[1]
TRIANGLE = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"


class ProtocolTests(unittest.IsolatedAsyncioTestCase):
    @asynccontextmanager
    async def server(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.workspace = Path(tmp).resolve() / "workspace"
            self.workspace.mkdir()
            params = StdioServerParameters(
                command=str(ENGINE / "schwartz"),
                args=["mcp", "--project", str(self.workspace)],
                cwd=ENGINE,
                env=dict(os.environ),
            )
            async with stdio_client(params) as streams, ClientSession(*streams) as client:
                self.client = client
                response = await client.initialize()
                self.assertEqual(response.serverInfo.name, "schwartz")
                yield

    async def call(self, tool, **args):
        reply = await self.client.call_tool("schwartz_" + tool, args)
        self.assertFalse(reply.isError, reply.content[0])
        self.assertIsInstance(reply.content[0], types.TextContent)
        self.assertEqual(json.loads(reply.content[0].text), reply.structuredContent)
        self.assertTrue(reply.structuredContent["ok"])
        return reply

    async def reject(self, tool, **args):
        reply = await self.client.call_tool("schwartz_" + tool, args)
        self.assertTrue(reply.isError)
        self.assertIsInstance(reply.content[0], types.TextContent)
        self.assertTrue(reply.content[0].text)
        if reply.structuredContent is not None:
            self.assertFalse(reply.structuredContent["ok"])
            self.assertTrue(reply.structuredContent["error"])
        return reply.content[0].text

    async def test_advertised_tools(self):
        async with self.server():
            response = await self.client.list_tools()
            schemas = {tool.name: tool.inputSchema for tool in response.tools}
            expected = (
                "new import optimise material library_search library_fetch library_add "
                "library_use place move remove list camera lighting_bake inspect test "
                "benchmark record playtest doctor build unreal_scan unreal_export unreal_convert unreal_city"
            ).split()
            self.assertEqual(set(schemas), {"schwartz_" + k for k in expected})
            for schema in schemas.values():
                self.assertEqual(schema["type"], "object")
                self.assertFalse(schema["additionalProperties"])
                self.assertEqual(schema["properties"]["project"]["default"], ".")
            for name in ("schwartz_unreal_convert", "schwartz_unreal_export"):
                for option in ("landscapes", "content_only", "ocean_research", "physics_bridges"):
                    self.assertEqual(schemas[name]["properties"][option]["type"], "boolean")
            self.assertEqual(schemas["schwartz_unreal_convert"]["properties"]["all_maps"]["type"], "boolean")
            self.assertNotIn("all_maps", schemas["schwartz_unreal_export"]["properties"])
            city = schemas["schwartz_unreal_city"]
            self.assertEqual(city["required"], ["source", "out"])
            self.assertTrue(city["properties"]["build"]["default"])
            self.assertEqual(city["properties"]["pitch"]["type"], "integer")
            place = schemas["schwartz_place"]
            self.assertEqual(place["required"], ["asset"])
            props = place["properties"]
            self.assertEqual(props["background"]["type"], "boolean")
            self.assertIn("fixed", props["body"]["enum"])
            for field in ("at", "rotation", "scale", "color"):
                v = props[field]
                self.assertEqual(
                    (v["type"], v["items"]["type"], v["minItems"], v["maxItems"]),
                    ("array", "number", 3, 3),
                )
            self.assertEqual(schemas["schwartz_optimise"]["properties"]["ratio"]["default"], 0.5)

    async def test_import_and_edit(self):
        async with self.server():
            await self.call("new", path="bay", empty=True)
            (self.workspace / "wing.obj").write_text(TRIANGLE)
            imported = await self.call("import", project="bay", source="../wing.obj", size=16)
            self.assertEqual(imported.structuredContent["triangles"], 1)
            await self.call(
                "place",
                project="bay",
                asset="wing",
                name="port",
                at=[0, 1, 0],
                scale=[2, 1, 1],
                body="fixed",
                background=True,
            )
            moved = await self.call(
                "move",
                project="bay",
                name="port",
                at=[-3.5, 2, 1],
                rotation=[0, 90, 0],
                color=[1, 0.2, 0.4],
                background=False,
            )
            expected = dict(
                name="port",
                asset="wing",
                at=[-3.5, 2, 1],
                rotation=[0, 90, 0],
                color=[1, 0.2, 0.4],
                scale=[2, 1, 1],
                body="fixed",
                background=False,
            )
            self.assertEqual(moved.structuredContent["actor"], expected)
            await self.reject("move", project="bay", name="port", at=[1, 2])
            await self.reject("move", project="bay", name="port", extra=True)
            await self.reject("move", project="bay", name="port", scale=[0, 1, 1])
            await self.reject("place", project="bay", name="port", asset="box")
            result = (await self.call("list", project="bay")).structuredContent
            self.assertIn("wing", result["assets"])
            self.assertEqual([a for a in result["actors"] if a["name"] == "port"], [expected])

    async def test_workspace_boundaries(self):
        async with self.server():
            await self.call("new", path="bay", empty=True)
            outside = self.workspace.parent / "outside.obj"
            outside.write_text(TRIANGLE)
            self.assertIn("workspace", await self.reject("new", path="../outside-project"))
            self.assertFalse((outside.parent / "outside-project").exists())
            self.assertIn("workspace", await self.reject("list", project=".."))
            self.assertIn(
                "workspace", await self.reject("import", project="bay", source="../../outside.obj")
            )
            if os.name == "posix":
                (self.workspace / "bay/link.obj").symlink_to(outside)
                self.assertIn(
                    "workspace", await self.reject("import", project="bay", source="link.obj")
                )
            await self.reject("inspect", project="bay", out="../../outside-report")
            self.assertFalse((outside.parent / "outside-report").exists())
            self.assertEqual(
                (await self.call("list", project="bay")).structuredContent["assets"], {}
            )

    @unittest.skipUnless(os.getenv("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1")
    async def test_inspect_returns_preview(self):
        async with self.server():
            await self.call("new", path="bay")
            reply = await self.call(
                "inspect",
                project="bay",
                focus="core",
                angles=2,
                width=320,
                height=180,
                out="renders",
            )
            result = reply.structuredContent
            self.assertEqual(result["mode"], "inspect")
            self.assertEqual(len(result["files"]), 2)
            for filename in result["files"]:
                with Image.open(self.workspace / "bay/renders" / filename) as shot:
                    self.assertEqual(shot.size, (320, 180))
            preview = reply.content[1]
            self.assertIsInstance(preview, types.ImageContent)
            self.assertEqual(preview.mimeType, "image/jpeg")
            with Image.open(BytesIO(base64.b64decode(preview.data, validate=True))) as sheet:
                self.assertEqual(sheet.format, "JPEG")
                self.assertEqual(sheet.size, (960, 270))
                self.assertTrue(any(lo < hi for lo, hi in sheet.getextrema()))


if __name__ == "__main__":
    unittest.main()
