from pathlib import Path
import subprocess,shutil,os,sys,struct
w=Path(__file__).absolute().parent
os.chdir(w)
n=w.parent/'materials'
out=n/'overflow'
out.mkdir(parents=True,exist_ok=True)
sources={Path(line).name.lower():Path(line) for line in (w/'texture-paths.txt').read_text().splitlines()}
items=[]
prefer_tga=os.environ.get('COVE_TGA')=='1'
try:
 for src in (n/'ue').rglob('*.uasset'):
  if (out/(src.stem+'.png')).exists() or (prefer_tga and (out/(src.stem+'.tga')).exists()) or src.name.lower() not in sources:continue
  rel=src.relative_to(n/'ue')
  dst=Path('ue/Content')/rel if rel.parts[0]=='Smugglers_cove' else Path('ue')/sources[src.name.lower()]
  dst.parent.mkdir(exist_ok=True,parents=True)
  if dst.exists():raise FileExistsError(dst)
  os.link(src,dst);items.append(dst)
 print('BATCH',len(items),flush=True)
 if items:
  subprocess.run(['bash','run.sh','Tint'],check=True)
  for dst in items:
   if prefer_tga:
    tg=out/(dst.stem+'.tga')
    if tg.exists() and tg.stat().st_size>18:
     with tg.open('rb') as q:
      head=q.read(18)
     wi,he,bpp=struct.unpack_from('<HHB',head,12)
     assert wi>0 and he>0 and bpp in (8,16,24,32) and head[2] in (2,3,10,11),tg.name
     if head[2] in (2,3):assert tg.stat().st_size>=18+head[0]+wi*he*(bpp//8),tg.name
     print('READY',tg.name,wi,he)
     continue
   f=out/(dst.stem+'.png')
   if not f.exists():raise FileNotFoundError(f)
   with f.open('rb') as q:
    assert q.read(8)==b'\x89PNG\r\n\x1a\n';q.seek(16);print('READY',f.name,*struct.unpack('>II',q.read(8)))
finally:
 for p in items:p.unlink(missing_ok=True)
