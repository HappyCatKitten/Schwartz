"""Decode stored UE terrain height samples. Each 128 texel component shares its border with its neighbors."""
from pathlib import Path
from PIL import Image
import array,json,re,itertools
d=Path('lab/elevation')
z=Path('lab/terrain')
layers=[]
for i in range(8):
 t=Image.open(d/f'Texture2D_{i}.png')
 assert t.size==(512,512) and t.mode=='RGBA'
 data=t.tobytes()
 vals=array.array('H',((r<<8)|g for r,g in zip(data[0::4],data[1::4])))
 layers.append(vals)
def decode(order):
 out=array.array('H')
 for y in range(1017):
  ty=min(y//127,7)*128+(y-min(y//127,7)*127)
  row=(ty%512)*512
  for x in range(1017):
   tx=min(x//127,7)*128+(x-min(x//127,7)*127)
   out.append(layers[order[(ty//512)*2+tx//512]][row+tx%512])
 return out
edit=array.array('H',(z/'edit_0.r16').read_bytes())
order=(0,1,2,3)
if decode([i+4 for i in order])!=edit:order=(0,2,1,3)
assert decode([i+4 for i in order])==edit
merged=decode(order)
print('atlas order',order,'extents',[(v-32768)*100/128+100 for v in (min(merged),max(merged))])
print('samples differing from edit layer',sum(x!=y for x,y in zip(edit,merged)))
errors=[]
for line in Path('elevation/qa/Probe.log').read_text().splitlines():
 if not line.startswith('LogPython: HIT '):continue
 x,y=map(int,line.split()[2:4]);height=float(re.search('z: ([-0-9.]+)',line)[1])
 value=(merged[(y+508)*1017+x+508]-32768)*100/128+100
 errors.append(abs(height-value))
 print(x,y,height,value)
print('max CPU trace delta (cm)',max(errors))
assert len(errors)==15 and max(errors)<0.1
(z/'merged.r16').write_bytes(merged.tobytes())
