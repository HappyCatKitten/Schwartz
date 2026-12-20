"""Short terminal readouts. --json always returns full per-frame and per-actor results."""

import json


def display(result):
    print(("OK" if result["ok"] else "FAIL") + "  schwartz " + result["command"])

    def line(key, value):
        text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
        print(f"  {key:17} {text}")

    if "error" in result:
        line("error", result["error"])
        return
    mode = result.get("mode")
    if mode:
        line("render", f"{result['width']} × {result['height']}    {result['device']}")
    if mode == "benchmark":
        line("throughput", f"{result['fps']:.1f} fps over {result['frames']} frames (unpaced)")
        if result.get("targetFps"):
            line("target", f"{result['targetFps']} fps")
        for metric in ("cpu_ms", "gpu_ms"):
            stats = result["metrics"].get(metric)
            if stats and stats.get("count"):
                line(metric, f"{stats['mean']:.2f} mean    {stats['p95']:.2f} p95")
    elif mode == "inspect":
        for shot in result["shots"]:
            line(
                shot["file"],
                f"{shot['triangles']:,} triangles    {shot['draws']} draws    {shot['visible']} visible",
            )
        if result.get("approved"):
            line("approved", result["baseline"])
        for match in result.get("comparisons", []):
            line(
                "pass" if match["passed"] else "changed",
                f"{match['file']}    {match['fraction']:.3%} changed",
            )
        if result.get("blank_views"):
            line("blank views", result["blank_views"])
    elif mode == "playtest":
        line("simulation", f"{result['frames']} frames    {result['assertions']} assertions")
        for i, step in enumerate(result["steps"], 1):
            if step["failed"]:
                line(f"step {i}", step["failed"])
    elif mode == "record":
        line(
            "video",
            f"{result['seconds']} s    {result['fps']} fps    {result['directory']}/film.mp4",
        )
    elif result["command"] == "list":
        line("assets", list(result["assets"]))
        line("materials", list(result["materials"]))
        for actor in result["actors"]:
            line(actor["name"], f"{actor['asset']} at {actor['at']}")
    elif result["command"] == "library search":
        for item in result["items"]:
            line(
                item["id"],
                f"{item['name']}    {item['license']}" + ("    cached" if item["cached"] else ""),
            )
    elif result["command"] == "doctor":
        details = result.get("diagnostics", {})
        if "scene" in details:
            line("scene", details["scene"])
        if "lighting" in details:
            line("lighting", details["lighting"])
    else:
        for key, value in result.items():
            if (
                key not in ("ok", "command", "warnings", "errors", "gallery", "report")
                and value != []
            ):
                line(key, value)
    for key in ("errors", "warnings"):
        for message in result.get(key, [])[:8]:
            line(key[:-1], message)
        if len(result.get(key, [])) > 8:
            line(key, "Use --json for all messages.")
    for key in ("gallery", "report"):
        if key in result:
            line(key, result[key])
