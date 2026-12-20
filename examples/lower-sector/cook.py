"""Cook Michael Altuna's CC0 MA_Mod03 export into a Schwartz browser stage."""
import argparse
import collections
import json
import math
from pathlib import Path
import sys
import numpy as np
from scipy.spatial.transform import Rotation
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"tools"))
from surface_cook import (World, actor, box, camera, degrees, direction,
                          glb_primitives, point, rotation, vertices)
from bounce_cook import cook_bounce


def source_data(folder, name):
    return json.loads((folder/name).read_text())


LUMA = np.array([.2126,.7152,.0722])
NO_SHADOW, SPOT_LIGHT, RECT_LIGHT, GLASS = 4, 256, 512, 1024


def linear_light(settings):
    """Decode the exported sRGB byte color, leaving alpha out of illumination."""
    rgb = np.asarray((settings.get("light_color") or [255]*3)[:3],dtype=float)/255.
    return np.where(rgb <= .04045,rgb/12.92,((rgb+.055)/1.055)**2.4)


def source_sun_illuminance(settings):
    """Illuminance of the authored, color-filtered directional light in lux."""
    return float(settings["intensity"]*(linear_light(settings)@LUMA))


def light_tint(settings, normalize=False):
    linear = linear_light(settings)
    y = linear@LUMA
    if y <= 0.:
        return [1.,1.,1.]
    return (linear/y if normalize else linear).tolist()


def local_light(identifier, a, key):
    """Convert the oriented, candela-based fixtures in MA_Mod03."""
    light = a["settings"]
    if "CANDELAS" not in light["intensity_units"]:
        raise ValueError(f"Expected candelas for {a['name']}")
    # rotation() maps source +X, +Z, +Y into the columns of the basis.
    # Reorder them as right, up and back. This preserves roll, including
    # panels facing straight down where pitch and yaw alone lose an axis.
    basis = rotation(a["q"])[:,[2,1,0]] * [1,1,-1]
    flags = 0 if light["cast_shadows"] else NO_SHADOW
    size = [1.,1.,1.]
    if a["cls"] == "RectLight":
        flags |= RECT_LIGHT
        size = [.01*light["source_width"],.01*light["source_height"],1.]
        if min(size) < .005 or max(size) > 1000.:
            raise ValueError(f"Panel dimensions outside actor range for {a['name']}")
    elif a["cls"] == "SpotLight":
        flags |= SPOT_LIGHT
        size[0] = light["outer_cone_angle"]
    # The renderer squares actor RGB and multiplies by glow. Preserve the
    # product when a bright light exceeds the actor's 250 glow limit.
    power = light["intensity"]*key
    rgb = linear_light(light)*max(1.,power/250.)
    if power < 0. or rgb.max() > 4.:
        raise ValueError(f"Light intensity outside actor range for {a['name']}")
    return actor(identifier,15,point(a["p"]),degrees(basis),size,np.sqrt(rgb),
                 flags,min(power,250.),light["attenuation_radius"]*.01)


def ordered_layers(layers):
    """Image array indices are explicit. JSON order need not match slot order."""
    layers = sorted(layers,key=lambda layer:layer["index"])
    if [layer["index"] for layer in layers] != list(range(len(layers))):
        raise ValueError("Duplicate or missing material image layer")
    return layers


def mesh_material(a, scene, index, slots):
    # Each source GLB has one material slot. An actor can override the
    # mesh's default and a placed instance can override its parent's paint.
    mesh = scene["meshes"][a["mesh"]]
    paths = a["materials"] or mesh["materials"]
    if len(paths) != 1:
        raise ValueError(f"Expected one material slot on {a['name']}")
    path = paths[0] or mesh["materials"][0]
    name = path.split("/")[-1]
    source = scene["materials"].get(path,{})
    parent = source.get("parent",path).split("/")[-1]
    variant = index["instances"].get(name,{})
    slot = slots[parent] if parent in slots else variant["layer"]
    paint = source.get("vector",{}).get("PaintColor",variant.get("paintColor",[1,1,1]))
    return name,slot,paint[:3]


def glass_actor(opaque, material, half_extent):
    """Keep the original mesh, UV material slot and transform for the opaque view."""
    row = opaque.copy()
    row[2] = int(row[2]) | GLASS | NO_SHADOW
    linear = np.asarray(material["color"]) * opaque[12:15]
    row[12:15] = np.where(linear <= .0031308, 12.92*linear, 1.055*linear**(1/2.4)-.055)
    air, glass = material["fresnelIor"]
    row[15:19] = [material["roughness"], material["opacity"], glass/air, -1]
    # Compute full panel thickness along its thinnest local axis in mm.
    row[27] = 2000. * np.min(half_extent * row[9:12])
    if not (.05 <= row[27] <= 500. and 1 <= row[17] <= 2.5):
        raise ValueError("Glass thickness or refractive index outside actor range")
    return row


def projection(a):
    # Convert world metres to normalized local decal volume. In the source
    # projector, X is depth. The texture advances along local Z then Y.
    # Convert this to the engine projector's right and up conventions.
    mat = Rotation.from_quat(a["q"]).as_matrix().T[:,[0,2,1]]
    mat = mat/(.01*np.asarray(a["size"])*np.asarray(a["s"]))[:,None]
    mat = np.stack((mat[0],mat[2],-mat[1]))
    return np.column_stack((mat,-mat@point(a["p"])))


def decal_record(a, scene, index, gain):
    path = a["material"]
    source = scene["materials"].get(path,{})
    params = index["decals"][path.split("/")[-1]]
    tint = source.get("vector",{}).get("Paint Color",params["tint"])[:3]
    rough = -1 if params["roughnessFromRed"] else params["roughness"]
    # The projector has a linear fade over the outer quarter of the
    # normalized depth. Preserve legacy packs with straight-alpha decals.
    associated = int(index.get("decalAlpha") == "premultiplied-linear")
    return [*projection(a).flatten(),*tint,params["layer"],
            *(np.array(params["emission"])*gain),rough,4,associated,0,0]


def cook(src, output, wetness, key, gain, power):
    scene = source_data(src,"lab/scene.json")
    lens = source_data(src,"lab/cameras.json")
    index = source_data(src,"materials/index.json")
    atlas = source_data(src,"bake/atlas.json") if (src/"bake/atlas.webp").is_file() else {}
    local = bool(atlas) and (src/"bake/local.webp").is_file()
    output.mkdir(exist_ok=True,parents=True)
    world = World()
    slots, materials, instances = {}, [], []
    layers = ordered_layers(index["layers"])
    for layer in layers:
        i = layer["index"]
        slots[layer["material"]] = i
        pavement = layer["material"] in ("ground_Street01_BaseColor_Mat","M_SideWalk")
        flags = (2 if layer["hasMask"] else 0) | (16 if pavement else 0)
        materials.append([1,1,1,i, 1,1,1,layer["emissionGain"]*gain, flags,0,*layer["uvScale"]])
    for name,special in index["special"].items():
        slots[name] = len(materials)
        mode = 8 if "sineHz" in special else 0
        materials.append([*special["color"],-1, 0,special["roughness"],special["metallic"],
                          special["emissionGain"]*gain,mode,0,1,1])
    objects = [a for a in scene["actors"] if a["visible"]]
    directional = next(a for a in objects if a["cls"]=="DirectionalLight")
    sky = next((a.get("settings",{}) for a in objects if a["cls"]=="SkyLight"),{})
    sun = -direction(directional["forward"])
    az,el = camera([0]*3,sun,50)[3:5]
    world.settings[2:20] = [math.degrees(az),math.degrees(el),power,1,.69,.0125,43,0,.52,.45,
                            -.16,1.10,1.04,.34,.45,1.2,.72,.44]
    world.settings[28:32] = [.73,.65,.63,.3]
    world.settings[37] = .42
    for a in objects:
        if a["cls"]=="CineCameraActor":
            l = lens[a["name"]]
            vfov = 2*math.degrees(math.atan(l["sensor_height"]/(2*l["current_focal_length"])))
            world.cameras.append(camera(point(a["p"]),direction(a["forward"]),vfov))

    projectors = sorted((a for a in objects if a["cls"]=="DecalActor"),key=lambda a:a["order"])
    decals = [decal_record(a,scene,index,gain) for a in projectors]
    boxes = np.asarray([d[:12] for d in decals]).reshape(-1,3,4)
    counts = collections.Counter()
    max_error = 0.
    per_actor = []
    opaque_panes = []
    for a in objects:
        if a["cls"] != "StaticMeshActor" or not a["mesh"]:
            continue
        model = scene["meshes"][a["mesh"]]["name"]
        if model=="SM_SkySphere":
            continue
        material,slot,paint = mesh_material(a,scene,index,slots)
        size = direction(a["s"])
        sign = np.sign(size)
        scale = np.abs(size)
        world_pos = point(a["p"])
        r = rotation(a["q"])
        angles = degrees(r)
        check = Rotation.from_euler("YXZ",angles[[1,0,2]],degrees=True).as_matrix()
        if not np.allclose(check,r,atol=2e-6):
            raise ValueError(f"Rotation mismatch for {a['name']}")
        def load():
            if model=="Cube":
                attrib,faces = box(np.zeros(3),np.ones(3)*.5)
            elif model=="SM_Template_Map_Floor":
                attrib,faces = box(np.array([0.,-.25,0.]),np.array([5.,.25,5.]),16.)
            else:
                [(attrib,faces,_)] = glb_primitives(src/f"lab/glb/{model}.glb")
            return vertices(attrib,faces,slot,sign)
        kind, verts, ix = world.mesh((model,slot,*sign),load)
        i = len(world.items)+1
        local_center,local_extent = map(point,scene["meshes"][a["mesh"]]["bounds"])
        item = actor(i,kind,world_pos,angles,scale,paint,flags=0 if a["cast_shadow"] else NO_SHADOW)
        if material == "Glass":
            opaque_panes.append(item.tolist())
            item = glass_actor(item,index["special"][material],local_extent)
        world.items.append(item)
        center = world_pos+r@(local_center*size)
        extent = abs(r)@(local_extent*scale)
        original = np.array([point(q) for q in a["bounds"]])
        max_error = max(max_error,float(np.max(abs(original-np.array([center,extent])))))
        # Project the OBB onto all three projector axes. This broad phase
        # prunes decal loops on the GPU. The fragment does the exact test.
        rel = boxes[:,:,:3]@center + boxes[:,:,3]
        reach = abs(boxes[:,:,:3]@r)@(local_extent*scale)
        refs = np.flatnonzero(np.all(np.abs(rel)<=1.+reach+.0001,axis=1)).tolist()
        row = dict(id=i,refs=refs)
        if a["name"] in atlas:
            row.update(rect=atlas[a["name"]], map=0,local=local)
        if refs or "map" in row:
            instances.append(row)
        counts[model] += ix.size//3
        per_actor.append([a["name"],a["label"],model,material])
    imported = [a for a in objects if a["cls"] in ("RectLight","PointLight","SpotLight")]
    for a in imported:
        world.items.append(local_light(len(world.items)+1,a,key))

    lamps = source_data(Path(__file__).parent, "lights.json")
    for lamp in lamps["lights"]:
        yaw,pitch=camera([0]*3, lamp.get("direction",[0,0,1]),50)[3:5]
        world.items.append(actor(len(world.items)+1,15,lamp["p"],np.degrees([pitch,-yaw,0]),
                          [lamp.get("outer",1),1,1],np.sqrt(lamp["color"]),
                          260 if "direction" in lamp else 4,lamp["power"],lamp["range"]))
    world.write(output/"stage.scw")
    pack=dict(version=1,materials=materials,instances=instances,decals=decals,wetness=wetness,
              layers=[{k:"materials/"+x[k] for k in "abc"} for x in layers],
              images=["materials/"+x["file"] for x in ordered_layers(index["decalLayers"])],
              lightmaps=["bake/atlas.webp"] if atlas else [])
    if local:
        pack["lightmaps"].append("bake/local.webp")
    meta=dict(title="Lower Sector",cameras=world.cameras,source="Original scene by Michael Altuna · CC0",sun=sun.tolist(),
              sourceSunIlluminance=source_sun_illuminance(directional["settings"]),emissionGain=gain,
              skyTint=light_tint(sky),solarTint=light_tint(directional["settings"],normalize=True),
              lightGain=key,importedLights=len(imported),rectLights=sum(a["cls"]=="RectLight" for a in imported),
              glassFallback=opaque_panes,
              notes="MA_Mod03, rebuilt for Schwartz. The original city layout and artwork are shown here with new lighting, rain, a wet street and a camera tour.",
              meshes=len(counts),actors=len(per_actor),triangles=sum(counts.values()),slots=len(world.meshes),
              lights=len(world.items)-len(per_actor),decals=len(decals),baked=len(atlas),maxBoundsError=max_error)
    (output/"bounce.bin").write_bytes(cook_bounce(src, pack))
    meta["radiance"] = dict(file="bounce.bin", center=[-4,6.75,7], spacing=1.25)
    meta["streams"] = ["bounce.bin"]
    for name,data in [("pack",pack),("meta",meta),("actors",per_actor)]:
        (output/(name+".json")).write_text(json.dumps(data,separators=(",",":"),allow_nan=False))
    print(meta)
    print("Maximum decal references",max(len(i["refs"]) for i in instances),
          "referenced decals",len(set(d for i in instances for d in i["refs"])))
    if max_error>.003:
        raise ValueError("Check transformed actor bounds")


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("source",type=Path)
    p.add_argument("output",type=Path)
    p.add_argument("--wetness",type=float,default=.87)
    p.add_argument("--key",type=float,default=325.)
    p.add_argument("--gain",type=float,default=37.)
    p.add_argument("--power",type=float,default=4.5)
    opts=p.parse_args()
    cook(opts.source,opts.output,opts.wetness,opts.key,opts.gain,opts.power)
