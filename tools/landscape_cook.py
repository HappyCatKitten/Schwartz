"""Cook UE height and paint exports and linear HDR lighting for the browser."""
import json
import math
from pathlib import Path
import cv2
import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation
from surface_cook import (World, actor, camera, direction, glb_primitives, normalize,
                          point, rotation, vertices)


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path, obj):
    path.write_text(json.dumps(obj,allow_nan=False,separators=(",",":")))


def setup_cameras(world, scene):
    cameras=[]
    for a in scene["actors"]:
        if "CameraActor" in a["cls"]:
            setting=a["settings"]
            hfov=setting.get("field_of_view",75.)
            if not isinstance(hfov,(int,float)) or not 1<hfov<174:
                hfov=75.
            vfov=2*math.degrees(math.atan(math.tan(math.radians(hfov)/2)/setting.get("aspect_ratio",16/9)))
            cameras.append((a["label"],camera(point(a["p"]),direction(a["forward"]),vfov)))
    if not cameras:
        raise ValueError("No cinema actors")
    cameras.sort()
    world.cameras=[pose for _,pose in cameras]
    return [label for label,_ in cameras]


def painted_mesh(path, slots, layers):
    all_v,all_i=[],[]
    offset=0
    for attr,inds,material in glb_primitives(path):
        layer=slots[material]
        v,i=vertices(attr,inds,layer)
        # A local wind lever is stored where rigid actors keep lightmap UVs.
        # The shadow pass reads exactly the same deformation.
        v[:,8:10]=0.
        if layers[layer].get("hasCutout"):
            v[:,9]=np.clip(v[:,1],0.,2.5)*.032
        all_v.append(v)
        all_i.append(i+offset)
        offset+=len(v)
    return np.concatenate(all_v),np.concatenate(all_i)


LEAF, FLOWER, TRANSLUCENCY_MASK = 128, 256, 512


def plant_flags(layer):
    """Identify foliage by its authored transmission channel.

    The pinnace sails are masked and double-sided too. The trunk, bark and
    fallen dry leaves have neither a translucency mask nor a subsurface map.
    """
    if not (layer.get("hasCutout") and layer.get("twoSided")):
        return 0
    if layer.get("hasSubsurface"):
        return LEAF
    if layer.get("subsurfaceGain",0)>0:
        # A flower atlas includes green stems and petal islands. Keep the
        # original per-texel transmission and tint masks to distinguish them.
        return (FLOWER if layer["name"].startswith("flower_") else LEAF) | TRANSLUCENCY_MASK
    return 0


def coverage_scales(alpha, cutoff):
    """Fit each hardware box mip independently to the original masked area.

    A threshold on texel centres alone misses small islands between them.
    Estimate visible area at subtexel positions with bilinear filtering and
    repeat addressing, like the browser's array sampler. The last 1x1 level
    cannot represent partial occupancy and retains its actual area average.
    """
    if not 0<cutoff<1:
        raise ValueError("Invalid foliage alpha cutoff")
    a=np.asarray(alpha,dtype=np.float32)/255.
    coverage=float(np.mean(a>=cutoff))
    scales=[1.]
    while max(a.shape)>1:
        h,w=(max(1,n//2) for n in a.shape)
        a=cv2.resize(a,(w,h),interpolation=cv2.INTER_AREA)
        scale=1.
        if max(h,w)>1 and 0.<coverage<1.:
            taps=8 if max(h,w)<=64 else 2
            samples=cv2.resize(np.pad(a,1,mode="wrap"),None,fx=taps,fy=taps,
                               interpolation=cv2.INTER_LINEAR)[taps:-taps,taps:-taps].ravel()
            rank=min(len(samples)-1,round((1.-coverage)*len(samples)))
            samples.partition(rank)
            pivot=float(samples[rank])
            if pivot>0:
                # Limit magnification of isolated low alpha compression noise.
                scale=round(float(np.clip(cutoff/pivot,.25,4.)),5)
        scales.append(scale)
    return scales


def plant_layer(record, layer, modes, materials):
    if modes & TRANSLUCENCY_MASK:
        record["transmission"]=[layer.get("subsurfacePower",1.),layer["subsurfaceGain"]]
    # Compact exports use a separately resampled alpha plane, so measure
    # both images. Only a few scalars per level go in the page metadata.
    curves={}
    for folder in (materials,materials/"compact"):
        path=folder/layer["c"]
        if folder!=materials and not path.is_file():
            continue
        with Image.open(path) as image:
            key=f"{image.width}x{image.height}"
            if key not in curves:
                alpha=np.asarray(image.convert("RGBA").getchannel("A"))
                curves[key]=coverage_scales(alpha,layer.get("alphaCutoff",.3333))
    record["coverage"]=curves


def prepare_layers(index, directory):
    materials,layers=[],[]
    for m in index["layers"]:
        if m["index"]!=len(materials):
            raise ValueError("Texture array order mismatch")
        flags=(1 if m.get("hasCutout") else 0)|((4 if m.get("hasCutout") else 64) if m.get("twoSided") else 0)
        modes=plant_flags(m)
        materials.append([1,1,1,m["index"],1.,1.,1.,m.get("emissionGain",0.),
                          flags | modes,m.get("alphaCutoff",.3333),*m.get("uvScale",[1,1])])
        layer={k:"materials/"+m[k] for k in "abc"}
        if modes:
            plant_layer(layer,m,modes,directory)
        layers.append(layer)
    return dict(version=1,materials=materials,layers=layers,instances=[],decals=[],images=[],lightmaps=[])


def landscape(world, pack, height, paint, spacing, origin, offset, uv_origin, scales,
              src, out, *, stride=1, lightmap=None, shore=None):
    """Metric XZ grid. Both triangles share the low-low to high-high diagonal."""
    h,w=height.shape
    if len(scales) not in (4,5) or len(paint)!=len(scales):
        raise ValueError("Expected four or five texture weights")
    dest=out/"weights.webp"
    weights=np.stack(paint,axis=2).astype(float)
    weights/=np.maximum(1.,weights.sum(2,keepdims=True))
    rgb=np.round(weights[:,:,:4]*255.).astype("uint8")
    # Keep a non-zero alpha so browser image decoders preserve the RGB
    # bytes in texels where the fourth material isn't used.
    rgb[:,:,3]=np.maximum(1,rgb[:,:,3])
    Image.fromarray(rgb).save(dest,"WEBP",lossless=True,method=5,exact=True)
    pack.setdefault("auxiliary",[]).append(str(dest.relative_to(src)))
    material=len(pack["materials"])
    pack["materials"].append([1.,1.,1.,-1.,1.,1.,0.,0.,32,0.,1.,1.])
    pack["groundScales"]=scales
    j=np.unique(np.r_[np.arange(0,h,stride),h-1])
    i=np.unique(np.r_[np.arange(0,w,stride),w-1])
    x,z=np.meshgrid(i,j)
    y=(height[np.ix_(j,i)].astype(float)-32768.)*(spacing/128.)+offset
    p=np.stack((origin[0]+x*spacing,y,origin[1]+z*spacing),axis=2)
    dz,dx=np.gradient(p,axis=(0,1))
    normal=normalize(np.cross(dz,dx))
    uv=np.stack((p[:,:,0]-uv_origin[0],p[:,:,2]-uv_origin[1]),axis=2)
    atlas=np.stack((x/(w-1),z/(h-1)),axis=2)
    attrs={"POSITION":p.reshape(-1,3),"NORMAL":normal.reshape(-1,3),"TEXCOORD_0":uv.reshape(-1,2),
           "TEXCOORD_1":atlas.reshape(-1,2),
           "TANGENT":np.column_stack((normalize(dx.reshape(-1,3)),np.ones(x.size)))}
    col=len(i)
    cell=(np.arange(len(j)-1)[:,None]*col+np.arange(col-1)).reshape(-1,1)
    tris=cell+[0,col,col+1, 0,col+1,1]
    if shore is not None:
        # Keep every sample along the waterline and a coarser bed at depth.
        # A single triangulation avoids gaps at the resolution boundaries.
        from scipy.spatial import Delaunay
        if stride!=1:
            raise ValueError("An adaptive shoreline needs the original grid")
        keep=((x%8==0)&(z%8==0)) | ((y>shore-5)&(x%2==0)&(z%2==0))
        keep|=(np.abs(y-shore)<1.6)
        for key in attrs:
            attrs[key]=attrs[key][keep.ravel()]
        planar=attrs["POSITION"][:,[0,2]]
        tris=Delaunay(planar).simplices[:,::-1]
    kind,_,_=world.mesh("ground",lambda:vertices(attrs,tris.reshape(-1,3),material,tangent_sign=1))
    aid=len(world.items)+1
    world.items.append(actor(aid,kind,[0,0,0]))
    if lightmap and (src/lightmap).exists():
        pack["instances"].append(dict(id=aid,rect=[0,0,1,1],map=len(pack["lightmaps"])))
        pack["lightmaps"].append(lightmap)


def environment(pack,src,out,sun,*,strength=1.,saturation=1.):
    """Store log RGB with the sun suppressed, using an analytic disk at runtime."""
    lighting=load(src/"materials/lighting.json")
    path=src/"materials"/lighting["file"]
    sky=cv2.imread(str(path),cv2.IMREAD_UNCHANGED)
    if sky is None or sky.ndim!=3:
        raise ValueError(f"Missing environment {path}")
    sky=cv2.cvtColor(sky,cv2.COLOR_BGR2RGB)
    # The optical disk itself is rendered procedurally and casts shadows.
    sky=np.clip(sky,0.,80.)
    encoded=np.clip(np.log2(1.+8.*sky)*25.5+.5,0,255).astype("uint8")
    file=out/"sky.webp"
    Image.fromarray(encoded).save(file,"WEBP",quality=96,method=5)
    pack.setdefault("auxiliary",[]).insert(0,str(file.relative_to(src)))
    ref=lighting["sun"]["direction"]
    spin=math.atan2(ref[2],ref[0])-math.atan2(sun[2],sun[0])
    pack["environment"]=dict(spin=spin,strength=strength,saturation=saturation,sh=lighting["ambient"],
                             solarY=ref[1])


class DetailWriter:
    """Break optional mesh tiers into independent, bounded SCWORLD files."""
    def __init__(self,out):
        self.out=out
        self.chunks=[]
    def write(self,tier,pairs):
        part=World()
        part.cameras=[[0.,0.,0.,0.,0.,55.]]
        size=204
        def flush():
            if not part.meshes:
                return
            start=next(iter(part.meshes))
            name=f"tier{tier}_{start}.scw"
            part.write(self.out/name)
            self.chunks.append(dict(file=name,tier=tier,first=start))
            part.meshes.clear()
        for slot,(v,i) in pairs:
            length=v.nbytes+i.nbytes+8
            if part.meshes and (slot!=next(reversed(part.meshes))+1 or size+length>27*1024**2):
                flush()
                size=204
            part.meshes[slot]=(slot+100,v,i)
            size+=length
        flush()


def placements(src,scene,models):
    """Static-mesh actors followed by instanced foliage in original file order."""
    rows=[]
    for a in scene["actors"]:
        if a["cls"]=="StaticMeshActor" and a.get("visible",True) and a["mesh"] in models:
            rows.append([models[a["mesh"]],*a["p"],*a["q"],*a["s"]])
    static=len(rows)
    batch=[np.array(rows,dtype=float).reshape(-1,11)]
    if scene.get("instances"):
        data=np.fromfile(src/"lab/instances.bin",dtype="<f4").reshape(-1,10)
        for group in sorted(scene["instances"],key=lambda g:g["byte_offset"]):
            if not group["count"] or not group.get("visible",True) or group["mesh"] not in models:
                continue
            start=group["byte_offset"]//40
            transforms=data[start:start+group["count"]]
            batch.append(np.column_stack((np.full(len(transforms),models[group["mesh"]]),transforms)))
    source=np.concatenate(batch)
    rows=np.zeros((len(source),16),dtype="<f4")
    rows[:,0]=source[:,0]
    rows[:,4:7]=source[:,[1,3,2]]*.01
    rows[:,7:11]=Rotation.from_quat(source[:,[4,6,5,7]]*[-1.,-1.,-1.,1.]).as_quat()
    rows[:,11:14]=source[:,[8,10,9]]
    rows[:,14:]=1.
    return rows,static


def save_stage(world,out,pack,meta,writer,rows):
    world.write(out/"stage.scw")
    rows.tofile(out/"field.bin")
    meta.update(streams=["field.bin"],detail=writer.chunks,
                cameras=world.cameras,placements=len(rows),meshSlots=len(world.meshes))
    dump(out/"meta.json",meta)
    dump(out/"pack.json",pack)
    print(meta["title"],len(rows),"instances,",len(world.meshes),"meshes,",len(writer.chunks),"detail chunks")
