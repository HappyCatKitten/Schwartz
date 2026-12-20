"""Calibrate exposure between overlapping source rays in world space.
Work only on Schwartz material multipliers. Keep the source textures intact."""
import sys
from surface import *
def exposure(folder,i,j):
 z,R,t,f=measurement(folder,i)
 other,Q,u,g=measurement(folder,j)
 h,w=z.shape
 y,x=np.mgrid[0:h:3,0:w:3].reshape(2,-1)
 d=z[y,x]
 sky=d>=655.03
 rays=np.stack([(x+.5-w/2)/f,(h/2-y-.5)/f,-np.ones(len(x))],axis=1)
 p=(rays*d[:,None])@R.T
 q=(p+(t-u))@Q
 sz=-q[:,2]
 a=np.rint(q[:,0]*g/np.maximum(sz,.1)+w*.5-.5).astype(int)
 b=np.rint(-q[:,1]*g/np.maximum(sz,.1)+h*.5-.5).astype(int)
 ok=(a>1)&(b>1)&(a<w-2)&(b<h-2)&(sz>.1)
 a=np.clip(a,0,w-1)
 b=np.clip(b,0,h-1)
 far2=other[b,a]>=655.03
 agree=(np.abs(other[b,a]-sz)<np.maximum(.05,sz*.02))&~sky&~far2
 a1=np.array(Image.open(Path(folder)/f'{i:04d}.png').convert('RGB'),float)[y,x]
 b1=np.array(Image.open(Path(folder)/f'{j:04d}.png').convert('RGB'),float)[b,a]
 seen=ok&agree&(a1.min(1)>15)&(b1.min(1)>15)&(a1.max(1)<245)&(b1.max(1)<245)
 stable=ok&sky&far2
 results={}
 for k,m in [('wall',seen),('sky',stable)]:
  if m.sum()<64: continue
  log=np.log((b1[m]+1)/(a1[m]+1))
  gain=np.clip(np.exp(2.2*np.median(log,axis=0)),.25,8)
  results[k]=dict(gain=gain.tolist(),count=int(m.sum()))
 return results

def align(key):
 spec=json.loads(Path('prepared',key+'.json').read_text())
 assert spec['held_out'] and spec['folder']!=spec['target_folder']
 assert spec['source_ids'][-1]==297 and 150 in spec['source_ids']
 d=Path('cooked',key)
 path=d/'pack.json'
 pack=json.loads(path.read_text())
 gains=exposure(spec['folder'],297,150)
 for part in spec['surfaces'][-1]['split_layers']:
  row=gains[part['name']]
  idx=part['index']
  row.update(material=idx)
  pack['materials'][idx][:3]=row['gain']
  print(part['name'],row,flush=True)
 path.write_text(json.dumps(pack,indent=2)+'\n')
 report=dict(source=297,anchor=150,domain="linear RGB material factors",groups=gains)
 (d/'alignment.json').write_text(json.dumps(report,indent=2)+'\n')

if __name__=='__main__':align(sys.argv[1])
