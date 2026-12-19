"""Bundle the cinematic and a local SDK into a single offline file."""
import argparse
from pathlib import Path
import re

base = Path(__file__).resolve().parent
cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument("sdk", type=Path)
cli.add_argument("output", type=Path)
args = cli.parse_args()
files = (args.sdk, base / "../lab/drive.js", base / "sound.js", base / "spray.js", base / "film.js")
if args.output.resolve() in {file.resolve() for file in files}:
    cli.error("Choose an output path distinct from the sources")
code = "\n".join(f.read_text(encoding="utf-8") for f in files)
code = re.sub("</script", lambda _: "<\\/script", code, flags=re.I)
page = (base / "film.html").read_text(encoding="utf-8").replace("%FILM%", code)
args.output.parent.mkdir(exist_ok=True, parents=True)
args.output.write_text(page, encoding="utf-8")
print(args.output, f"{args.output.stat().st_size:,} bytes")
