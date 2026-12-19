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
            rec['texture_paths']=sorted(set(x.decode() for x in re.findall(rb'/Game/Namaqualand/(?:Textures|HDRIs)/[0-9A-Za-z_/]+',f.read_bytes())))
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
def run():
    level=u.get_editor_subsystem(u.LevelEditorSubsystem)
    assert level.load_level('/Game/Namaqualand/Levels/Showcase')
    actors=u.get_editor_subsystem(u.EditorActorSubsystem).get_all_level_actors()
    res=dict(actors=[],meshes={},materials=mats,instances=[],units='centimeters',instance_format='little-endian float32 world-space UE xyz xyzw xyz (translation quaternion scale)')
    objects={}
    def register(c):
        m=c.static_mesh
        key=asset(m)
        if not m:raise RuntimeError('missing mesh')
        if key not in objects:
            objects[key]=m
            res['meshes'][key]={'name':m.get_name(),'slots':[str(s.material_slot_name) for s in m.static_materials],
                 'materials':[material(s.material_interface) for s in m.static_materials],
                 'triangles':m.get_num_triangles(0) if hasattr(m,'get_num_triangles') else 0,
                 'bounds':[xyz(m.get_bounds().origin),xyz(m.get_bounds().box_extent)]}
        return dict(mesh=key,materials=[material(i) for i in c.get_materials()],cast_shadow=read(c,'cast_shadow',True))
    with (out/'instances.bin').open('wb') as stream:
      for a in actors:
        cls=a.get_class().get_name()
        row=dict(label=a.get_actor_label(),cls=cls,**transform(a.get_actor_transform()),name=a.get_name(),visible=not read(a,'hidden',False))
        origin,extent=a.get_actor_bounds(False)
        row['bounds']=[xyz(origin),xyz(extent)]
        row['forward']=xyz(a.get_actor_forward_vector())
        row['up']=xyz(a.get_actor_up_vector())
        if cls=='StaticMeshActor':
            c=a.static_mesh_component
            row.update(register(c))
            row['visible'] &= read(c,'visible',True) and not read(c,'hidden_in_game',False)
        elif cls=='InstancedFoliageActor':
            for c in a.get_components_by_class(u.InstancedStaticMeshComponent):
                n=c.get_instance_count()
                if not n:continue
                batch=dict(**register(c),count=n,byte_offset=stream.tell(),visible=read(c,'visible',True) and not read(c,'hidden_in_game',False))
                for i in range(n):
                    t=transform(c.get_instance_transform(i,True))
                    stream.write(struct.pack('<10f',*t['p'],*t['q'],*t['s']))
                res['instances'].append(batch)
        elif cls=='Landscape':
            row['material']=material(read(a,'landscape_material'))
            row['source']='terrain/terrain.json'
        else:
            c=read(a, 'root_component')
            if cls=='CineCameraActor':
                c=a.get_cine_camera_component()
                row['sensor']=[c.filmback.sensor_width,c.filmback.sensor_height]
                row['focus']=read(c,'current_focus_distance')
            props=['intensity','intensity_units','light_color','attenuation_radius','source_radius','source_width','source_height','source_length','inner_cone_angle','outer_cone_angle','temperature','use_temperature','b_use_temperature','indirect_lighting_intensity','cast_shadows','volumetric_scattering_intensity','fog_density','fog_height_falloff','fog_inscattering_luminance','start_distance','current_focal_length','current_aperture','field_of_view','aspect_ratio','sky_distance_threshold']
            row['settings']={k:serialize(read(c,k)) for k in props if read(c,k) is not None}
        res['actors'].append(row)
    dump(res,out/'scene.json')
    print('SCENE',len(actors),len(objects),len(mats),len(res['instances']))
    (out/'glb').mkdir(exist_ok=True)
    opt=u.GLTFExportOptions()
    opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
    opt.texture_image_format=u.GLTFTextureImageFormat.NONE
    opt.export_vertex_colors=True
    opt.use_mesh_quantization=False
    for i,(name,mesh) in enumerate(objects.items()):
        if not name.startswith('/Game/Namaqualand/'): continue
        path=out/'glb'/(mesh.get_name()+'.glb')
        if path.exists() and path.stat().st_size>100:continue
        result=u.GLTFExporter.export_to_gltf(mesh,str(path),opt,set())
        print('GLB',i,mesh.get_name(),path.stat().st_size if path.exists() else 'missing')
    print('FINISHED')
try:run()
except Exception:
    (w/'qa/SceneError.txt').write_text(traceback.format_exc());raise
