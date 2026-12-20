"""Assemble a local single-file viewer of a cooked Schwartz scene.
No reference pixels, web requests or external engine code needed to draw.
"""
import base64, json, os, re, sys, hashlib
from pathlib import Path
src=Path(__file__).parent.resolve()
names={'freeway4':('Elevated','Elevated freeway'),'towers4':('Towers','The towers'),'avenue6':('Avenue','Wet avenue')}
def package(key,root):
    folder,title=names[key]
    base=Path('cooked')/key
    dst=root/folder
    dst.mkdir(parents=True,exist_ok=True)
    spec=json.loads(Path('prepared',key+'.json').read_text())
    if not spec['held_out']:raise ValueError('Require a withheld test view')
    data=json.loads((base/'pack.json').read_text())
    engine=(base/'game.mjs').read_text()
    if '</script' in engine.lower():raise ValueError('Unsafe inline module')
    def b64(p):return base64.b64encode(p.read_bytes()).decode('ascii')
    imgs={}
    for layer in data['layers']:
        for name in layer.values():
            if not re.fullmatch(r'layer-\d+-[abc]\.webp',name):raise ValueError('Unrecognized surface map')
            imgs[name]=b64(base/name)
    w,h=spec['size']
    icon=b64(root.parent/'mark.svg')
    meta={k:spec[k] for k in ('size','right','up','target')}
    meta['range']=[3,250] if w==h else ([475,875] if '3_test' in spec['folder'] else [220,555])
    repl=dict(TITLE=title,FOLDER=folder.lower(),PACK=json.dumps(data,separators=(',',':')),IMAGES=json.dumps(imgs,separators=(',',':')),
        CAMERA=json.dumps(meta),ENGINE=engine,ICON=icon,LOGIC=(src/'viewer.js').read_text(),
        CSS=(src/'viewer.css').read_text().replace('%%RATIO%%',str(w/h)),SIZE=f'{w} × {h}',W=w,H=h,SOURCES=len(spec['source_ids']),
        NOTE='Captured light and distant sky shell' if w==h else 'Captured light')
    html=re.sub(r'%%([A-Z]+)%%',lambda m:str(repl[m[1]]),(src/'viewer.html.in').read_text())
    file=dst/'index.html'
    file.write_text(html)
    print(file,len(html),hashlib.sha256(file.read_bytes()).hexdigest())
if __name__=='__main__':
    root=Path(os.environ['DS'])
    for k in sys.argv[1:] or names:package(k,root)
