"""Run real engine probes, store machine-readable telemetry and compare sRGB pixels."""

import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from .gallery import benchmark_page, comparison_page, gallery, playtest_page
from .outputs import check_destination, install
from .packager import build, cache
from .project import HERE, inside, name, number, project, read, write
from .workspace import source_path


def run_browser(request, temp):
    script = HERE / "browser.cjs"
    params = temp / "request.json"
    write(params, request)
    worker = subprocess.run(
        ["node", str(script), str(params)], capture_output=True, text=True, timeout=1800
    )
    try:
        result = json.loads(worker.stdout)
    except ValueError:
        raise RuntimeError(
            f"Browser did not return JSON. Check Playwright and Node. {worker.stderr[-1200:]}"
        ) from None
    if worker.returncode not in (0, 1) or "error" in result:
        raise RuntimeError(result.get("error", worker.stderr[-1200:]))
    if worker.returncode == 1:
        result["passed"] = False
    return result


def compare(before, after, folder, tolerance, limit):
    import numpy as np
    from PIL import Image

    if before["files"] != after["files"]:
        raise ValueError("View set differs from the baseline. Use the same camera options.")
    results = []
    for file in after["files"]:
        source = inside(before["directory"], file)
        dest = inside(folder, file)
        with Image.open(source) as a, Image.open(dest) as b:
            if a.size != b.size or max(a.size) > 4096:
                raise ValueError(f"{file} dimensions differ from baseline")
            original = np.array(a.convert("RGB"), dtype=np.int16)
            current = np.array(b.convert("RGB"), dtype=np.int16)
        delta = np.abs(original - current)
        mask = delta.max(axis=2) > tolerance
        heat = (current.mean(axis=2, keepdims=True) * 0.23 * np.array([0.78, 0.92, 1.12])).astype(
            "uint8"
        )
        heat[mask] = [255, 92, 42]
        changed = float(mask.mean())
        Image.fromarray(heat).save(folder / ("diff-" + file))
        shutil.copyfile(source, folder / ("before-" + file))
        results.append(
            dict(
                file=file,
                changed_pixels=int(mask.sum()),
                fraction=changed,
                mean_absolute_error=float(delta.mean()),
                max_delta=int(delta.max()),
                passed=changed <= limit,
            )
        )
    return results


VIEW_OPTIONS = {"width", "height", "angles", "camera", "light", "elevation", "focus", "view"}


def browser(root, opt, sandbox=None):
    cmd = opt.command
    visual = cmd == "test" and opt.visual
    if cmd == "test" and not visual and opt.update:
        raise ValueError("Use test --visual --update to approve rendered views.")
    mode = ("inspect" if visual else "playtest") if cmd == "test" else cmd
    work = cache(root)
    dest = inside(root, opt.out) if opt.out else inside(work, cmd)
    if (
        dest == root
        or dest == work
        or dest == root / "dist"
        or dest.is_relative_to(root / "baselines")
    ):
        raise ValueError("Choose a dedicated output folder outside the baseline directory")
    check_destination(dest, "report.json")
    opts = {}
    for key in [
        "width",
        "height",
        "angles",
        "camera",
        "light",
        "elevation",
        "focus",
        "view",
        "seconds",
        "fps",
        "frames",
        "target_fps",
        "steps",
        "path",
    ]:
        value = getattr(opt, key, None)
        if value is not None:
            if key in ("steps", "path"):
                value = read(source_path(root, value, sandbox))
            opts["targetFps" if key == "target_fps" else key] = value
    if mode == "playtest" and "steps" not in opts and (root / "playtest.json").is_file():
        opts["steps"] = read(inside(root, "playtest.json"))
    if visual:
        number(opt.tolerance, 0, 255, "tolerance")
        number(opt.max_change, 0, 1, "max-change")
        baseline = inside(root, "baselines", name(opt.baseline))
        if opt.update:
            check_destination(baseline, "baseline.json")
        else:
            if not (baseline / "baseline.json").is_file():
                raise ValueError(
                    "No approved baseline. Review an inspect run, then use test --visual --update."
                )
            before = read(inside(baseline, "baseline.json"))
            if (
                not isinstance(before.get("options"), dict)
                or not before["options"].keys() <= VIEW_OPTIONS
            ):
                raise ValueError("Baseline contains invalid render options.")
            if any(before["options"].get(k) != v for k, v in opts.items()):
                raise ValueError(
                    "Explicit render options differ from baseline. Omit them to reuse the recorded settings."
                )
            opts = before["options"]
            before["directory"] = baseline
    stats = build(root, agent=True)
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        tmp = Path(tmp)
        stage = tmp / "result"
        stage.mkdir()
        result = run_browser(dict(opts, mode=mode, html=stats["html"], output=str(stage)), tmp)
        result["directory"] = str(dest)
        result["warnings"] = stats["warnings"]
        if mode == "inspect":
            from PIL import Image

            invalid = []
            for shot in result["shots"]:
                with Image.open(inside(stage, shot["file"])) as image:
                    flat = all(a == b for a, b in image.convert("RGB").getextrema())
                if flat or not shot["visible"] or not shot["triangles"]:
                    invalid.append(shot["file"])
            if invalid:
                result["blank_views"] = invalid
                result["passed"] = False
            if visual:
                result["baseline"] = opt.baseline
                if opt.update:
                    if invalid:
                        raise ValueError(f"Refusing to approve blank views: {invalid}")
                    new = tmp / "baseline"
                    new.mkdir()
                    for file in result["files"]:
                        shutil.copyfile(stage / file, new / file)
                    # Record actual defaults as well as requested overrides.
                    options = dict(opts)
                    for k in ("width", "height", "camera", "light", "view", "focus"):
                        if result.get(k) is not None:
                            options[k] = result[k]
                    if "angles" not in options:
                        options["angles"] = len(result["files"])
                    write(
                        new / "baseline.json",
                        dict(
                            options=options,
                            files=result["files"],
                            device=result["device"],
                            shots=result["shots"],
                        ),
                    )
                    result["approved"] = True
                else:
                    if before["device"] != result["device"]:
                        result["warnings"].append(
                            "Rendering device changed since baseline approval"
                        )
                    diff = compare(before, result, stage, opt.tolerance, opt.max_change)
                    result["comparisons"] = diff
                    result["passed"] = not invalid and all(x["passed"] for x in diff)
                    comparison_page(stage, diff, opt.baseline, opt.tolerance, opt.max_change)
            if not (stage / "index.html").exists():
                gallery(stage, result, project(root)["title"])
            result["gallery"] = str(dest / "index.html")
        elif mode in ("benchmark", "playtest"):
            (benchmark_page if mode == "benchmark" else playtest_page)(
                stage, result, project(root)["title"]
            )
            result["gallery"] = str(dest / "index.html")
        result["report"] = str(dest / "report.json")
        write(stage / "report.json", result)
        install(stage, dest, "report.json")
        if visual and opt.update:
            install(new, baseline, "baseline.json")
        return result
