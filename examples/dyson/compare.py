"""Build an offline wipe from two sets of Dyson Sphere PNGs made by stills.mjs.

    python3 examples/dyson/compare.py previous current current/Compare.html

Place the resulting HTML beside Dyson Sphere.mp4 for the Watch film link.
Requires FFmpeg with libwebp. The input captures stay untouched.
"""

import argparse
import base64
import json
import subprocess
from pathlib import Path

SHOTS = [
    ("Frame", "Receiver", "05.48"),
    ("Dawn", "Moon", "00.40"),
    ("Departure", "Flyby", "16.12"),
    ("Plasma", "Flare", "22.43"),
    ("Array", "Array", "30.52"),
]


def capture(path):
    frame = subprocess.check_output(
        [
            "ffmpeg",
            "-nostdin",
            "-v",
            "error",
            "-i",
            str(path),
            "-vf",
            "scale=1792:840:flags=lanczos",
            "-frames:v",
            "1",
            "-c:v",
            "libwebp",
            "-q:v",
            "91",
            "-f",
            "webp",
            "-",
        ]
    )
    return "data:image/webp;base64," + base64.b64encode(frame).decode("ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path, help="Original Schwartz stills folder")
    parser.add_argument("after", type=Path, help="New Schwartz stills folder")
    parser.add_argument("output", type=Path, help="Comparison HTML file")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".html":
        parser.error("Choose an .html output file")
    folders = args.before, args.after
    views = SHOTS.copy()
    # The first capture tool used slightly later instants for these shots.
    # Always choose a time that both exports contain.
    for index, fallback in ((1, ("Eclipse", "Orbit", "02.15")), (2, ("Tenders", "Flyby", "16.56"))):
        if not all((folder / (views[index][0] + ".png")).is_file() for folder in folders):
            views[index] = fallback
    if all((folder / "Pullback.png").is_file() for folder in folders):
        views.insert(4, ("Pullback", "Pullback", "28.30"))
    for stem, _, _ in views:
        for folder in folders:
            path = folder / (stem + ".png")
            if not path.is_file():
                parser.error(f"Missing still {path}")
    shots = [
        [label, stamp, *(capture(folder / (stem + ".png")) for folder in folders)]
        for stem, label, stamp in views
    ]
    args.output.parent.mkdir(exist_ok=True, parents=True)
    motion = ""
    if (args.output.parent / "Motion.mp4").is_file():
        motion = '<a href="Motion.mp4">Compare motion at ½ speed ↗</a>'
    page = PAGE.replace("%MOTION%", motion).replace("%SHOTS%", json.dumps(shots))
    args.output.write_text(page, encoding="utf-8")


PAGE = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Dyson Sphere · Compare the Schwartz renders</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#090c12;color:white;font:16px/1.45 system-ui;min-height:100svh;display:grid;place-items:center}
main{width:min(94vw,168vh,1900px);padding:24px 0}
header,footer,nav{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
header{margin-bottom:20px;justify-content:space-between}
h1{font-size:clamp(23px,3vw,42px);letter-spacing:-.05em;line-height:1;margin:7px 0 0}
small,output{font:600 11px/1.2 monospace;letter-spacing:.13em;text-transform:uppercase;color:#ff925e}
a,button{color:#d8dde5;background:#181e27;cursor:pointer;padding:9px 16px;font:600 14px system-ui;border:none;border-radius:6px;text-decoration:none}
button[aria-pressed=true]{background:#ff854a;color:#130c09}
button:hover,a:hover{box-shadow:0 0 0 1px #ff9158}
figure{margin:0;position:relative;overflow:hidden;aspect-ratio:32/15;background:#000;isolation:isolate;border-radius:9px}
figure:focus-within{outline:2px solid #ffc399}
img,figure input{position:absolute;inset:0;width:100%;height:100%;margin:0}
#old{clip-path:inset(0 calc(100% - var(--x)) 0 0)}
i{position:absolute;top:0;bottom:0;left:var(--x);width:2px;background:#fff;box-shadow:0 1px 5px #0008}
i:after{content:"‹  ›";font:800 21px system-ui;position:absolute;top:50%;left:50%;transform:translate(-50%,-50%);white-space:pre;display:grid;place-items:center;background:white;color:#101319;width:40px;height:40px;border-radius:50%;box-shadow:0 2px 6px #0007}
figure input{opacity:0;z-index:3;cursor:ew-resize;touch-action:pan-y}
b{position:absolute;left:12px;top:12px;background:#0d1017ed;font:700 11px/1.35 monospace;letter-spacing:.08em;text-transform:uppercase;padding:7px 10px;border-radius:4px}
b span{color:#ffac82;margin-right:6px}
#after{left:auto;right:12px}
footer{justify-content:space-between;margin-top:18px;color:#aab4c3;font-size:13px}
nav{gap:6px}
output{color:#bfc7d1;margin-right:10px}
@media(max-width:720px){
    button,a{font-size:12px;padding:10px 8px}
    nav{gap:4px}
    b{font-size:10px;padding:5px;left:6px;top:6px}
    b span{display:block;margin:0}
    #after{right:6px;text-align:right}
    i:after{width:30px;height:30px;font-size:16px}
    small{letter-spacing:.07em;font-size:10px}
}
</style>
<main>
<header>
    <div><small>Schwartz &nbsp; / &nbsp; In-engine captures</small><h1>Dyson Sphere</h1></div>
    <nav>%MOTION%<a href="Dyson Sphere.mp4">Watch film ↗</a></nav>
</header>
<figure style="--x:39%">
    <img id="new" alt="Schwartz · Dyson Sphere · New lighting">
    <img id="old" alt="Schwartz · Dyson Sphere · Previous cut">
    <i aria-hidden="true"></i>
    <b id="before"><span>Schwartz</span> Previous cut</b>
    <b id="after"><span>Schwartz</span> New lighting</b>
    <input aria-label="Amount of previous render shown" type="range" min="0" max="100" value="39">
</figure>
<footer>
    <nav id="views" aria-label="Choose a view"></nav>
    <div><output></output>Drag the divider to compare</div>
</footer>
</main>
<script>
const shots=%SHOTS%;
const q=s=>document.querySelector(s), slider=q("input");
slider.oninput=()=>{
    q("figure").style.setProperty("--x",slider.value+"%");
    q("#before").hidden=slider.value==="0";
    q("#after").hidden=slider.value==="100";
};
for(const [name,time,a,b] of shots){
    const btn=document.createElement("button");
    btn.textContent=name;
    btn.onclick=()=>{
        for(const item of q("#views").children)item.setAttribute("aria-pressed",String(btn===item));
        q("#old").alt="Schwartz · Dyson Sphere · "+name+" · Previous cut";
        q("#new").alt="Schwartz · Dyson Sphere · "+name+" · New lighting";
        q("#old").src=a;
        q("#new").src=b;
        q("output").value="00:"+time;
    };
    q("#views").append(btn);
}
q("button").click();
</script>
</html>
"""


if __name__ == "__main__":
    main()
