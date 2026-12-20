"""Turn a Schwartz game SDK into a self-contained graphics study."""
import argparse
import base64
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
WEB = HERE.parents[1] / "web"
STUDIES = {
    "geometry": ("01", "Windward", "Virtual geometry"),
    "radiance": ("02", "Afterglow", "Global illumination"),
    "shadow": ("03", "Sundial", "Virtual shadows"),
    "temporal": ("04", "Slipstream", "Temporal reconstruction"),
    "night": ("04B", "Nightshift", "Neon circuit"),
    "partition": ("05", "Meridian", "World streaming"),
}


def pack(study, sdk, out):
    idx, title, caption = STUDIES[study]
    text = (HERE / "shell.html").read_text()
    style = (HERE / "lab.css").read_text()
    if study == "shadow":
        style += "\n" + (HERE / "shadow.css").read_text()
    for name in ("inter", "plex"):
        data = (WEB / (name + ".woff2")).read_bytes()
        style = style.replace("@" + name, base64.b64encode(data).decode())
        style += "\n/*\n" + (WEB / (name + "-license.txt")).read_text() + "\n*/"
    parts = {
        "STYLE": style,
        "CAPTION": caption,
        "TITLE": title,
        "INDEX": idx,
        "HOST": (HERE / "host.js").read_text(),
        "STUDY": (HERE / (study + ".js")).read_text(),
        "MODULE": sdk.read_text(),
    }
    if study in ("night", "temporal"):
        parts["STUDY"] = (HERE / "drive.js").read_text() + "\n" + parts["STUDY"]
    for key in ("MODULE", "STUDY", "HOST"):
        # Protect the raw text boundary even when the SDK contains a string
        # supplied in a game's title or description.
        parts[key] = re.sub("</script", lambda _: "<\\/script", parts[key], flags=re.I)
    text = re.sub(r"%([A-Z]+)%", lambda match: parts[match[1]], text)
    if sdk.resolve() == out.resolve():
        raise ValueError("Choose a different path for the output.")
    out.parent.mkdir(exist_ok=True, parents=True)
    out.write_text(text)
    print(f"{title}  {out}  {out.stat().st_size:,} bytes")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("study", choices=STUDIES)
    cli.add_argument("sdk", type=Path)
    cli.add_argument("out", type=Path)
    args = cli.parse_args()
    pack(args.study, args.sdk, args.out)
