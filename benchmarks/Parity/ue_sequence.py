"""Executed by the UE commandlet in make_sequences.py, never on the user's source project."""
import json
import os
from pathlib import Path
import unreal as u


def key(channel, frame, value):
    channel.add_key(u.FrameNumber(frame), float(value),
                    interpolation=u.MovieSceneKeyInterpolation.LINEAR)


def make(spec):
    title = spec["name"]
    base = os.environ["SCHWARTZ_MAP"]
    level = u.get_editor_subsystem(u.LevelEditorSubsystem)
    actors = u.get_editor_subsystem(u.EditorActorSubsystem)
    if not level.load_level(base):
        raise RuntimeError("Cannot load original map")
    world = u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
    if not u.EditorLoadingAndSavingUtils.save_map(world, "/Game/Parity/" + title):
        raise RuntimeError("Cannot create camera map")
    target = "/Game/Parity/" + title
    if not level.load_level(target):
        raise RuntimeError("Could not load camera map")
    world = u.get_editor_subsystem(u.UnrealEditorSubsystem).get_editor_world()
    if not world.get_path_name().startswith(target + "."):
        raise RuntimeError("Wrong active level: " + world.get_path_name())
    if any(isinstance(a, u.LevelSequenceActor) for a in actors.get_all_level_actors()):
        raise RuntimeError("The original scene already contains another sequence player")
    tools = u.AssetToolsHelpers.get_asset_tools()
    seq = tools.create_asset(title+"Run", "/Game/Parity", u.LevelSequence, u.LevelSequenceFactoryNew())
    fps, frames = spec["fps"], spec["frames"]
    lead, tail = spec["lead"], spec["tail"]
    path = [frames[0]]*lead + frames + [frames[-1]]*tail
    count = len(path)
    seq.set_display_rate(u.FrameRate(fps, 1))
    seq.set_playback_start(0)
    seq.set_playback_end(count)
    cuts = seq.add_track(u.MovieSceneCameraCutTrack)
    points = [0] + [lead+i for i, f in enumerate(frames) if i and f["cut"]] + [count]
    names = []
    for lo, hi in zip(points, points[1:]):
        p = path[lo]["pose"]
        camera = actors.spawn_actor_from_class(u.CameraActor, u.Vector(*p[:3]))
        camera.set_actor_label(title+" view "+str(len(names)+1))
        camera.set_actor_rotation(u.Rotator(*p[3:6]), False)
        lens = camera.get_component_by_class(u.CameraComponent)
        lens.set_editor_property("aspect_ratio", 16/9)
        lens.set_field_of_view(p[-1])
        lens.set_editor_property("constrain_aspect_ratio", False)
        names.append(camera.get_name())
        binding = seq.add_possessable(camera)
        transform = binding.add_track(u.MovieScene3DTransformTrack).add_section()
        transform.set_range(lo, hi)
        channels = transform.get_all_channels()
        for i in range(lo, hi):
            for ch, value in zip(channels, path[i]["pose"][:6]):
                key(ch, i, value)
        for ch in channels[6:9]:
            ch.set_default(1.0)
        section = cuts.add_section()
        section.set_range(lo, hi)
        ref = u.MovieSceneObjectBindingID()
        ref.set_editor_property("guid", binding.get_id())
        section.set_camera_binding_id(ref)
    lamp = actors.spawn_actor_from_class(u.PointLight, u.Vector(*spec["lamp"]))
    lamp.set_actor_label("Validation lamp")
    light = lamp.get_component_by_class(u.PointLightComponent)
    light.set_mobility(u.ComponentMobility.MOVABLE)
    light.set_editor_property("intensity_units", u.LightUnits.CANDELAS)
    light.set_editor_property("use_inverse_squared_falloff", True)
    light.set_light_color(u.LinearColor(.09, .65, 1, 1))
    light.set_attenuation_radius(385)
    light.set_intensity(0)
    parent = seq.add_possessable(lamp)
    binding = seq.add_possessable(light)
    binding.set_parent(parent)
    intensity = binding.add_track(u.MovieSceneFloatTrack)
    intensity.set_property_name_and_path("Intensity", "Intensity")
    curve = intensity.add_section()
    curve.set_range(0, count)
    channel = curve.get_all_channels()[0]
    for i, frame in enumerate(path):
        if i in (0, count-1) or frame["cd"] != path[i-1]["cd"] or frame["cd"] != path[i+1]["cd"]:
            key(channel, i, frame["cd"])
    player = actors.spawn_actor_from_class(u.LevelSequenceActor, u.Vector())
    player.set_sequence(seq)
    settings = player.get_editor_property("playback_settings")
    settings.set_editor_property("auto_play", True)
    player.set_editor_property("playback_settings", settings)
    if not u.EditorAssetLibrary.save_loaded_asset(seq, False) or not level.save_current_level():
        raise RuntimeError("Could not save temporary map and sequence")
    return dict(map="/Game/Parity/"+title, cameras=names, lead=lead, tail=tail,
                lamp=lamp.get_name(), component=light.get_name(), fps=fps, cutFrames=points,
                samples=len(frames), player=player.get_name(), channels=len(channels))


dest = Path(os.environ["SCHWARTZ_EXPORT"])
specs = json.loads((dest / "tracks.json").read_text())
result = dict(schema=1, engine=u.SystemLibrary.get_engine_version(),
              routes=[make(spec) for spec in specs])
(dest / "scene.json").write_text(json.dumps(result, allow_nan=False))
