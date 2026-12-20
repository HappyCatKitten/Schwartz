# Build a Schwartz game with Codex

[Explore the live toolkit](https://happycatkitten.github.io/Schwartz/toolkit/) · [Install locally](agent-toolkit.md#install) · [Download all 24 MCP tool schemas](https://happycatkitten.github.io/Schwartz/toolkit/tools.json)

Give Codex or another coding agent a task with a visible result and a gameplay check.

> In a new `relay` project, place a blue beacon beside the path to the exit. Inspect four angles, check that the player can still collect the core and win, then build for the web. Return the gallery, test result and playable file. Preserve existing visual baselines.

## Try it in a terminal

After setup, run from the engine directory. For an existing project, skip `new` and start with `list` and `doctor`.

```sh
schwartz new relay --json
cd relay
schwartz list --json
schwartz doctor --json
schwartz place cylinder --name beacon --at 2,1,-3 --scale .45,2,.45 \
  --color .08,.45,1 --glow 2 --json
schwartz inspect --angles 4 --out views --json
schwartz test --json
schwartz build --web --json
```

Open `views/index.html` to check the silhouette and placement. To adjust it, use `schwartz move beacon --at 2.5,1,-3 --json` and render again with a fresh `--out` folder. Positions are metres with Y up.

The starter’s `playtest.json` checks the pickup and goal. Review the timeline at `.schwartz/test/index.html`. Ship `dist/index.html` only after the checks pass. Inspect `ok`, warnings and failed assertions in every response. Exit 1 means a failed check. Exit 2 means invalid input or a tool error.

## Use MCP instead

[Configure a local stdio server](agent-toolkit.md#connect-an-agent) with `schwartz mcp --project /absolute/workspace`. Choose a trusted workspace containing the projects and source assets. For the project above, send these calls in order.

| Tool | Arguments |
| --- | --- |
| `schwartz_list` | `{"project":"relay"}` |
| `schwartz_move` | `{"project":"relay","name":"beacon","at":[2.5,1,-3]}` |
| `schwartz_inspect` | `{"project":"relay","angles":4,"out":"revised"}` |
| `schwartz_test` | `{"project":"relay"}` |
| `schwartz_build` | `{"project":"relay","web":true}` |

Read `isError` and `structuredContent`. Inspection also returns a JPEG contact sheet. Use `tools/list` for the installed version. For planning without a server, fetch the [public JSON catalogue](https://happycatkitten.github.io/Schwartz/toolkit/tools.json) and select the tool’s `inputSchema` with `jq`.

```sh
curl -fsSL https://happycatkitten.github.io/Schwartz/toolkit/tools.json |
  jq '.tools[] | select(.name == "schwartz_move") | .inputSchema'
```

To generate the same catalogue for your checkout, run `python examples/agent/catalogue.py tools.json` from the engine directory.

## Keep changes reviewable

- Run `schwartz test --visual --json` against an approved baseline. Review the [image differences](agent-toolkit.md#catch-a-visual-regression) before approving a replacement. Reserve `--update` for intentional approvals.
- Keep source links, creators, licences and hashes with each asset. The [library](../tools/agent/assets_usage.md#keep-track-of-origins-and-permissions) preserves credits for registered GLBs. Direct imports need separate credit records. Verify redistribution rights before publishing.
- [Scan an Unreal project](unreal-conversion.md) before conversion. Opening it can run project code. Prefer an exported `scene.json` when the editor is unnecessary. For [maps with gameplay](unreal-gameplay.md), inspect each report's `gameplay` list and `maps[].routes` in the project summary. Test key actions, body motion and travel before treating a conversion as playable.
