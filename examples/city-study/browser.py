from pathlib import Path
import base64,hashlib,os,json,re
src=Path(os.environ['SRC'])
site=Path(os.environ['SITE'])
ds=Path(os.environ['DS'])
dist=Path(os.environ['DIST'])
defs=json.loads((ds/'Dataset.json').read_text())
for folder,item in defs['scenes'].items():
 key=item['label']
 mod=Path('cooked',key,'game.mjs').read_text()
 pre,tail=mod.split('const payload=',1)
 doc,idx=json.JSONDecoder().raw_decode(tail)
 doc['project']['data']=None
 pre=pre.replace("function decodeBytes(encoded) {","function decodeBytes(encoded) {\n    if(encoded instanceof Uint8Array)return encoded;")
 engine=pre+'const payload='+json.dumps(doc,separators=(',',':'))+tail[idx:]
 assert len(engine)<350000 and "encoded instanceof" in engine
 data=dist/folder
 tag=(site/'Study'/folder)
 tag.mkdir(parents=True,exist_ok=True)
 raw=(ds/folder/'index.html').read_text()
 pack=json.loads((data/'pack.json').read_text())
 files={'level.scw.gz.bin':data/'level.scw.gz.bin'}
 tiny={}
 for layer in pack['layers']:
  for k in layer.values():
   if (data/k).stat().st_size>10000:files[k]=data/k
   else:tiny[k]=base64.b64encode((data/k).read_bytes()).decode('ascii')
 info={k:[p.stat().st_size,hashlib.sha256(p.read_bytes()).hexdigest()] for k,p in files.items()}
 loader=(src/'load.js').read_text().replace('%%VIEW%%',folder).replace('%%LIST%%',json.dumps(info))
 start=raw.split('<script type="module">')[0].replace('the local scene','the scene').replace('Local model','3D model')
 logic=raw[raw.index('async function startMatrixCityStudy(){'):]
 logic=logic[:logic.index(', images=')]+', images='+json.dumps(tiny)+';\n'+loader+'\n'+logic[logic.index('// Colour the renderer'):]
 logic=logic.replace('if(!src)throw','if(src instanceof Uint8Array)return src\n if(!src)throw')
 logic=logic.replace('Open this file in a browser with graphics acceleration or use the comparison link above.', 'Reload to retry, or use the comparison link above.')
 final=start+'<script type="module">\n'+engine+'\n'+logic
 assert len(final)<400000 and '/home/' not in final and '/tmp/' not in final and '%%' not in final
 (tag/'index.html').write_text(final)
 print(folder,len(final),len(files))
