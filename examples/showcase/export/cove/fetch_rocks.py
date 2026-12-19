from fetch import open_index,Path,re,SIZE
import shutil
lev=Path('ue/Content/Smugglers_cove/scenes/SC_demo_scene.umap').read_bytes()
used={v.decode().split('/')[-1] for v in re.findall(rb'/Game/Smugglers_cove/meshes/terrain/[A-Za-z0-9_]+',lev)}
rd,arc=open_index()
osize=0
for i,it in enumerate(arc.filelist):
 name=Path(it.filename)
 if name.stem not in used or name.suffix!='.uasset' or 'Content' not in name.parts:continue
 dst=Path('ue')/name.relative_to('Smugglers Cove UE5 5.5')
 assert not dst.is_absolute() and '..' not in dst.parts
 osize+=it.file_size
 if dst.exists() and dst.stat().st_size==it.file_size:continue
 if shutil.disk_usage('.').free<2.25*1024**3+it.file_size:raise RuntimeError('Free space below buffer')
 rd.getblocks([(it.header_offset,arc.filelist[i+1].header_offset-1)])
 raw=arc.read(it)
 dst.parent.mkdir(exist_ok=True,parents=True)
 dst.write_bytes(raw)
 print('OK',name.name,it.file_size,flush=True)
 del raw
 rd.data={SIZE-524288:rd.data[SIZE-524288]}
print('DONE',osize)
