import unreal as u
import os,json,traceback,collections,math
from pathlib import Path
w=Path(os.environ['W'])
out=w/'lab'
def read(obj,k,default=None):
    try:return obj.get_editor_property(k)
    except Exception:return default

def xyz(v):return [v.x,v.y,v.z]
def rgba(v):return [v.r,v.g,v.b,v.a]
def transform(t):return dict(p=xyz(t.translation), q=[*xyz(t.rotation),t.rotation.w],s=xyz(t.scale3d))
def asset(obj):return obj.get_path_name().rsplit('.',1)[0] if obj else None

def serialize(v):
    if isinstance(v,(str,float,bool,int)):return v
    if isinstance(v,(u.LinearColor,u.Color)):return rgba(v)
    if isinstance(v,u.Vector):return xyz(v)
    if isinstance(v,u.Object):return asset(v)
    if v is not None:return str(v)

mats={}
def material(obj):
    if not obj:return None
    key=asset(obj)
    if key in mats:return key
    rec=mats[key]=dict(name=obj.get_name(),cls=obj.get_class().get_name())
    if key.startswith('/Game/'):
        f=w/'ue'/'Content'/(key[6:]+'.uasset')
        if f.is_file():
            rec['texture_paths']=sorted(set(x.decode() for x in re.findall(rb'/Game/Smugglers_cove/(?:textures|HDRIs)/[0-9A-Za-z_/]+',f.read_bytes())))
    parent=read(obj,'parent')
    if parent:rec['parent']=material(parent)
    for k in ('scalar','vector','texture'):
        values=read(obj,k+'_parameter_values',[])
        rec[k]={str(v.parameter_info.name):serialize(v.parameter_value) for v in values}
    try:
        if isinstance(obj,u.Material):rec['refs']=[asset(i) for i in u.MaterialEditingLibrary.get_used_textures(obj)]
        elif isinstance(obj,u.MaterialInstanceConstant):
            rec["refs"]=[asset(i) for i in u.MaterialEditingLibrary.get_used_textures(parent)] if isinstance(parent,u.Material) else []
    except Exception:pass
    return key

def dump(data,path):path.write_text(json.dumps(data,indent=2,ensure_ascii=False),encoding='utf8')
import re,struct
import shutil,gc
def run():
    layout=json.loads((out/'layout.json').read_text())
    dst=out/'glb'
    dst.mkdir(exist_ok=True)
    stats=out/'stats'
    stats.mkdir(exist_ok=True)
    opt=u.GLTFExportOptions()
    opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
    opt.texture_image_format=u.GLTFTextureImageFormat.NONE
    opt.export_vertex_colors=True
    opt.use_mesh_quantization=False
    names=[k for k in layout['meshes'] if k.startswith('/Game/Smugglers_cove/')]
    want=os.getenv('COVE_FILTER','')
    limit=int(os.getenv('COVE_LIMIT','0'))
    keys=[key for key in names if re.search(want,key) and not (stats/(layout['meshes'][key]['name']+'.json')).exists()]
    keys.sort(key=lambda k:(w/"ue/Content"/(k[6:]+".uasset")).stat().st_size)
    if limit:keys=keys[:limit]
    print('MESHCOUNT',len(keys),want)
    for i,key in enumerate(keys):
        if shutil.disk_usage(w).free<2.35*1024**3 or sum(p.stat().st_size for p in (w/'lab').rglob('*') if p.is_file())>1650*1024**2: print('DISK LIMIT');break
        print('BEGINMESH',key)
        m=u.EditorAssetLibrary.load_asset(key)
        if not m:raise RuntimeError('missing mesh '+key)
        name=m.get_name()
        bound=m.get_bounds()
        rec={'name':name,'slots':[str(s.material_slot_name) for s in m.static_materials],
             'materials':[material(s.material_interface) for s in m.static_materials],
             'triangles':m.get_num_triangles(0),
             'lod_triangles':[m.get_num_triangles(i) for i in range(m.get_num_lods())],
             'bounds':[xyz(bound.origin),xyz(bound.box_extent)]}
        if m.has_valid_nanite_data():rec['nanite_triangles']=m.get_num_nanite_triangles()
        print('DETAIL',key,rec['lod_triangles'],rec.get('nanite_triangles'))
        target=0
        while rec['lod_triangles'][target]>220000 and target+1<len(rec['lod_triangles']):target+=1
        rec['selected_lod']=target
        opt.default_level_of_detail=target
        if rec['lod_triangles'][target]>1600000:raise RuntimeError('Too many triangles '+key)
        path=dst/(name+'.glb')
        result=u.GLTFExporter.export_to_gltf(m,str(path),opt,set())
        if not path.is_file() or path.stat().st_size<100:raise RuntimeError('Bad export '+key)
        print('GLB',i,name,path.stat().st_size)
        # The glTF exporter drops empty material sections and densely renumbers the rest.
        # Read the section slots in this exact compilation. Nanite can vary between runs.
        if len(rec['slots'])>1:
            with path.open('rb') as f:
                f.seek(12)
                jslen=struct.unpack('<I',f.read(4))[0]
                f.seek(20)
                doc=json.loads(f.read(jslen))
            prim=doc['meshes'][0]['primitives']
            if len(prim)!=len(rec['slots']):
                editor=u.get_default_object(u.StaticMeshEditorSubsystem)
                ids=[]
                for si in range(m.get_num_sections(target)):
                    slot=editor.get_lod_material_slot(m,target,si)
                    ix=u.ProceduralMeshLibrary.get_section_from_static_mesh(m,target,si)[1]
                    if len(ix):ids.append((slot,len(ix)//3))
                ids.sort()
                assert [nt for _,nt in ids]==[doc['accessors'][p['indices']]['count']//3 for p in prim],name
                rec['primitive_slots']=[slot for slot,_ in ids]
        dump(dict(key=key,mesh=rec,materials=dict(mats)),stats/(name+'.json'))
        mats.clear()
        del m
        if '/terrain/' in key or i%6==5:
            gc.collect()
            u.collect_garbage() if hasattr(u,"collect_garbage") else u.SystemLibrary.collect_garbage()
    print('FINISHED',len(keys))
try:run()
except Exception:
    (w/'qa/MeshError.txt').write_text(traceback.format_exc());raise
