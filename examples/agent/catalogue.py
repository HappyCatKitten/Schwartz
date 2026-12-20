"""Publish the toolkit's actual MCP tools/list response without executing any tools."""

import argparse
import asyncio
import json
from pathlib import Path
import sys

from mcp.shared.memory import create_connected_server_and_client_session

ENGINE = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ENGINE))

from tools.agent.project import write
from tools.agent.protocol import make_server


async def catalogue():
    tools = []
    async with create_connected_server_and_client_session(make_server(ENGINE)) as client:
        cursor = None
        while True:
            page = await client.list_tools(cursor=cursor)
            tools.extend(t.model_dump(mode="json", by_alias=True, exclude_none=True) for t in page.tools)
            cursor = page.nextCursor
            if not cursor:
                return {"tools": tools}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Destination JSON file")
    args = parser.parse_args()
    data = asyncio.run(catalogue())
    write(args.output, json.dumps(data, ensure_ascii=False, allow_nan=False, separators=(",", ":")) + "\n")
    print(f"Wrote {len(data['tools'])} MCP tools to {args.output}")


if __name__ == "__main__":
    main()
