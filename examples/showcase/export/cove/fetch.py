"""Read only selected ranges from Poly Haven's ZIP64 archive. Validate using ZIP CRC."""
from concurrent.futures import ThreadPoolExecutor,as_completed
from pathlib import Path
import tempfile, io, zipfile, subprocess, sys, os, re, time
NAME='smugglers_cove_ue5.5'
URL='https://dl.polyhaven.org/file/ph-assets/Scenes/'+NAME+'.zip'
SIZE=13240070855
class SliceReader(io.RawIOBase):
 def __init__(self):
  self.pos=0
  self.data={}
 def seekable(self):return True
 def seek(self,offset,whence=0):
  if whence==2:self.pos=SIZE+offset
  elif whence==0:self.pos=offset
  elif whence==1:self.pos+=offset
  return self.pos
 def tell(self): return self.pos
 def read(self,s=-1):
  old=self.pos
  n=(SIZE-old if s<0 else min(SIZE-old,s))
  if n<=0: return b''
  data=bytearray()
  while len(data)<n:
   for start,block in self.data.items():
    if start<=self.pos<start+len(block):
     offset=self.pos-start
     amt=min(len(block)-offset,n-len(data))
     data.extend(block[offset:offset+amt]); self.pos+=amt;break
   else:raise ValueError(f'No range for {self.pos} after {n} bytes from {old}')
  return bytes(data)
 def get(self,a,b):
  if b-a>32*1024**2:raise ValueError('Too large')
  last=''
  for j in range(6):
   p=subprocess.run(['curl','-sSfL','--max-time','90','--max-filesize',str(b-a+4096),'-r',f'{a}-{b}',URL],capture_output=True)
   if p.returncode==0 and len(p.stdout)==b-a+1:
    print('READ',a,b,len(p.stdout),flush=True); self.data[a]=p.stdout;return
   last=p.stderr.decode()
   print('RETRY',a,b,p.returncode,len(p.stdout),last[:90],flush=True);time.sleep(j+0.5)
  raise RuntimeError(last)
 def getblocks(self,segments):
  blocks=[]
  for a,b in segments:
   n=16*1024**2
   blocks.extend((x,min(x+n-1,b)) for x in range(a,b+1,n))
  with ThreadPoolExecutor(max_workers=3) as pool:
   for f in as_completed([pool.submit(self.get,*item) for item in blocks]): f.result()
def open_index():
 rd=SliceReader()
 old=Path(__file__).absolute().parent/'archive-index.bin'
 if old.exists() and old.stat().st_size==524288:rd.data[SIZE-old.stat().st_size]=old.read_bytes()
 else:
  rd.get(SIZE-524288,SIZE-1)
  old.write_bytes(rd.data[SIZE-524288])
 return rd,zipfile.ZipFile(rd)
if __name__=='__main__':
 rd,archive=open_index()
 ranges=[(0,108892349),(2037028814,2040397690),(13239944029,13239944529)]
 rd.getblocks(ranges)
 done=[]
 for i in archive.filelist:
  if i.is_dir() or not any(a<=i.header_offset<=b for a,b in ranges):continue
  name=Path(i.filename).relative_to('Smugglers Cove UE5 5.5')
  assert '..' not in name.parts and not name.is_absolute(),name
  if name.parts[0]=='Content' and name.suffix in ('.umap','.uasset'): target=Path('ue')/name
  elif name.suffix in ('.ini','.uproject'):target=Path('original')/name
  else:continue
  target.parent.mkdir(exist_ok=True,parents=True)
  target.write_bytes(archive.read(i))
  done.append(target)
 print('DONE',len(done),sum(i.stat().st_size for i in done))
