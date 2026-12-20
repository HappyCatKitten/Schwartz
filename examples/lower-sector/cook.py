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


def projection(a):
    # Convert world metres to normalized local decal volume. In the source
    # projector, X is depth. The texture advances along local Z then Y.
    # Convert this to the engine projector's right and up conventions.
    mat = Rotation.from_quat(a["q"]).as_matrix().T[:,[0,2,1]]
    mat = mat/(.01*np.asarray(a["size"])*np.asarray(a["s"]))[:,None]
    mat = np.stack((mat[0],mat[2],-mat[1]))
    return np.column_stack((mat,-mat@point(a["p"])))


def cook(src, output, wetness, key, gain, power):
    scene = source_data(src,"lab/scene.json")
    lens = source_data(src,"lab/cameras.json")
    index = source_data(src,"materials/index.json")
    atlas = source_data(src,"bake/atlas.json") if (src/"bake/atlas.webp").is_file() else {}
    local = bool(atlas) and (src/"bake/local.webp").is_file()
    output.mkdir(exist_ok=True,parents=True)
    world = World()
    slots, materials, instances = {}, [], []
    for layer in index["layers"]:
        i = len(materials)
        slots[layer["material"]] = i
        flags = (2 if layer["hasMask"] else 0) | (16 if i in (0,18) else 0)
        materials.append([1,1,1,i, 1,1,1,layer["emissionGain"]*gain, flags,0,*layer["uvScale"]])
    for name,special in index["special"].items():
        slots[name] = len(materials)
        mode = 8 if "sineHz" in special else 0
        materials.append([*special["color"],-1, 0,special["roughness"],special["metallic"],
                          special["emissionGain"]*gain,mode,0,1,1])
    objects = [a for a in scene["actors"] if a["visible"]]
    sun = -direction(next(a for a in objects if a["cls"]=="DirectionalLight")["forward"])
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

    decals = []
    boxes = []
    projectors = sorted((a for a in objects if a["cls"]=="DecalActor"),key=lambda a:a["order"])
    for a in projectors:
        params = index["decals"][a["material"].split("/")[-1]]
        rough = -1 if params["roughnessFromRed"] else params["roughness"]
        mat = projection(a)
        boxes.append(mat)
        decals.append([*mat.flatten(),*params["tint"],params["layer"],
                       *(np.array(params["emission"])*gain),rough,0,0,0,0])
    boxes = np.asarray(boxes)
    counts = collections.Counter()
    max_error = 0.
    per_actor = []
    for a in objects:
        if a["cls"] != "StaticMeshActor" or not a["mesh"]:
            continue
        model = scene["meshes"][a["mesh"]]["name"]
        if model=="SM_SkySphere":
            continue
        material = a["materials"][0].split("/")[-1]
        variant = index["instances"].get(material)
        slot = variant["layer"] if variant else slots[material]
        paint = variant["paintColor"] if variant else [1,1,1]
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
        world.items.append(actor(i,kind,world_pos,angles,scale,paint,flags=0 if a["cast_shadow"] else 4))
        local_center,local_extent = map(point,scene["meshes"][a["mesh"]]["bounds"])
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
    for a in objects:
        if a["cls"] not in ("RectLight","PointLight","SpotLight"):
            continue
        light = a["settings"]
        rgb = np.array(light["light_color"][:3])/255.
        angle = light.get("outer_cone_angle",85.)
        flags = 4
        if a["cls"]!="PointLight":
            flags |= 256
        yaw,pitch = camera([0]*3,direction(a["forward"]),60.)[3:5]
        energy = min(250.,light["intensity"]*key)
        if a["cls"]=="RectLight":
            energy *= .7
        world.items.append(actor(len(world.items)+1,15,point(a["p"]),np.degrees([pitch,-yaw,0]),
                           [angle,1,1],rgb,flags,energy,light["attenuation_radius"]*.01))

    lamps = source_data(Path(__file__).parent, "lights.json")
    for lamp in lamps["lights"]:
        yaw,pitch=camera([0]*3, lamp.get("direction",[0,0,1]),50)[3:5]
        world.items.append(actor(len(world.items)+1,15,lamp["p"],np.degrees([pitch,-yaw,0]),
                          [lamp.get("outer",1),1,1],np.sqrt(lamp["color"]),
                          260 if "direction" in lamp else 4,lamp["power"],lamp["range"]))
    world.write(output/"stage.scw")
    pack=dict(version=1,materials=materials,instances=instances,decals=decals,wetness=wetness,
              layers=[{k:"materials/"+x[k] for k in "abc"} for x in index["layers"]],
              images=["materials/"+x["file"] for x in index["decalLayers"]],
              lightmaps=["bake/atlas.webp"] if atlas else [])
    if local:
        pack["lightmaps"].append("bake/local.webp")
    meta=dict(title="Lower Sector",cameras=world.cameras,source="Original scene by Michael Altuna · CC0",sun=sun.tolist(),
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
