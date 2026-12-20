"""Offline Unreal scene conversion report. Assets and links stay local."""

from html import escape
import json
from pathlib import Path

from .gallery import LOGO, REPORT_STYLE
from .project import write


def report_page(directory: Path, report: dict):
    """Write the HTML beside the JSON report and an optional engine capture."""
    stats = report["stats"]
    classes = sorted(report["unsupported"].items(), key=lambda pair: (-pair[1], pair[0]))
    warnings = report["warnings"]
    counts = [
        ("actors", "Actors"),
        ("meshes", "Meshes"),
        ("triangles", "Triangles"),
        ("materials", "Materials"),
        ("lights", "Lights"),
        ("cameras", "Cameras"),
        ("spawns", "Spawns"),
        ("skipped", "Skipped"),
    ]
    if "dynamic_bodies" in stats:
        counts.extend([
            ("dynamic_bodies", "Dynamic bodies"),
            ("fixed_bodies", "Fixed bodies"),
            ("joints", "Joints"),
            ("approximate_colliders", "Bounds proxies"),
        ])
    for metric in (("vehicles", "Vehicles"), ("radial_fields", "Radial fields"),
                   ("cloth_panels", "Cloth panels"), ("cloth_particles", "Cloth particles"),
                   ("ragdolls", "Ragdolls"), ("angular_limits", "Angular limits"),
                   ("channel_filters", "Channel filters"), ("excluded_pairs", "Excluded pairs"),
                   ("trigger_volumes", "Triggers"), ("capsules", "Capsules"),
                   ("heightfields", "Collision grids"), ("motors", "Velocity motors")):
        if stats.get(metric[0]):
            counts.append(metric)
    if "waves" in stats:
        counts.extend([
            ("waves", "Wave trains"),
            ("weather_presets", "Weather presets"),
            ("buoyancy_points", "Buoyancy points"),
        ])
    metrics = "".join(
        f"<div><dt>{label}</dt><dd>{stats.get(key, 0):,}</dd></div>" for key, label in counts
    )
    scope = (
        "Schwartz uses the wave, weather and hull data to simulate this crossing. "
        "Check water height, steering and the wake. Unreal scripts, UI and Niagara do not run."
        if "waves" in stats else
        "Blueprint logic, C++, Niagara effects, UI and skeletal animation require separate porting."
    )
    project = escape(report["project"])
    level = escape(report["level"])
    engine = escape(report.get("engine") or "Unreal Engine")
    status = "Partial conversion" if stats.get("skipped") or classes else "Static scene"
    if "dynamic_bodies" in stats or stats.get("cloth_panels"):
        status = "Schwartz physics" + (" · partial" if stats.get("skipped") or classes else "")
    if "waves" in stats:
        status = "OceanResearch · Schwartz simulation"
    if not stats.get("actors"):
        status = "No actors imported"
    launch = (
        '<a class="open" href="../dist/index.html">Open build ↗</a>' if report.get("built") else ""
    )
    preview = directory / "preview.png"
    photo = ""
    if report.get("preview") and preview.is_file() and not preview.is_symlink():
        photo = """<a class="preview" href="preview.png" target="_blank" rel="noopener">
<img src="preview.png" alt="Converted scene rendered by Schwartz"><span>Schwartz preview &nbsp; ↗</span></a>"""

    physics = report.get("physics")
    after = directory / "simulation.png"
    if photo and physics and after.is_file() and not after.is_symlink():
        elapsed = float(physics["elapsed"])
        photo = f"""<div class="comparison">{photo}
<a class="preview" href="simulation.png" target="_blank" rel="noopener">
<img src="simulation.png" alt="Schwartz physics simulation after {elapsed:.2f} seconds">
<span>After {elapsed:.2f} s &nbsp; ↗</span></a>
<p>Moving bodies {len(physics["moved"])} · Broken joints {len(physics["broken"])} ·
Peak sampled contacts {int(physics["peakContacts"])}</p></div>"""
    # Use arrays for class counts to preserve names such as "__proto__". Escape
    # every '<' in the embedded data and create DOM text nodes in the viewer.
    data = dict(actors=report["actors"], classes=classes, warnings=warnings)
    embedded = json.dumps(data, ensure_ascii=True, allow_nan=False, separators=(",", ":")).replace(
        "<", r"\u003c"
    )
    markup = f"""<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{project} · Schwartz conversion report</title><style>{REPORT_STYLE}{STYLE}</style></head>
<body><header>{LOGO}<span>{project}</span><a href="report.json" download>Save JSON</a>{launch}</header>
<main>
<div class="row heading"><h1>Unreal level conversion</h1><b>{status}</b></div>
<p class="source">{engine} &nbsp; · &nbsp; {level}</p>
<section class="overview{" has-image" if photo else ""}" aria-label="Conversion summary">
{photo}
<div class="details">
<dl>{metrics}</dl>
<section class="notes">
<h2>What to review</h2>
<p>Supported GLB textures and PBR values carry over. Missing or unsupported material graphs can leave plain surfaces. Check lighting and collision in the converted scene. Both are approximate.</p>
<p>{scope}</p>
{"<p>Press Play to drive. Use W/S for throttle and reverse, A/D to steer, Space to brake and R to reset.</p>" if stats.get("vehicles") else ""}
{"<p>Press B during play to trigger the first radial impulse.</p>" if any(field.get("impulse") for field in report.get("chaos", {}).get("fields", [])) else ""}
{"<p>Press Play to simulate. Compare imported bodies and joint settings in the JSON report. Bounds proxies can block openings.</p>" if "dynamic_bodies" in stats else ""}
</section>
</div>
</section>
<section class="browser" aria-label="Conversion details">
<div class="row tools">
<nav aria-label="Report sections">
<button data-key="actors" aria-pressed="true">Actors <b>{len(report["actors"]):,}</b></button>
<button data-key="classes" aria-pressed="false">Skipped classes <b>{len(classes):,}</b></button>
<button data-key="warnings" aria-pressed="false">Warnings <b>{len(warnings):,}</b></button>
</nav>
<div class="filters">
<select id="kind" aria-label="Filter by actor class"><option value="">All classes</option></select>
<input type="search" id="search" aria-label="Search current section" placeholder="Search actors or assets">
</div>
</div>
<div class="list">
<table aria-label="Conversion details"><thead></thead><tbody></tbody></table>
<p id="empty" hidden></p>
</div>
<footer class="row">
<small id="range" aria-live="polite"></small>
<div><button id="prev">Previous</button><button id="next">Next</button></div>
</footer>
</section>
</main>
<script type="application/json" id="data">{embedded}</script><script>{SCRIPT}</script>
</body></html>"""
    write(directory / "index.html", markup)


STYLE = """
header a.open { margin-left:0; color:white; background:#a43713; border-color:#c84a1d }
header a.open:hover { background:#bd471e }
main { width:min(1270px,93%); margin-top:26px }
.heading b { font-size:14px; font-weight:550; color:#ff9677 }
.source { margin:2px 0 20px; font-size:14px }
.overview.has-image { display:grid; grid-template-columns:1.04fr 1fr; gap:23px; align-items:start }
.preview { display:block; position:relative; border-radius:9px; overflow:hidden; background:#080909 }
.preview img { display:block; width:100%; aspect-ratio:16/9; object-fit:contain }
.preview span { position:absolute; bottom:14px; left:14px; padding:6px 10px; font-size:12px;
                background:#0a0c10d1; color:white; border-radius:5px }
.preview:hover span { background:black }
.comparison { display:grid; gap:8px }
.comparison p { margin:2px 0; color:var(--dim); font-size:13px }
dl { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); margin:0; border-radius:9px;
     background:#1b1d21; padding:16px 0; row-gap:20px }
dl div { padding:0 18px; border-right:1px solid #36383d; overflow-wrap:anywhere }
dl div:nth-child(4n) { border:0 }
dt { color:var(--dim); font-size:13px }
dd { margin:0; font-size:clamp(18px,1.6vw,24px); font-weight:550; font-variant-numeric:tabular-nums; letter-spacing:-.03em }
dl div:first-child dd { color:var(--orange) }
.notes { margin-top:18px }
.notes p { margin-top:7px; color:#b9bdc3; line-height:1.58 }
.browser { margin-top:27px }
.tools { margin-bottom:13px }
nav,.filters,footer div { display:flex; gap:8px; align-items:center; flex-wrap:wrap }
nav { gap:22px }
button,select,input { font:13px system-ui,sans-serif; padding:8px 11px; color:#eee; border-radius:6px;
                      border:1px solid #383b41; background:#191b1e; min-width:0; max-width:100% }
button,select { cursor:pointer }
button:disabled { opacity:.45; cursor:default }
button:hover:not(:disabled),select:hover { background:#272a2e; border-color:#63666b }
button:focus-visible,select:focus-visible,input:focus-visible,a:focus-visible { outline:2px solid var(--orange); outline-offset:3px }
nav button { padding:9px 0; border:0; border-bottom:2px solid transparent; border-radius:0;
             background:none; color:var(--dim); font-size:14px; font-weight:550 }
nav button b { color:#b2b7c0; font-size:12px; margin-left:4px; background:#272a2e; padding:2px 6px;
               font-variant-numeric:tabular-nums; border-radius:5px }
nav button[aria-pressed=true],nav button[aria-pressed=true]:hover { color:white; border-color:var(--orange) }
nav button[aria-pressed=true] b { color:#ffa37f; background:#3e241d }
nav button:hover:not(:disabled) { background:none; color:white }
#search { width:240px }
#kind { max-width:min(100%,240px) }
.list { border:1px solid var(--edge); border-radius:9px; overflow:auto; background:#141518 }
table { margin:0 }
th,td { text-align:left; white-space:normal; overflow-wrap:anywhere; vertical-align:top }
th { background:#1b1d21; border-top:0; white-space:nowrap; padding-block:11px }
td { font:13px/1.5 system-ui,sans-serif; color:#c1c6cd; padding-block:11px }
th:first-child,td:first-child { padding-left:17px }
th:last-child,td:last-child { padding-right:17px }
th:nth-child(2):not(:last-child),td:nth-child(2):not(:last-child) { width:24% }
td:first-child { color:#eff1f4; font-weight:500; line-height:1.4 }
td small { display:block; font-size:12px; margin-top:2px }
td:last-child:not(:only-child),th:last-child:not(:only-child) { text-align:right; white-space:nowrap }
td:last-child:not(:only-child) { font:13px/1.5 ui-monospace,Menlo,Consolas,monospace }
#empty { padding:20px; text-align:center; margin:0 }
footer { margin:14px 0 35px }
[hidden] { display:none!important }
@media(max-width:1060px) {
 .overview.has-image { grid-template-columns:1fr }
 .preview { max-width:700px }
 dl div { padding:0 12px }
 .filters { width:100% }
 #search { flex:1 }
 table:has(th:nth-child(4)) { min-width:760px }
}
@media(max-width:650px) {
 header { padding:0 12px; gap:7px }
 header span:not(.brand) { padding-left:9px; margin-left:0; font-size:14px }
 header a { padding:7px; font-size:12px }
 h1 { font-size:23px }
 .heading { gap:4px }
 .source { margin-top:10px }
 nav { gap:13px }
 nav button { font-size:13px }
 dl { grid-template-columns:repeat(2,minmax(0,1fr)); row-gap:10px }
 dl div:nth-child(even) { border:0 }
 #kind { max-width:42% }
}
"""


SCRIPT = """
'use strict';
const data=JSON.parse(document.getElementById('data').textContent);
const query=document.querySelector.bind(document);
const head=query('thead'),body=query('tbody'),search=query('#search'),kind=query('#kind');
const tabs=document.querySelectorAll('nav button');
const pageSize=20;
const formats={
  actors:{titles:['Actor','Unreal class','Schwartz asset','X, Y, Z (m)'],prompt:'Search actors or assets',
          empty:'No imported actors.',row:a=>[a.label||a.name,a.cls,a.asset,
              a.at?.map(x=>Number(x).toFixed(2)).join(', ')]},
  classes:{titles:['Skipped Unreal class','Count'],prompt:'Search skipped classes',
           empty:'No skipped classes reported.',row:c=>c},
  warnings:{titles:['Conversion warning'],prompt:'Search warnings',
            empty:'No conversion warnings reported.',row:w=>[w]}
};
if(data.actors.some(a=>a.physics)){
    const row=formats.actors.row;
    formats.actors.titles.push('Physics');
    formats.actors.row=a=>{
        const p=a.physics;
        const motion=p?.mass?p.mass+' kg':'fixed';
        return [...row(a),p?motion+' · '+p.shape+(p.approximation?' (approx.)':''):'—'];
    };
}
let section='actors', page=0, matched=[];
const text=(tag,value)=>{
    const node=document.createElement(tag);
    node.textContent=value??'—';
    return node;
};
const types=new Set(data.actors.map(x=>x.cls).filter(Boolean));
for(const cls of Array.from(types).sort())kind.add(new Option(cls,cls));

function render(){
    const first=page*pageSize, end=Math.min(matched.length,first+pageSize);
    const format=formats[section];
    body.replaceChildren();
    for(const entry of matched.slice(first,end)){
        const tr=document.createElement('tr');
        for(const value of format.row(entry))tr.append(text('td',value));
        if(section==='actors' && entry.label && entry.name && entry.name!==entry.label)
            tr.firstChild.append(text('small',entry.name));
        body.append(tr);
    }
    query('#empty').hidden=matched.length>0;
    query('#empty').textContent=data[section].length?'No matches. Try another search.':format.empty;
    query('#range').textContent=matched.length?(first+1)+'–'+end+' of '+matched.length.toLocaleString('en-US'):'0 matches';
    query('#prev').disabled=page===0;
    query('#next').disabled=end===matched.length;
}
function filter(){
    page=0;
    const phrase=search.value.toLowerCase().trim();
    matched=data[section].filter(entry=>{
        if(section==='actors'&&kind.value&&entry.cls!==kind.value)return false;
        if(!phrase)return true;
        const fields=section==='actors'?[entry.name,entry.label,entry.asset,entry.cls]:[entry];
        return fields.join(' ').toLowerCase().includes(phrase);
    });
    render();
}
function select(key){
    section=key;
    for(const tab of tabs)tab.setAttribute('aria-pressed',String(tab.dataset.key===section));
    const format=formats[section],row=document.createElement('tr');
    for(const title of format.titles)row.append(text('th',title));
    head.replaceChildren(row);
    kind.hidden=section!=='actors';
    kind.value=search.value='';
    search.placeholder=format.prompt;
    filter();
}
function advance(delta){
    page+=delta;
    render();
    if(query('.tools').getBoundingClientRect().top<0)query('.tools').scrollIntoView();
}
for(const tab of tabs)tab.onclick=()=>select(tab.dataset.key);
search.oninput=kind.onchange=filter;
query('#prev').onclick=()=>advance(-1);
query('#next').onclick=()=>advance(1);
select('actors');
"""
