"""Cook Poly Haven's original Namaqualand UE Showcase map."""
from pathlib import Path
import math
import argparse
import sys
import numpy as np
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"tools"))
from foliage_lod import thin_leaves
from surface_cook import World, camera, direction
from landscape_cook import (load, setup_cameras, prepare_layers, DetailWriter, environment,
                            landscape, painted_mesh, placements, save_stage)


def cook(src,out):
    out.mkdir(exist_ok=True,parents=True)
    lab=src/"lab"
    source=load(lab/"scene.json")
    materials=load(src/"materials/index.json")
    catalog=load(lab/"lod_report.json")
    assets=source["meshes"]
    world=World()
    pack=prepare_layers(materials,src/"materials")
    sun=-direction(next(a for a in source["actors"] if a["cls"]=="DirectionalLight")["forward"])
    yaw,el=camera([0]*3,sun,50.)[3:5]
    world.settings[2:20]=[math.degrees(yaw),math.degrees(el),6.1,1.,.84,.0085,30.,0.,.5,.9,
                          -.12,1.065,1.02,.16,.35,1.11,.76,.34]
    world.settings[28:32]=[.74,.94,0.,.28]
    labels=setup_cameras(world,source)
    writer=DetailWriter(out)
    models={name:i for i,name in enumerate(catalog)}
    rows,static=placements(src,source,models)
    if (static,len(rows))!=(1025,34714):
        raise ValueError(f"Unexpected layout: {static} static and {len(rows)} total")
    # One deliberately flattened cliff in the original project.
    rows[:,11:14][rows[:,11:14]==0]=.001
    palette=materials["materials"]
    ambient=src/"bake/sky.f32"
    if ambient.is_file():
        sky=np.fromfile(ambient,"<f4")
        if len(sky)!=len(rows):
            raise ValueError("Placement atlas does not match the scene")
        rows[:,15]=np.clip(.28+.72*sky,.26,1.)
    else:
        rows[:,15]=.97
    choices=[]
    for name,i in models.items():
        record=assets[name]
        mats=[palette[k.split("/")[-1]] for k in record["materials"]]
        levels=[k for k in ("hero_indexed","lod/0","lod/1","lod/2","lod/3")
                if catalog[name].get(k,{}).get("usable",False)]
        a,b,c=levels[0],levels[1],levels[-1]
        if a=="hero_indexed" and "lod/1" in levels:
            c="lod/2" if "lod/2" in levels else "lod/1"
        choices.append((record["name"],mats,(c,b,a)))
        mask=rows[:,0]==i
        radius=np.linalg.norm(direction(record["bounds"][1])*.01*rows[mask,11:14],axis=1)
        high=np.maximum(1.3,np.minimum(12.,radius*5.2))
        med=np.maximum(4.5,np.minimum(38.,radius*13.))
        far=np.clip(radius*95.,19.,480.)
        if "cliff" in name:
            far[:]=900.
        if "flower" in name:
            far=np.minimum(far,31.)
        rows[mask,1:4]=np.column_stack((high,med,np.maximum(med,far)))
    def meshes(tier):
        for i,(name,indices,levels) in enumerate(choices):
            if tier and levels[tier]==levels[tier-1]:
                continue
            v,ix=painted_mesh(lab/levels[tier]/(name+".glb"),indices,materials["layers"])
            if tier==0 and indices[0]>=23:
                goal=450 if "flower" in name else 810
                if "searsia" in name or "heliophila" in name:
                    goal=2050
                v,ix=thin_leaves(v,ix,goal)
            yield i,(v,ix)
    for i,mesh in meshes(0):
        world.meshes[i]=(i+100,*mesh)
    writer.write(1,meshes(1))
    writer.write(2,meshes(2))
    t=lab/"terrain"
    shape=(631,505)
    height=np.fromfile(t/"edit_0.r16","<u2").reshape(shape)
    names=["Gravelly_Sand","Sandy_Gravel","Rock_Face","Tiger_Rock"]
    bands=[np.fromfile(t/f"edit_0_{n}.r8","u1").reshape(shape) for n in names]
    landscape(world,pack,height,bands,.25,[-63.,-94.5],1.,[-63.,-63.],[.12,.16,.16,.16],
              src,out,lightmap="bake/atlas.webp")
    environment(pack,src,out,sun,strength=.68,saturation=1.15)
    meta=dict(title="Namaqualand",source="Original scene and scans by Poly Haven · CC0",
              notes="The Northern Cape in bloom. This port uses the original terrain and planting layout, distance-based geometry and a captured HDR sky.",
              cameraNames=labels,sun=sun.tolist(),staticActors=static,foliage=len(rows)-static)
    save_stage(world,out,pack,meta,writer,rows)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source",type=Path)
    cli.add_argument("output",type=Path)
    args=cli.parse_args()
    cook(args.source.resolve(),args.output.resolve())
