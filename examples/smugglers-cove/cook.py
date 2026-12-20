"""Cook Poly Haven's UE 5.5 Smugglers Cove map as a Schwartz stage."""
import argparse
import math
from pathlib import Path
import sys
import numpy as np
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"tools"))
from surface_cook import World, camera, direction
from far import simplify
from landscape_cook import (load, setup_cameras, prepare_layers, DetailWriter, environment,
                            landscape, painted_mesh, placements, save_stage)


def cook(src,out):
    out.mkdir(exist_ok=True,parents=True)
    lab=src/"lab"
    source=load(lab/"scene.json")
    materials=load(src/"materials/index.json")
    assets=source["meshes"]
    world=World()
    pack=prepare_layers(materials,src/"materials")
    sun=-direction(next(a for a in source["actors"] if a["cls"]=="DirectionalLight")["forward"])
    yaw,el=camera([0]*3,sun,50.)[3:5]
    tide=source["water"]["z"]*.01
    world.settings[2:20]=[math.degrees(yaw),math.degrees(el),6.8,1.,1.,.00155,83.,tide,1.,.88,
                          -.12,1.08,1.12,.138,.26,1.16,.83,.31]
    world.settings[28:35]=[.5,.4,0.,.26,.044,.39,.455]
    world.settings[38]=3.
    labels=setup_cameras(world,source)
    writer=DetailWriter(out)
    art=[key for key in assets if key.startswith("/Game/")]
    models={name:i for i,name in enumerate(art)}
    rows,static=placements(src,source,models)
    if (static,len(rows))!=(164,627):
        raise ValueError(f"Unexpected layout: {static} static and {len(rows)} total")
    rows[:,11:14][rows[:,11:14]==0]=.001
    palette=materials["materials"]
    ambient=src/"bake/sky.f32"
    if ambient.is_file():
        sky=np.fromfile(ambient,"<f4")
        if len(sky)!=len(rows):
            raise ValueError("Placement atlas does not match the scene")
        rows[:,15]=np.clip(.54+.46*sky,.52,1.)
    else:
        rows[:,15]=.97

    nearby=load(lab/"near.json") if (lab/"near.json").is_file() else {}
    extras=[[],[]]
    for name,i in models.items():
        record=assets[name]
        # Some UE fallback meshes retain only a subset of the material
        # sections. The glTF exporter renumbers those sections from zero.
        dense=record.get("dense")
        variant=dense or record
        path=dense["glb"] if dense else "glb/"+record["name"]+".glb"
        indices=[palette[m.split("/")[-1]] for m in variant["primitive_materials"]]
        v,ix=painted_mesh(lab/path,indices,materials["layers"])
        # Rigging is only 1–3 cm across. Give fine wires a coverage
        # floor at long range, without thickening the projected hull.
        v[np.isin(v[:,11],[32+6,32+12]),8]=.48
        coarse=simplify(record["name"],v,ix,0)
        world.meshes[i]=(i+100,*coarse)
        if name in nearby:
            # Keep the UE fallback at intermediate range and reserve the
            # high-resolution scans for the closest view.
            item=nearby[name]
            indices=[palette[m.split("/")[-1]] for m in item["primitive_materials"]]
            extras[0].append((i,(v,ix)))
            extras[1].append((i,painted_mesh(lab/item["glb"],indices,materials["layers"])))
        elif len(coarse[1])<len(ix):
            medium=simplify(record["name"],v,ix,1)
            extras[0].append((i,medium))
            if len(medium[1])<len(ix):
                extras[1].append((i,(v,ix)))
        mask=rows[:,0]==i
        radius=np.linalg.norm(direction(record["bounds"][1])*.01*rows[mask,11:14],axis=1)
        high=np.clip(radius*4.9,5.,78.)
        med=np.clip(radius*12.,13.,225.)
        if name in nearby:
            high=np.clip(radius*6.7,30.,170. if name.endswith("_cliff_04") else 141.)
            med=np.maximum(high*1.6,med)
        if "island_tree" in name or "shrub" in name:
            high=np.minimum(46.,high)
            med=np.minimum(126.,med)
        far=np.clip(radius*150.,58.,1800.)
        rows[mask,1:4]=np.column_stack((high,med,np.maximum(med,far)))
    for tier,entries in enumerate(extras,1):
        writer.write(tier,entries)
    t=lab/"terrain"
    shape=(1017,1017)
    height=np.fromfile(t/"merged.r16","<u2").reshape(shape)
    names=["coast","sand","cliff","ocean","grass"]
    bands=[np.fromfile(t/f"merged_{n}.r8","u1").reshape(shape) for n in names]
    landscape(world,pack,height,bands,1.,[-508.,-508.],1.,[-508.,-508.],
              [1/22,1/20,1/21,1/30,1/40],src,out,shore=tide,lightmap="bake/atlas.webp")
    if (src/"bake/water.webp").is_file():
        pack["sea"]=dict(layer=len(pack["lightmaps"]),origin=[-508.,-508.],size=1016.)
        pack["lightmaps"].append("bake/water.webp")
    environment(pack,src,out,sun,strength=.72,saturation=1.1)
    meta=dict(title="Smuggler’s Cove",source="Original scene and scans by Poly Haven · CC0",
              notes="The original island, forts and fleet. Schwartz renders the sea, reflections, atmosphere and sky.",
              cameraNames=labels,sun=sun.tolist(),staticActors=static,foliage=len(rows)-static)
    save_stage(world,out,pack,meta,writer,rows)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source",type=Path)
    cli.add_argument("output",type=Path)
    args=cli.parse_args()
    cook(args.source.resolve(),args.output.resolve())
