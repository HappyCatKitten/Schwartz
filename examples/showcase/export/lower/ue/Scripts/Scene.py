import unreal as u
import os,json,traceback,re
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
    if v is not None:return re.sub(r' \(0x[0-9a-fA-F]+\)', '', str(v))

mats={}
def material(obj):
    if not obj:return None
    key=asset(obj)
    if key in mats:return key
    rec=mats[key]=dict(name=obj.get_name(),cls=obj.get_class().get_name())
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
def run():
    level=u.get_editor_subsystem(u.LevelEditorSubsystem)
    if not level.load_level('/Game/LS_Mod/MA_Mod03'):raise RuntimeError('Could not load MA_Mod03')
    actors=u.get_editor_subsystem(u.EditorActorSubsystem).get_all_level_actors()
    res=dict(actors=[],meshes={},materials=mats)
    objects={}
    for a in actors:
        cls=a.get_class().get_name()
        row=dict(label=a.get_actor_label(),cls=cls,**transform(a.get_actor_transform()),name=a.get_name(),visible=not read(a,'hidden',False))
        origin,extent=a.get_actor_bounds(False)
        row['bounds']=[xyz(origin),xyz(extent)]
        row['forward']=xyz(a.get_actor_forward_vector())
        row['up']=xyz(a.get_actor_up_vector())
        if cls=='StaticMeshActor':
            c=a.static_mesh_component
            m=c.static_mesh
            row['mesh']=asset(m)
            row['materials']=[material(i) for i in c.get_materials()]
            row['visible'] &= read(c,'visible',True) and not read(c,'hidden_in_game',False)
            row['cast_shadow']=read(c,'cast_shadow',True)
            if m and asset(m) not in objects:
                objects[asset(m)]=m
                res['meshes'][asset(m)]={'name':m.get_name(),'slots':[str(s.material_slot_name) for s in m.static_materials],
                 'materials':[material(s.material_interface) for s in m.static_materials],
                 'triangles':m.get_num_triangles(0) if hasattr(m,'get_num_triangles') else 0,
                 'bounds':[xyz(m.get_bounds().origin),xyz(m.get_bounds().box_extent)]}
        elif cls=='DecalActor':
            c=a.get_component_by_class(u.DecalComponent)
            row['material']=material(c.get_decal_material())
            row['size']=xyz(c.decal_size)
            row['order']=read(c,'sort_order')
        else:
            c=read(a, "root_component")
            props=['intensity','intensity_units','light_color','attenuation_radius','source_radius','source_width','source_height','source_length','inner_cone_angle','outer_cone_angle','temperature','use_temperature','b_use_temperature','indirect_lighting_intensity','cast_shadows','volumetric_scattering_intensity','fog_density','fog_height_falloff','fog_inscattering_luminance','start_distance','current_focal_length','current_aperture','field_of_view','aspect_ratio','filmback','sky_distance_threshold']
            row['settings']={k:serialize(read(c,k)) for k in props if read(c,k) is not None}
        res['actors'].append(row)
    dump(res,out/'scene.json')
    print('SCENE',len(actors),len(objects),len(mats))
    (out/'decals').mkdir(exist_ok=True)
    for key in u.EditorAssetLibrary.list_assets('/Game/LS_Mod/Models/Decals'):
        t=u.EditorAssetLibrary.load_asset(key)
        if isinstance(t,u.Texture2D):
            task=u.AssetExportTask()
            task.object=t
            task.automated=True
            task.prompt=False
            task.replace_identical=True
            task.filename=str(out/'decals'/(t.get_name()+'.tga'))
            task.exporter=u.TextureExporterTGA()
            ok=u.Exporter.run_asset_export_task(task)
            if not ok or not Path(task.filename).is_file():raise RuntimeError('Decal export failed '+key)
            print('DECAL',t.get_name(),ok)
    (out/'glb').mkdir(exist_ok=True)
    opt=u.GLTFExportOptions()
    opt.bake_material_inputs=u.GLTFMaterialBakeMode.DISABLED
    opt.texture_image_format=u.GLTFTextureImageFormat.NONE
    opt.export_vertex_colors=True
    opt.use_mesh_quantization=False
    for i,(name,mesh) in enumerate(objects.items()):
        if not name.startswith('/Game/LS_Mod/'):continue
        path=out/'glb'/(mesh.get_name()+'.glb')
        result=u.GLTFExporter.export_to_gltf(mesh,str(path),opt,set())
        if not path.is_file() or path.stat().st_size<100:raise RuntimeError('Mesh export failed '+name)
        print('GLB',i,mesh.get_name(),path.stat().st_size)
    print('FINISHED')
try:run()
except Exception:
    (w/'qa/SceneError.txt').write_text(traceback.format_exc())
    raise
