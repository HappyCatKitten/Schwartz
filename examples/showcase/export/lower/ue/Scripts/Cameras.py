from pathlib import Path
import json,unreal as u,os,re
out=Path(os.environ['W'])/'lab'
if not u.get_editor_subsystem(u.LevelEditorSubsystem).load_level('/Game/LS_Mod/MA_Mod03'):
    raise RuntimeError('Could not load MA_Mod03')
def props(c,fields):
    result={}
    for k in fields:
        try:
            v=c.get_editor_property(k)
            if isinstance(v,(str,float,bool,int)):result[k]=v
            else:result[k]=re.sub(r' \(0x[0-9a-fA-F]+\)', '', str(v))
        except Exception:pass
    return result
res={}
for a in u.get_editor_subsystem(u.EditorActorSubsystem).get_all_level_actors():
    if isinstance(a,u.CineCameraActor):
        c=a.get_cine_camera_component()
        r=res[a.get_name()]=props(c,['current_focal_length','current_aperture','field_of_view','aspect_ratio','filmback','current_horizontal_fov','current_vertical_fov','focus_settings','current_focus_distance','constrain_aspect_ratio'])
        r.update(props(c.filmback,['sensor_width','sensor_height']))
    if isinstance(a,u.PostProcessVolume):res['fx']=props(a.settings,['color_saturation','color_contrast','color_gamma','color_gain','color_offset','white_temp','white_tint','bloom_intensity','bloom_threshold','vignette_intensity','auto_exposure_min_brightness','auto_exposure_max_brightness','auto_exposure_bias','auto_exposure_method','film_slope','film_toe','film_shoulder','film_black_clip'])
    if a.get_actor_label() in ['Hose1','Hose2','Hose3','Hose4']:res[a.get_actor_label()]=[c.get_class().get_name() for c in a.get_components_by_class(u.ActorComponent)]
(out/'cameras.json').write_text(json.dumps(res,indent=2))
print('CAMERAS',len([k for k in res if k.startswith('CineCameraActor_')]))
