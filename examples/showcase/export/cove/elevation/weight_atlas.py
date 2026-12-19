"""Find the exact merged paint channels using layer queries from the landscape component."""
from pathlib import Path
import json,array,collections,itertools
from PIL import Image
src=Path('lab/elevation')
z=Path('lab/terrain')
doc=json.loads((src/'weights.json').read_text())
assert len(doc['rows'])==64
raw=[(z/f'edit_0_{n}.r8').read_bytes() for n in doc['names']]
atlas=collections.defaultdict(list)
for path in sorted(src.glob('Texture2D_*.png'),key=lambda p:int(p.stem.split('_')[1])):
 tex=Image.open(path)
 if tex.size!=(128,128):continue
 assert tex.mode=='RGBA',tex.mode
 data=tex.tobytes()
 for j in range(4):atlas[data[j::4]].append((int(path.stem.split('_')[1]),j))
idx=[s[0]+s[1]*128 for s in doc['rows'][0]['samples']]
samples=collections.defaultdict(list)
for m in atlas:samples[bytes(m[i] for i in idx)].append(m)
dest=[bytearray(1017**2) for _ in raw]
queries=[]
answers=json.loads((src/'answers.json').read_text()) if (src/'answers.json').exists() else {}
memo={};chosen={}
for row in doc['rows']:
 x,y=row['x']+508,row['y']+508
 info=[]
 for l,lay in enumerate(doc['names']):
  goal=bytes(s[2+l] for s in row['samples'])
  matches=list(samples.get(goal,[]))

  ref=f"{row['id']}_{lay}"
  if not matches:
   if ref not in answers:
    queries.append(dict(key=ref,id=row['id'],name=lay,picks=list(range(128**2))))
    continue
   ch=bytes(answers[ref])
   assert len(ch)==128**2 and bytes(ch[i] for i in idx)==goal
  elif len(matches)>1:
   picks=set()
   for a,b in itertools.combinations(matches,2):
    if (a,b) not in memo:memo[(a,b)]=max(range(128**2),key=lambda p:abs(a[p]-b[p]))
    picks.add(memo[(a,b)])
   if ref not in answers:
    queries.append(dict(key=ref,id=row['id'],name=lay,picks=sorted(picks)))
    continue
   delta=[sum(abs(val-ch[pos]) for val,pos in zip(answers[ref],sorted(picks)))for ch in matches]
   assert delta.count(min(delta))==1 and min(delta)==0,(ref,delta)
   ch=matches[delta.index(min(delta))]
  else:ch=matches[0]
  chosen[ref]=atlas[ch]
  for j in range(128):
   a=x+(j+y)*1017
   dest[l][a:a+128]=ch[j*128:j*128+128]
if queries:
 print('queries',len(queries),sum(len(q['picks']) for q in queries))
 (src/'queries.json').write_text(json.dumps(queries))
else:
 print('merged sums',collections.Counter(map(sum,zip(*dest))).most_common(10))
 for layer,b,old in zip(doc['names'],dest,raw):
  print('layer',layer,'changed',sum(i!=j for i,j in zip(b,old)))
  (z/f'merged_{layer}.r8').write_bytes(b)
 (src/'selected.json').write_text(json.dumps(chosen))
