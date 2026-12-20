"""Assemble the gallery next to offline HTML files or prebuilt host.py bundles.

Requires FFmpeg for the WebP previews and the web video encodes. The Pages
directory only needs the generated files. All media comes from the engine
captures supplied by the builder.
"""
from pathlib import Path
from hashlib import sha256
import argparse
from base64 import b64encode
import json
import shutil
import subprocess

HERE=Path(__file__).resolve().parent
SCENES=[
    ("lower-sector","Lower Sector","Night Freight","Freight"),
    ("namaqualand","Namaqualand","First Light","Wildflowers"),
    ("smugglers-cove","Smugglers Cove","Harbor Approach","Corsair"),
]
EXTRAS=[
    ("neon-run","Neon Run","Night drive film","Neon Run"),
    ("nightshift","Nightshift","Drive the circuit","Nightshift-Street"),
    ("meridian","Meridian","Stream a city","Meridian"),
    ("highline","Highline","Rooftop platformer","Highline"),
    ("slipstream","Slipstream","Temporal upscaling","Slipstream"),
    ("afterglow","Afterglow","Indirect lighting","Afterglow"),
    ("sundial","Sundial","Shadow detail","Sundial"),
    ("windward","Windward","Virtual geometry","Windward")
]


def changed(src,dest):
    return not dest.is_file() or src.stat().st_mtime>dest.stat().st_mtime


def version(path):
    return sha256(path.read_bytes()).hexdigest()[:12]


def render(src,dest,*options):
    if not changed(src,dest):
        return
    dest.parent.mkdir(parents=True,exist_ok=True)
    subprocess.run(["ffmpeg","-v","error","-nostdin","-y","-threads","3","-i",src,
                    "-filter_threads","2",*options,dest],check=True)


def thumbnail(source,destination,width,q):
    render(source,destination,"-vf",f"scale={width}:-2:flags=lanczos","-frames:v","1",
           "-c:v","libwebp","-compression_level","5","-q:v",str(q))


def comparisons(captures,dest,media):
    """Include only matched captures. A clean rebuild may have no historical images."""
    for step in json.loads((HERE/"upgrades.json").read_text()):
        views=[]
        for view in step["views"]:
            urls={}
            for side in ("before","after"):
                name=f'{step["id"]}-{view["key"]}-{side}'
                source=captures/"Upgrades"/(name+".png")
                output=dest/"media"/("upgrade-"+name+".webp")
                if media and source.is_file():
                    thumbnail(source,output,1920,98)
                if output.is_file():
                    urls[side]=output.relative_to(dest).as_posix()
            if len(urls)==2:
                # Top and bottom halves of a single video always represent
                # the same instant, even if a browser drops a decoded frame.
                name=f'{step["id"]}-{view["key"]}.mp4'
                source=captures/"Upgrades"/name
                output=source if captures==dest else dest/"films"/("upgrade-"+name)
                if media and source!=output and source.is_file() and changed(source,output):
                    output.parent.mkdir(parents=True,exist_ok=True)
                    shutil.copy2(source,output)
                if output.is_file():
                    urls["motion"]=output.relative_to(dest).as_posix()
                views.append({**view,**urls})
        if views:
            yield {**step,"views":views}


def assemble(captures,dest,media=True,films=True,extras=True):
    offline=dest==captures
    dest.mkdir(parents=True,exist_ok=True)
    shutil.copytree(HERE/"gallery",dest,dirs_exist_ok=True)
    if offline:
        # file:// pages can have opaque origins. Embed the two licensed local
        # fonts so opening the offline copy needs no CORS exceptions.
        css=dest/"gallery.css"
        sheet=css.read_text()
        for font in (dest/"fonts").glob("*.woff2"):
            uri="data:font/woff2;base64,"+b64encode(font.read_bytes()).decode()
            sheet=sheet.replace(f"url(fonts/{font.name})",f"url({uri})")
        css.write_text(sheet)
        index=dest/"index.html"
        index.write_text("".join(line for line in index.read_text().splitlines(True)
                                 if 'as="font"' not in line))
    else:
        (dest/".nojekyll").touch()
    catalog={"offline":offline,"sizes":{},"extras":[],"films":[],"builds":{}}
    gallery=dest/"media"
    for slug,name,hero,card in SCENES:
        folder=captures/name
        if media:
            thumbnail(folder/(hero+".png"),gallery/(slug+"-hero.webp"),2180,91)
            thumbnail(folder/(card+".png"),gallery/(slug+"-thumb.webp"),850,86)
        if offline:
            catalog["sizes"][slug]={mode:(folder/(name+affix+".html")).stat().st_size
                                     for mode,affix in [("compact"," Compact"),("full","")]}
        else:
            catalog["sizes"][slug]=json.loads((dest/"scenes"/slug/"sizes.json").read_text())
            catalog["builds"][slug]=version(dest/"scenes"/slug/"index.html")
            if films:
                render(folder/(name+".mp4"),dest/"films"/(slug+".mp4"),
                       "-vf","scale=1920:900:flags=lanczos","-c:v","libx264","-preset","medium",
                       "-threads","4","-crf","19","-profile:v","high","-maxrate","5400k",
                       "-bufsize","8100k","-g","60","-c:a","aac","-b:a","144k","-movflags","+faststart")
        film=folder/(name+".mp4") if offline else dest/"films"/(slug+".mp4")
        if film.is_file():
            catalog["films"].append(slug)
    if media:
        render(captures/"Lower Sector/Night Freight.png",gallery/"share.jpg",
               "-vf","scale=1280:-2:flags=lanczos","-frames:v","1","-q:v","2")
        for angle,label in [("street","Street"),("bridge","Bridge")]:
            for light,title in [("day","Schwartz"),("rain","Rain"),("unreal","Unreal")]:
                thumbnail(captures/"Compare"/(title+" "+label+".png"),
                          gallery/(angle+"-"+light+".webp"),1920,96)
    if extras:
        for slug,name,desc,hero in EXTRAS:
            file=captures.parent/(name+".html")
            still=captures.parent/(hero+".png")
            if not (file.exists() and still.exists()):
                continue
            if media:
                thumbnail(still,gallery/(slug+"-thumb.webp"),520,87)
            if not offline:
                (dest/"extras").mkdir(exist_ok=True)
                target=dest/"extras"/(slug+".html")
                if changed(file,target):
                    shutil.copy2(file,target)
            catalog["extras"].append([slug,name,desc,file.stat().st_size])
    catalog["upgrades"]=list(comparisons(captures,dest,media))
    (dest/"catalog.js").write_text("window.libraryData="+json.dumps(catalog,ensure_ascii=True)+";\n")
    if not offline:
        # A long-lived gallery must load the manifest for this scene build.
        index=dest/"index.html"
        html=index.read_text()
        for file in ("gallery.css","catalog.js","gallery.js"):
            html=html.replace(f'"{file}"', f'"{file}?v={version(dest/file)}"')
        index.write_text(html)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("captures",type=Path,help="Directory containing the three scene directories and Compare/")
    cli.add_argument("destination",type=Path,help="Pass the captures directory itself to make an offline gallery")
    cli.add_argument("--no-films",action="store_true",help="Retain existing MP4 transcodes")
    cli.add_argument("--no-media",action="store_true",help="Retain prebuilt WebP thumbnails")
    cli.add_argument("--no-extras",action="store_true")
    args=cli.parse_args()
    assemble(args.captures.resolve(),args.destination.resolve(),not args.no_media,
             not args.no_films,not args.no_extras)
