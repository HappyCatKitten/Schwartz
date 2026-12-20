"""Portable inspection viewer. All frames stay as sibling PNG files."""

from html import escape
import json
from pathlib import Path
import re

from .project import write


def gallery(directory: Path, result: dict, title: str):
    data = {
        k: result.get(k) for k in ("width", "height", "camera", "light", "view", "focus", "shots")
    }
    data["title"] = title
    if not data["shots"]:
        raise ValueError("No views to display")
    for shot in data["shots"]:
        if not re.fullmatch(r"angle-\d+\.png", shot["file"]):
            raise ValueError("Expected relative frame names")
    encoded = json.dumps(data, ensure_ascii=True, allow_nan=False).replace("<", r"\u003c")
    write(directory / "index.html", PAGE.replace("/*DATA*/", encoded))


LOGO = """ <svg width="30" height="28" viewBox="0 0 42 39" role="img" aria-label="Schwartz">
  <path fill="#fff" d="M12 1H42L34 10H15L11 14H30L22 23H0V15Z"/>
  <path fill="#ff713d" d="M30 38H0L8 29H27L31 25H24L32 16H42V24Z"/>
 </svg>
 <span class="brand">SCHWARTZ</span>
"""


PAGE = (
    """<!doctype html>
<html lang="en"><head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Schwartz · Inspector</title>
<style>
:root { color-scheme:dark; --orange:#ff713d; --sub:#a4a8ae; --line:#2b2e33; --radius:7px; }
* { box-sizing:border-box }
body { margin:0; color:#f7f7f8; background:#101113; font:14px/1.3 system-ui,sans-serif; }
header,section,.row,.tools,footer,button,a { display:flex; align-items:center }
header { height:66px; padding:0 clamp(16px,3vw,60px); background:#17181b; border-bottom:1px solid var(--line); gap:12px }
header svg { flex:none }
.brand { font-size:15px; font-weight:790; letter-spacing:.14em }
h1 { margin:0 6px; border-left:1px solid #47494c; padding-left:19px; font-size:16px; font-weight:520;
     overflow:hidden; white-space:nowrap; text-overflow:ellipsis }
.tools { margin-left:auto; gap:9px }
button,a { flex:none; justify-content:center; padding:0; color:inherit; background:none; cursor:pointer;
           text-decoration:none; border:1px solid #383b41; border-radius:var(--radius); line-height:1 }
button:focus-visible,a:focus-visible { outline:2px solid white; outline-offset:3px }
button:hover,a:hover { color:white; background:#2b2e33; border-color:#616468 }
.tools a,.tools button { height:34px; min-width:34px; gap:8px; color:#d5d8db }
.tools a { padding:0 12px; font-size:13px; font-weight:550 }
.icon { fill:none; stroke:currentColor; stroke-width:1.75; stroke-linecap:round; stroke-linejoin:round;
        width:18px; height:18px }
main { width:min(calc(100% - 166px),calc(max(360px,100dvh - 284px) * var(--aspect,1.7778)),1610px);
       margin:0 auto }
section,footer { height:54px; justify-content:space-between; gap:13px; font-size:13px; color:var(--sub) }
.row { gap:12px; min-width:0 }
.row > b { color:#efefef; font-weight:560; text-overflow:ellipsis; white-space:nowrap; overflow:hidden }
#light,#view { text-transform:capitalize }
#view { color:var(--orange); font-weight:600 }
.divider { width:3px; height:3px; background:#65696f; border-radius:50%; flex:none }
.readout,#count { font:13px/1.2 ui-monospace,Menlo,Consolas,monospace; white-space:nowrap; color:#dde0e3 }
#count { font-size:15px; color:#95999f; letter-spacing:.03em }
#count b { color:white }
figure { margin:0; position:relative }
#hero { display:block; object-fit:contain; width:100%; aspect-ratio:var(--aspect); max-height:max(360px,100dvh - 284px);
        border-radius:var(--radius); background:#08090b; box-shadow:0 3px 20px #0002 }
.nav { position:absolute; width:42px; height:42px; top:50%; margin-top:-21px; border-radius:50%;
       background:#1c1e22; color:var(--sub) }
.nav .icon { width:23px; height:23px }
#next { right:-65px }
#prev { left:-65px }
#strip { display:flex; gap:10px; padding:5px 4px 9px; margin:0 -4px; overflow-x:auto;
         scrollbar-width:thin; scrollbar-color:#494c52 transparent; overscroll-behavior-x:contain; }
.thumb { position:relative; flex:1 0 94px; max-width:192px; height:clamp(54px,8.2dvh,96px);
         border:0; border-radius:5px; background:#090a0b }
.thumb img { border-radius:inherit; width:100%; height:100%; opacity:.64; object-fit:cover; pointer-events:none }
.thumb span { position:absolute; bottom:5px; left:6px; border-radius:3px; padding:3px 5px;
              font:11px/1 ui-monospace,monospace; background:#111318cd; color:#efefef }
.thumb:hover img,.thumb[aria-current] img { opacity:1 }
.thumb[aria-current] { outline:2px solid var(--orange); outline-offset:2px }
.thumb[aria-current]:focus-visible { outline-color:white }
.thumb[aria-current] span { color:white; background:#b13f17 }
[hidden] { display:none!important }
@media(max-width:980px) {
 main { width:calc(100% - 48px) }
 #prev { left:12px } #next { right:12px }
 .nav { width:36px; height:36px; margin-top:-18px; background:#101114b0; color:white }
 .optional { display:none }
}
@media(max-width:650px) {
 main { width:calc(100% - 28px) }
 header { height:54px; gap:6px }
 h1 { font-size:14px; padding:0 0 0 12px }
 section,footer,.readout { font-size:12px }
 footer { min-height:42px; height:auto; flex-wrap:wrap; padding:12px 0; gap:8px }
 .row { gap:7px }
 .brand,.tools a span { display:none }
 .tools a { padding:0 }
}
</style></head>
<body>
<header>
"""
    + LOGO
    + """
 <h1 id="title"></h1>
 <div class="tools">
  <a id="download" download title="Save current PNG" aria-label="Save current PNG">
   <svg class="icon" viewBox="0 0 24 24"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>
   <span>Save PNG</span>
  </a>
  <button id="full" title="Full screen" aria-label="Full screen">
   <svg class="icon" viewBox="0 0 24 24"><path d="M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"/></svg>
  </button>
 </div>
</header>
<main>
 <section aria-label="Capture settings">
  <div class="row"><b id="subject"></b><span class="divider"></span><span id="view"></span>
   <span class="divider optional"></span><span id="light" class="optional"></span>
   <span class="divider optional"></span><span id="size" class="optional"></span></div>
  <div class="row"><span id="mode"></span><span id="count" aria-live="polite"><b id="index"></b> / <span id="total"></span></span></div>
 </section>
 <figure>
  <img id="hero" alt="">
  <button class="nav" id="prev" title="Previous view (←)" aria-label="Previous view">
   <svg class="icon" viewBox="0 0 24 24"><path d="m15 6-6 6 6 6"/></svg>
  </button>
  <button class="nav" id="next" title="Next view (→)" aria-label="Next view">
   <svg class="icon" viewBox="0 0 24 24"><path d="m9 6 6 6-6 6"/></svg>
  </button>
 </figure>
 <footer>
  <div class="row">
   <svg class="icon" viewBox="0 0 24 24"><path d="M3 6h12v12H3zM15 10l6-3v10l-6-3"/></svg>
   <span class="optional">Camera</span><span class="readout" id="position"></span>
   <span class="divider"></span><span class="readout" id="fov"></span> FOV
  </div>
  <div class="row"><span class="readout" id="triangles"></span> triangles
   <span class="divider"></span><span class="readout" id="draws"></span> draws
   <span class="divider optional"></span><span class="readout optional" id="visible"></span><span class="optional">visible</span>
  </div>
 </footer>
 <nav id="strip" aria-label="Camera views"></nav>
</main>
<script>
'use strict';
const data=/*DATA*/;
const shots=data.shots, n=shots.length, $=id=>document.getElementById(id);
const label=x=>String(x).padStart(2,'0');
const text=(id,value)=>$(id).textContent=value;
document.title=data.title+' · Schwartz Inspector';
text('title',data.title);
text('subject',data.focus||'Whole scene');
text('view',data.view);
text('light',data.light+' light');
text('size',data.width+' × '+data.height);
text('mode',data.camera==='orbit'?'Orbit':'Scene camera');
text('total',label(n));
document.documentElement.style.setProperty('--aspect',data.width/data.height);
let current=0;
const buttons=shots.map(({file},i)=>{
    const b=document.createElement('button');
    b.className='thumb';
    b.setAttribute('aria-label','View '+(i+1));
    const img=new Image();
    img.alt='';
    img.src=file;
    const tag=document.createElement('span');
    tag.textContent=label(i+1);
    b.append(img,tag);
    b.onclick=()=>show(i);
    $('strip').append(b);
    return b;
});
function show(i){
    buttons[current].removeAttribute('aria-current');
    current=(i+n)%n;
    const shot=shots[current], b=buttons[current];
    b.setAttribute('aria-current','true');
    b.scrollIntoView({block:'nearest',inline:'nearest'});
    $('hero').src=$('download').href=shot.file;
    $('hero').alt=data.title+', view '+(current+1);
    text('index',label(current+1));
    text('position',shot.camera.slice(0,3).map(v=>v.toFixed(2)).join(', ')+' m');
    text('fov',shot.camera[5]+'°');
    for(const k of ['triangles','draws','visible'])text(k,shot[k].toLocaleString('en-US'));
}
$('prev').onclick=()=>show(current-1);
$('next').onclick=()=>show(current+1);
$('full').hidden=!document.fullscreenEnabled;
$('full').onclick=()=>document.fullscreenElement?document.exitFullscreen():document.documentElement.requestFullscreen();
document.onfullscreenchange=()=>{
    $('full').title=document.fullscreenElement?'Exit full screen':'Full screen';
    $('full').setAttribute('aria-label',$('full').title);
};
document.onkeydown=e=>{
    if(e.ctrlKey||e.altKey||e.metaKey)return;
    const index={ArrowLeft:current-1,ArrowRight:current+1,Home:0,End:n-1}[e.key];
    if(typeof index!=='number')return;
    e.preventDefault();
    show(index);
    if(document.activeElement.classList.contains('thumb'))buttons[current].focus();
};
$('strip').hidden=$('prev').hidden=$('next').hidden=n<2;
window.onresize=()=>buttons[current].scrollIntoView({block:'nearest',inline:'nearest'});
show(0);
</script>
</body></html>
"""
)


REPORT_STYLE = """
:root { color-scheme:dark; --orange:#ff713d; --dim:#a5a9b0; --edge:#303237; --blue:#79c8fc; }
* { box-sizing:border-box }
body { margin:0; color:#eceef1; background:#101113; font:14px/1.45 system-ui,sans-serif; }
header,.row,.summary { display:flex; align-items:center; gap:12px }
header { height:66px; padding:0 clamp(16px,3vw,60px); background:#17181b; border-bottom:1px solid var(--edge) }
header svg,.brand,header a { flex:none }
.brand { font-size:15px; font-weight:790; letter-spacing:.14em }
header span:not(.brand) { padding-left:19px; margin-left:6px; border-left:1px solid #47494c; font-size:16px;
                         overflow:hidden; white-space:nowrap; text-overflow:ellipsis }
header a { margin-left:auto; padding:7px 12px; color:#e4e6ea; text-decoration:none; font-size:13px;
           border:1px solid #383b41; border-radius:7px }
header a:hover { background:#2b2e33; border-color:#616468 }
main { width:min(1220px,92%); margin:20px auto }
h1,h2,p { margin:0 }
h1 { font-size:29px; letter-spacing:-.03em; font-weight:620 }
h2 { font-size:16px; font-weight:580 }
.row { justify-content:space-between; flex-wrap:wrap }
.row span,small,p { color:var(--dim); font-size:13px }
.summary { margin-top:19px; background:#1b1d21; padding:19px 0; border-radius:9px; gap:0 }
.summary div { flex:1; padding:0 24px; border-right:1px solid #36383d }
.summary div:last-child { border:none }
.summary strong { font-size:28px; font-weight:540; display:block; font-variant-numeric:tabular-nums; letter-spacing:-.03em }
.summary div:first-child strong,.orange { color:var(--orange) }
.summary i { font-size:15px; font-style:normal; font-weight:400; color:var(--dim) }
.pass { color:#80dcb0!important }
.fail { color:#ff9677!important }
.blue { color:var(--blue) }
article { margin:16px auto 0; border:1px solid var(--edge); border-radius:9px; padding:16px 22px;
          width:100%; overflow:auto; background:#141518 }
.split { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:20px; align-items:start }
.split td { padding-block:6px }
table { border-collapse:collapse; width:100%; margin-top:13px }
td,th { text-align:right; white-space:nowrap; padding:8px; border-top:1px solid var(--edge); font-size:13px }
td { font:13px/1.4 ui-monospace,Menlo,Consolas,monospace }
th { font-weight:460; color:var(--dim) }
td:first-child,th:first-child { text-align:left; padding-left:0 }
td:last-child,th:last-child { padding-right:0 }
td:first-child { font:14px/1.2 system-ui,sans-serif }
tr:hover td { background:#1e2024 }
.bar { height:7px; width:clamp(54px,8vw,130px); background:#292d33; border-radius:2px }
.bar div { height:100%; background:var(--orange); border-radius:2px }
.split article:last-child .bar div { background:#78bde8 }
.plot { display:block; width:100%; height:104px; margin:9px auto 5px }
p { margin-top:10px; overflow-wrap:anywhere }
.timeline { display:flex; gap:3px; margin:18px auto 8px; min-width:400px }
.timeline a { color:#d5d9de; background:#262931; text-align:center; font:14px/3 ui-monospace,monospace;
              border-radius:4px; border-bottom:3px solid #687080; min-width:32px; text-decoration:none }
.timeline a.pass { background:#192c28; border-color:#69cda2 }
.timeline a.fail { background:#39221c; border-color:#ff8259 }
.timeline a:hover,tr:target { background:#383d45 }
.assertions { white-space:normal; text-align:left; min-width:210px }
@media(max-width:850px) {
 .split { display:block }
 .summary { flex-wrap:wrap; padding:8px }
 .summary div { flex:1 1 43%; border:0; padding:8px }
 .summary strong { font-size:22px }
 .brand { display:none }
 article { padding:14px }
}
"""


def _report(directory, title, mode, result, summary, contents):
    status = "Pass" if result["passed"] else "Fail"
    if mode == "Benchmark" and not result.get("targetFps"):
        status = "Measured"
    cells = "".join(f"<div><small>{k}</small><strong>{v}</strong></div>" for k, v in summary)
    page = f"""<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(title)} · Schwartz {mode}</title><style>{REPORT_STYLE}</style></head>
<body><header>{LOGO}<span>{escape(title)}</span><a href="report.json" download>Save JSON</a></header>
<main><div class="row"><h1>{mode}</h1>
<span>{result["width"]} × {result["height"]} &nbsp; · &nbsp; {result["frames"]:,} frames &nbsp; · &nbsp;
<b class="{status.lower()}">{status}</b></span></div>
<div class="summary">{cells}</div>{contents}
<p>{escape(result.get("device", ""))}</p></main></body></html>"""
    write(directory / "index.html", page)


def _cost_table(title, subtitle, headers, rows, key, format_row):
    peak = max([row.get(key) or 0 for row in rows] + [1e-8])
    table = []
    for row in rows:
        width = 100 * (row.get(key) or 0) / peak
        bar = f'<div class="bar"><div style="width:{width:.2f}%"></div></div>'
        name = escape(row["name"])
        cells = "".join(f"<td>{value}</td>" for value in format_row(row))
        table.append(f"<tr><td>{name}</td><td>{bar}</td>{cells}</tr>")
    columns = "".join(f"<th>{header}</th>" for header in headers)
    return f"""<article><div class="row"><h2>{title}</h2><span>{subtitle}</span></div>
<table><thead><tr>{columns}</tr></thead><tbody>{"".join(table)}</tbody></table></article>"""


def _time_plot(result):
    samples = result.get("frameTimes", [])
    if not samples:
        return ""
    # Each bar represents a measured frame. Query gaps are left blank.
    highest = max(max(s.get("cpuMs") or 0, s.get("gpuMs") or 0) for s in samples)
    upper = max(highest, 0.01)
    bars = []
    for key, color, offset, width in (
        ("gpuMs", "#79c8fc", 0.59, 0.54),
        ("cpuMs", "#ff713d", 0.15, 0.26),
    ):
        path = "".join(
            f"M{i + offset:.2f} 100V{100 - s[key] * 100 / upper:.2f}"
            for i, s in enumerate(samples)
            if s.get(key) is not None
        )
        bars.append(f'<path d="{path}" stroke="{color}" stroke-width="{width}"/>')
    n = len(samples)
    return f"""<article><div class="row"><h2>Frame time</h2>
<span><b class="orange">●</b> CPU &nbsp; <b class="blue">●</b> GPU</span></div>
<svg class="plot" viewBox="0 0 {n} 100" preserveAspectRatio="none" aria-label="CPU and GPU times per frame">
<path stroke="#303237" d="M0 1H{n}M0 50H{n}M0 99H{n}"/>{"".join(bars)}</svg>
<div class="row"><small>Frame 1</small><small>Peak {highest:.2f} ms</small><small>Frame {n}</small></div></article>"""


def benchmark_page(directory: Path, result: dict, title: str):
    def timing(metric):
        ms = metrics[metric]["p95"]
        return f"{ms:.2f} <i>ms</i>" if ms is not None else "Unavailable"

    metrics = result["metrics"]
    target = result.get("targetFps")
    summary = [
        ("Throughput", f"{result['fps']:,.1f} <i>fps</i>"),
        ("CPU · p95", timing("cpu_ms")),
        ("GPU · p95", timing("gpu_ms")),
        ("Draws · mean", f"{metrics['draw_calls']['mean']:,.1f}"),
        ("Wasm memory", f"{result['resources']['wasmMemoryBytes'] / 2**20:.2f} <i>MiB</i>"),
    ]
    actors = _cost_table(
        "Opaque geometry",
        "By actor",
        ["Actor", "", "Triangles", "Instances", "Mesh KiB"],
        result["objects"],
        "triangles",
        lambda r: (f"{r['triangles']:,}", r["instances"], f"{r['meshBytes'] / 1024:,.1f}"),
    )
    timed = any(s.get("gpuMs") is not None for s in result["shaders"])
    shaders = _cost_table(
        "Shader passes",
        "By GPU time" if timed else "By geometry",
        ["Shader", "", "Triangles", "Draws", "GPU ms"],
        result["shaders"],
        "gpuMs" if timed else "triangles",
        lambda r: (
            f"{r['triangles']:,}",
            r["draws"],
            "—" if r.get("gpuMs") is None else f"{r['gpuMs']:.3f}",
        ),
    )
    note = f"Target {target:g} fps. " if target else ""
    contents = f"""<p>{note}Unpaced orbit after 8 warm-up frames. GPU timers depend on the device.</p>
{_time_plot(result)}<div class="split">{actors}{shaders}</div>
<p>Object and shader costs use a separate draw at the starting camera. Shared mesh storage appears under each actor.</p>"""
    _report(directory, title, "Benchmark", result, summary, contents)


def _value(value):
    if isinstance(value, dict):
        return " and ".join(
            ("≥ " if key == "min" else "≤ ") + _value(x) for key, x in value.items()
        )
    if isinstance(value, float):
        return f"{value:.4g}"
    return escape(json.dumps(value))


def playtest_page(directory: Path, result: dict, title: str):
    steps = result["steps"]
    failures = sum(len(step["failed"]) for step in steps)
    checks = result["assertions"]
    end = steps[-1]["state"]
    summary = [
        ("Checks passed", f"{checks - failures} <i>/ {checks}</i>"),
        ("Simulation", f"{result['frames'] / 60:.2f} <i>s</i>"),
        ("Steps", f"{len(steps):,}"),
    ]
    if "depth" in end:
        summary.extend([
            ("Boat speed", f"{end['speed']:.2f} <i>m/s</i>"),
            ("Water depth", f"{end['depth']:.2f} <i>m</i>"),
        ])
    else:
        summary.extend([
            ("Collected", f"{end['collected']} <i>/ {end['total']}</i>"),
            ("Goal", "Reached" if end["won"] else ("Open" if end["goal"] else "None")),
        ])
    track, rows = [], []
    previous = 0
    for i, step in enumerate(steps, 1):
        state = step["state"]
        frame = step["frame"]
        duration = frame - previous
        failed = {item["name"] for item in step["failed"]}
        status = "Fail" if failed else ("Pass" if step.get("expect") else "Run")
        track.append(
            f'<a href="#step-{i}" class="{status.lower()}" style="flex:{duration}" '
            f'title="Step {i} · {duration} frames · {status}">{i:02}</a>'
        )
        inputs = (
            ", ".join(
                escape(k) + ("" if v is True else " " + _value(v))
                for k, v in step.get("inputs", {}).items()
            )
            or "Idle"
        )
        values = []
        for field, expected in step.get("expect", {}).items():
            verdict = "fail" if field in failed else "pass"
            actual = _value(state[field])
            values.append(
                f'<div class="{verdict}">{escape(field)} {actual} '
                f"<small>expected {_value(expected)}</small></div>"
            )
        cells = "".join(values) or "—"
        xyz = ", ".join(f"{state[k]:.2f}" for k in ("x", "y", "z"))
        rows.append(f"""<tr id="step-{i}"><td>{i:02}</td><td>{previous + 1}–{frame}</td>
<td>{inputs}</td><td>{xyz}</td><td>{state["distance"]:.2f}</td>
<td class="assertions">{cells}</td><td class="{status.lower()}">{status}</td></tr>""")
        previous = frame
    contents = f"""<article><div class="row"><h2>Input timeline</h2><span>60 simulation frames per second</span></div>
<div class="timeline">{"".join(track)}</div><p>Select a segment to find its step. Grey segments have no assertions.</p></article>
<article><div class="row"><h2>Step results</h2><span>{failures} failed {"check" if failures == 1 else "checks"}</span></div>
<table><thead><tr><th>Step</th><th>Frames</th><th>Inputs</th><th>Position (m)</th>
<th>Distance (m)</th><th class="assertions">Assertions</th><th>Result</th></tr></thead>
<tbody>{"".join(rows)}</tbody></table></article>"""
    _report(directory, title, "Playtest", result, summary, contents)


def comparison_page(folder: Path, results: list, baseline: str, tolerance: int, limit: float):
    if not results or any(not re.fullmatch(r"angle-\d+\.png", row["file"]) for row in results):
        raise ValueError("Expected relative comparison frame names")
    data = json.dumps(results, ensure_ascii=True, allow_nan=False).replace("<", r"\u003c")
    passed = sum(row["passed"] for row in results)
    status = "Pass" if passed == len(results) else "Fail"
    body = f"""<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(baseline)} · Schwartz Visual Regression</title><style>{REPORT_STYLE}{COMPARE_STYLE}</style></head>
<body><header>{LOGO}<span>Baseline · {escape(baseline)}</span><a href="report.json" download>Save JSON</a></header>
<main><div class="row"><h1>Visual regression</h1>
<span><b class="{status.lower()}">{status}</b> &nbsp; · &nbsp; {passed} of {len(results)} views passed</span></div>
<div class="summary">
<div><small>Changed area</small><strong id="fraction"></strong></div>
<div><small>Allowed per view</small><strong>{limit:.2%}</strong></div>
<div><small>Changed pixels</small><strong id="pixels"></strong></div>
<div><small>Mean absolute error</small><strong id="mean"></strong></div>
<div><small>Peak channel change</small><strong id="peak"></strong></div>
</div>
<section class="row toolbar">
<div class="row">
<button id="prev" title="Previous view (←)" aria-label="Previous view">‹</button>
<h2 id="file" aria-live="polite"></h2>
<button id="next" title="Next view (→)" aria-label="Next view">›</button>
<span id="verdict"></span></div>
<div class="switch" aria-label="Comparison mode" role="group">
<button id="three" aria-pressed="true">Side by side</button>
<button id="two" aria-pressed="false">Wipe</button></div></section>
<div id="panels">
<a id="before" target="_blank" rel="noopener"><img alt="Approved render"><span>Approved</span></a>
<a id="after" target="_blank" rel="noopener"><img alt="Current render"><span>Current</span></a>
<a id="heat" target="_blank" rel="noopener"><img alt="Changed pixels in orange"><span>Changed pixels</span></a>
</div>
<div id="wipe" hidden>
<img alt="Current" id="right">
<img alt="Approved" id="left">
<span>Approved</span><span>Current</span>
<div id="handle"></div>
<input type="range" min="0" max="100" value="50" id="slider" aria-label="Approved image width in percent">
</div>
<p class="row"><span id="guide">Select an image to open it at full resolution.</span>
<span><b class="orange">●</b> Orange marks pixels where any RGB channel changed by more than {tolerance}.</span></p>
<nav id="angles" aria-label="Camera views"></nav>
</main><script>const rows={data};\n{COMPARE_SCRIPT}</script></body></html>"""
    write(folder / "index.html", body)


COMPARE_STYLE = """
main { width:min(1580px,93%); margin-top:23px }
button { font:inherit; border:1px solid #383b41; background:#1b1d21; border-radius:6px; cursor:pointer; color:inherit }
button:hover { background:#2b2e33; border-color:#616468 }
button:focus-visible,a:focus-visible { outline:2px solid white; outline-offset:3px }
.toolbar { margin:22px 0 16px }
.toolbar button { height:32px; min-width:32px; padding:0; font-size:21px; line-height:1 }
#file { font:15px ui-monospace,Menlo,Consolas,monospace }
#verdict { font-weight:550; margin-left:3px }
.switch { display:flex; background:#191a1d; padding:3px; border:1px solid var(--edge); border-radius:8px }
.switch button { font:13px system-ui,sans-serif; border:none; padding:0 15px; color:var(--dim); background:none; height:28px }
.switch button:hover { color:white }
.switch button[aria-pressed=true] { color:white; background:#34373d }
#panels { display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:14px }
#panels a { display:block; border:1px solid var(--edge); border-radius:8px; overflow:hidden; background:#191a1d;
            color:#e7e9ef; text-decoration:none }
#panels a:hover { border-color:#888; color:white }
#panels img { display:block; width:100%; max-height:47vh; object-fit:contain; background:#090a0d }
#panels span { display:block; padding:10px 14px; font-size:13px; font-weight:540 }
#panels span:after { float:right; content:'↗'; color:var(--dim) }
#heat span:before { content:''; margin-right:8px; display:inline-block; width:8px; height:8px;
                    border-radius:2px; background:#ff5c2a }
#angles { display:flex; overflow:auto; gap:12px; margin:22px -4px 0; padding:5px 4px 10px;
          scrollbar-width:thin; scrollbar-color:#494c52 transparent }
#angles button { border:0; padding:0; flex:1 0 113px; max-width:192px; position:relative; border-radius:5px;
                 overflow:hidden; background:#15171a }
#angles img { display:block; width:100%; height:clamp(54px,9vh,94px); object-fit:cover; opacity:.72 }
#angles button:hover img,#angles button[aria-current] img { opacity:1 }
#angles button[aria-current] { outline:2px solid var(--orange); outline-offset:2px }
#angles button[aria-current]:focus-visible { outline-color:white }
#angles span { display:flex; justify-content:space-between; padding:7px 9px; font:12px ui-monospace,monospace;
               color:#aaaeb5; background:#1e2025 }
#angles b { font-weight:500 }
#wipe { position:relative; width:fit-content; margin:0 auto; border-radius:8px; overflow:hidden; --split:50% }
#wipe img { display:block; max-width:100%; max-height:52vh }
#left { position:absolute; inset:0; clip-path:inset(0 calc(100% - var(--split)) 0 0) }
#wipe span { position:absolute; top:12px; left:12px; background:#0f1013de; padding:5px 10px; border-radius:4px;
             font-size:13px }
#wipe span+span { left:auto; right:12px }
#handle { position:absolute; background:white; width:2px; inset:0 auto 0 var(--split); box-shadow:0 0 4px #0005 }
#handle:before { content:'↔'; display:grid; place-items:center; position:absolute; top:50%; transform:translate(-50%,-50%);
                 width:35px; height:35px; font-size:19px; font-weight:600; background:white; border-radius:50%; color:#202228 }
#slider { position:absolute; inset:0; width:100%; height:100%; opacity:0; margin:0; cursor:ew-resize; touch-action:pan-y }
#wipe:focus-within { outline:2px solid var(--orange); outline-offset:2px }
[hidden] { display:none!important }
@media(min-width:1000px) {
 main:has(#wipe:not([hidden])) { margin-block:12px }
 main:has(#wipe:not([hidden])) .summary { margin-top:10px; padding:9px 0 }
 main:has(#wipe:not([hidden])) .summary strong { font-size:19px }
 main:has(#wipe:not([hidden])) .toolbar { margin:12px 0 }
 main:has(#wipe:not([hidden])) #angles { margin-top:8px }
 #wipe img { max-height:max(300px,100dvh - 442px) }
}
@media(max-width:740px) { #panels { grid-template-columns:1fr } #angles { margin-top:13px } }
"""


COMPARE_SCRIPT = """
'use strict';
const $=id=>document.getElementById(id);
const text=(id,value)=>$(id).textContent=value;
const status=r=>r.passed?'pass':'fail';
const percent=(r,precision=2)=>{
    const value=100*r.fraction;
    return value>0&&value<10**-precision?'<'+(10**-precision).toFixed(precision)+'%':value.toFixed(precision)+'%';
};
let current=0;
const buttons=rows.map((r,i)=>{
    const button=document.createElement('button');
    const img=new Image();
    img.alt='';
    img.src=r.file;
    const label=document.createElement('span');
    const value=document.createElement('b');
    value.className=status(r);
    value.textContent=percent(r);
    label.append(String(i+1).padStart(2,'0'),value);
    button.append(img,label);
    button.setAttribute('aria-label',r.file+' '+status(r)+' '+percent(r)+' changed');
    button.onclick=()=>show(i);
    $('angles').append(button);
    return button;
});
function show(i){
    buttons[current].removeAttribute('aria-current');
    current=(i+rows.length)%rows.length;
    const r=rows[current];
    buttons[current].setAttribute('aria-current','true');
    const strip=$('angles'),button=buttons[current];
    const rect=button.getBoundingClientRect(),area=strip.getBoundingClientRect();
    if(rect.x<area.x||rect.right>area.right)strip.scrollLeft+=rect.x-area.x-4;
    text('file',r.file);
    text('verdict',r.passed?'Pass':'Fail');
    $('verdict').className=status(r);
    text('fraction',percent(r,3));
    text('pixels',r.changed_pixels.toLocaleString('en-US'));
    text('mean',r.mean_absolute_error.toFixed(3));
    text('peak',r.max_delta+' / 255');
    for(const [id,prefix] of [['before','before-'],['after',''],['heat','diff-']]){
        const a=$(id);
        a.href=prefix+r.file;
        a.querySelector('img').src=a.href;
    }
    $('left').src=$('before').href;
    $('right').src=$('after').href;
}
function toggle(wipe){
    $('panels').hidden=wipe;
    $('wipe').hidden=!wipe;
    $('two').setAttribute('aria-pressed',String(wipe));
    $('three').setAttribute('aria-pressed',String(!wipe));
    text('guide',wipe?'Drag the divider between the approved and current images.':'Select an image to open it at full resolution.');
}
$('two').onclick=()=>toggle(true);
$('three').onclick=()=>toggle(false);
$('slider').oninput=e=>$('wipe').style.setProperty('--split',e.target.value+'%');
$('next').onclick=()=>show(current+1);
$('prev').onclick=()=>show(current-1);
$('prev').hidden=$('next').hidden=$('angles').hidden=rows.length===1;
document.onkeydown=e=>{
    if(e.ctrlKey||e.altKey||e.metaKey||e.target===$('slider'))return;
    if(e.key!=='ArrowLeft'&&e.key!=='ArrowRight')return;
    e.preventDefault();
    show(current+(e.key==='ArrowRight'?1:-1));
    if($('angles').contains(document.activeElement))buttons[current].focus();
};
show(0);
"""
