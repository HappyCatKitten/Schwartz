"""Typed MCP tools over stdio. No command strings, arbitrary executables or remote server."""

import argparse
import asyncio
import base64
import io
import json
from pathlib import Path

from mcp import types
from mcp.server.lowlevel import Server
from mcp.server.stdio import stdio_server

from .cli import command_tree, execute, triple
from .project import inside


def describe(parser):
    props = {
        "project": {
            "type": "string",
            "default": ".",
            "description": "Project folder relative to the configured workspace.",
        }
    }
    required = []
    for action in parser._actions:
        if action.dest in ("help", "open"):
            continue
        if action.type == triple:
            item = dict(type="array", items={"type": "number"}, minItems=3, maxItems=3)
        elif action.type in (int, float):
            item = dict(type="integer" if action.type == int else "number")
        elif isinstance(action, (argparse._StoreTrueAction, argparse.BooleanOptionalAction)):
            item = dict(type="boolean")
        else:
            item = dict(type="string")
        if action.choices:
            item["enum"] = list(action.choices)
        if action.help:
            item["description"] = action.help
        if action.required:
            required.append(action.dest)
        elif action.default is not None:
            item["default"] = action.default
        props[action.dest] = item
    return dict(type="object", properties=props, required=required, additionalProperties=False)


def preview(result):
    """Return small render previews without sending entire projects to the client."""
    from PIL import Image, ImageOps

    directory = Path(result["directory"])
    files = result["files"][:8]
    columns = 1 if len(files) == 1 else 2
    width = 960 if columns == 1 else 480
    height = width * 9 // 16
    sheet = Image.new("RGB", (columns * width, ((len(files) + columns - 1) // columns) * height))
    for i, filename in enumerate(files):
        with Image.open(inside(directory, filename)) as image:
            item = ImageOps.pad(image.convert("RGB"), (width, height))
            sheet.paste(item, (i % columns * width, i // columns * height))
    data = io.BytesIO()
    sheet.save(data, format="JPEG", quality=90)
    return types.ImageContent(
        type="image", mimeType="image/jpeg", data=base64.b64encode(data.getvalue()).decode()
    )


def make_server(folder):
    folder = folder.resolve(strict=True)
    if not folder.is_dir():
        raise ValueError("MCP workspace must be an existing directory")
    _, registry = command_tree()
    parsers = {"schwartz_" + k.replace(" ", "_"): (k, p) for k, p in registry.items()}
    server = Server("schwartz")
    lock = asyncio.Lock()

    @server.list_tools()
    async def tools():
        return [
            types.Tool(name=key, description=parser.description, inputSchema=describe(parser))
            for key, (_, parser) in parsers.items()
        ]

    @server.call_tool()
    async def invoke(name, arguments):
        command, parser = parsers[name]
        root = (folder / arguments.get("project", ".")).resolve()
        if not root.is_relative_to(folder):
            raise ValueError("Project must be inside the configured workspace.")
        values = {
            a.dest: arguments.get(a.dest, a.default) for a in parser._actions if a.dest != "help"
        }
        path = command.split()
        opt = argparse.Namespace(command=path[0], sub=path[1] if len(path) > 1 else None, **values)
        async with lock:
            result, code = await asyncio.to_thread(execute, root, opt, folder)
            content = [types.TextContent(type="text", text=json.dumps(result, allow_nan=False))]
            if result.get("mode") == "inspect" and result.get("files"):
                content.append(await asyncio.to_thread(preview, result))
            elif command == "unreal convert" and result.get("preview"):
                image = Path(result["preview"])
                content.append(
                    await asyncio.to_thread(
                        preview, {"directory": image.parent, "files": [image.name]}
                    )
                )
            return types.CallToolResult(
                content=content, structuredContent=result, isError=code != 0
            )

    return server


def serve(folder):
    async def start():
        server = make_server(folder)
        async with stdio_server() as (reader, writer):
            await server.run(reader, writer, server.create_initialization_options())

    asyncio.run(start())
