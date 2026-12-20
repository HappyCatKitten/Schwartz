"""Calibrated 3D surfaces for local MatrixCity research. No Unreal asset packages.
Depth arrives in centimetres along the optical axis. Poses are camera-to-world.
Only the supplied measurement views contribute surfaces. The test camera supplies
its intrinsics and pose, never its colour or depth, for a held-out comparison.
"""
import json, struct, os, math
from pathlib import Path
import numpy as np
from PIL import Image
import OpenEXR
from scipy.spatial import Delaunay
from scipy.ndimage import maximum_filter, minimum_filter

# Rotate the right-handed camera dataset from Z up to the Y up renderer.
BASIS = np.array([[1.,0.,0.],[0.,0.,1.],[0.,-1.,0.]])
def pose(folder, i, w, h):
    source = json.loads((Path(folder)/"transforms.json").read_text())
    row = next(r for r in source["frames"] if int(r["frame_index"])==i)
    p = np.array(row["rot_mat"], dtype=float)
    R = BASIS @ (100*p[:3,:3])
    if not np.allclose(R.T@R, np.eye(3),atol=2.e-5) or abs(np.linalg.det(R)-1)>2.e-5:
        raise ValueError("Unexpected coordinate scale")
    if abs(R[1,0])>1.e-4: raise ValueError("Reference camera has nonzero roll")
    t = BASIS @ p[:3,3]
    f = .5*w/math.tan(.5*source["camera_angle_x"])
    return R,t,f

def measurement(folder,i):
    stem=Path(folder)/f"{i:04d}"
    z=OpenEXR.File(str(stem)+".exr",separate_channels=True).channels()["R"].pixels.astype(np.float32)*.01
    h,w=z.shape
    with Image.open(str(stem)+".png") as im:
        if im.size!=(w,h):raise ValueError("Colour and depth size mismatch")
    R,t,f=pose(folder,i,w,h)
    return z,R,t,f

def continuous_spans(z,x,y,tri,dp,span,keep,step,far,street):
    # The reciprocal of optical depth is affine over a projected plane.
    # Retain oblique façades where measured interior samples confirm this
    # relation, even when the absolute depth gradient is high. Never bridge
    # an unobserved background or classify the distant shell as architecture.
    test=(~keep)&(span>=2)&(span<=step*1.65)&(np.ptp(dp,axis=1)<np.min(dp,axis=1)*(.38 if street else .13))
    j=np.flatnonzero(test)
    if not len(j):return keep
    pts=tri[j]
    h,w=z.shape
    valid=~far[y[pts],x[pts]].any(1)
    invd=1/dp[j]
    for weights in [(1/3,1/3,1/3),(.50,.50,0.),(0.,.50,.50),(.50,0.,.50),
                    (.70,.15,.15),(.15,.70,.15),(.15,.15,.70)]:
        u=x[pts]@weights
        v=y[pts]@weights
        ui=np.clip(u.astype(int),0,w-2)
        vi=np.clip(v.astype(int),0,h-2)
        du=u-ui;dv=v-vi
        estimate=(1-dv)*((1-du)/z[vi,ui]+du/z[vi,ui+1])+dv*((1-du)/z[vi+1,ui]+du/z[vi+1,ui+1])
        depth=1/(invd@weights)
        valid&=np.abs(estimate*depth-1)<(.009 if street else .002)
    keep[j[valid]]=True
    return keep

def surface(folder,i,origin,step,extra,other=None,prior=(),sensor=None,fringe=None):
    z,R,t,f=measurement(folder,i)
    h,w=z.shape
    dist=np.isfinite(z)&(z>.15)
    far = (z >= 655.03) if 'high_block' not in str(folder) else np.zeros(z.shape,bool)
    # Treat saturated street readings as a separate distant shell, never as
    # measured architecture. Do not join triangles across the saturation edge.
    valid = dist
    if np.any(far):z=np.where(far,800.,z)
    street = 'high_block' not in str(folder)
    # Keep samples on both sides of geometric silhouettes. Interior planes can
    # be represented by much larger triangles without losing texture detail.
    yy,xx=np.ogrid[:h,:w]
    pick=((yy%step==0)|(yy==h-1))&((xx%step==0)|(xx==w-1))
    depth=np.where(valid,z,5000.)
    edge=(maximum_filter(depth,3)-minimum_filter(depth,3)) > depth*extra
    eadd=np.nonzero(edge&valid&~pick)
    if len(eadd[0])>120000:
        sub=math.ceil(len(eadd[0])/120000)
        eadd=tuple(v[::sub] for v in eadd)
    pick[eadd]=True
    pick &= valid
    y,x=np.nonzero(pick)
    uv=np.column_stack(((x+.5)/w,(y+.5)/h))
    rays=np.column_stack(((x+.5-w*.5)/f,(h*.5-y-.5)/f,-np.ones(len(x))))
    Z=z[y,x].astype(float)
    xyz=(rays*Z[:,None])@R.T+(t-origin)
    tri=Delaunay(np.column_stack((x,y))).simplices[:,[0,2,1]]
    dp=Z[tri]
    pixel=np.column_stack((x,y))
    span=np.ptp(pixel[tri],axis=1).max(axis=1)
    # Reject long spans over the sky and triangles that bridge occlusions.
    threshold=np.maximum(0.005,span/f*3.0)
    threshold+=.005 if 'high_block' in str(folder) else .035
    keep=(np.ptp(dp,axis=1) < np.min(dp,axis=1)*threshold)&(span<=step*1.65)
    a=np.rint(x[tri].mean(axis=1)).astype(int)
    b=np.rint(y[tri].mean(axis=1)).astype(int)
    keep &= valid[b,a] & (np.abs(z[b,a]-dp.mean(axis=1))<np.maximum(.05,np.min(dp,axis=1)*threshold))
    if sensor is not None:
        keep=continuous_spans(z,x,y,tri,dp,span,keep,step,far,street)
    if street:
        # A sloping image-space road can have large relative depth jumps even
        # across consecutive pixels. Recover it in height space. Never join
        # throughout the horizon or an object silhouette.
        heights=xyz[tri,1]+origin[1]
        plane=(np.ptp(heights,axis=1)<.23)&(np.max(heights,axis=1)<1.9)&(np.min(heights,axis=1)>-.1)
        midheight=(h*.5-b-.5)*z[b,a]/f + t[1]
        keep |= plane & (span<=step*1.65) & (np.ptp(dp,axis=1)<np.min(dp,axis=1)*.55) & (np.abs(midheight-heights.mean(axis=1))<.2) & (np.max(dp,axis=1)<640)
        sky=far[y,x][tri]
        keep &= (sky.all(1) & far[b,a])|(~sky.any(1) & ~far[b,a])
    tri=tri[keep]
    # The second source adds disocclusions. Drop redundant triangles behind
    # the first sample where its depth agrees and its neighbours are smooth.
    if other is not None:
        z2,r2,t2,f2=other
        q=(xyz+origin-t2)@r2
        d=-q[:,2]
        sx=np.rint(q[:,0]*f2/np.maximum(d,.1)+w*.5-.5).astype(int)
        sy=np.rint(-q[:,1]*f2/np.maximum(d,.1)+h*.5-.5).astype(int)
        inside=(sx>=3)&(sy>=3)&(sx<w-3)&(sy<h-3)&(d>0)
        np.clip(sx,0,w-1,out=sx)
        np.clip(sy,0,h-1,out=sy)
        gradient=maximum_filter(z2,7)-minimum_filter(z2,7)
        match=inside&(np.abs(z2[sy,sx]-d)<d*.003)&(gradient[sy,sx]<d*.006)
        tri=tri[~match[tri].all(1)]
    if sensor is not None:
        # Keep a generous 3D inspection region around the comparison camera.
        # This cuts unseen geometry without trimming any of the test pixels.
        view, focal=sensor
        projected=xyz@view
        Zc=-projected[:,2]
        guard=3.0 if street else 50.
        visible=(Zc>0)&(np.abs(projected[:,0])<Zc*w*.62/focal+guard)&(np.abs(projected[:,1])<Zc*h*.62/focal+guard)
        tri=tri[visible[tri].any(1)]
    if (street or sensor is not None) and prior:
        # Keep the texture of the closest source frame in regions it already
        # covers. The other views only supply missing or occluded surfaces.
        # Test correspondence in 3D with a bilinear inverse-depth sampler.
        for camera,j in prior:
            z2,r2,t2,f2=measurement(camera,j)
            q=(xyz+origin-t2)@r2
            d=-q[:,2]
            u=q[:,0]*f2/np.maximum(d,.1)+w*.5-.5
            v=-q[:,1]*f2/np.maximum(d,.1)+h*.5-.5
            inside=(u>=1)&(v>=1)&(u<=w-2)&(v<=h-2)&(d>.1)
            sx=np.clip(np.floor(u).astype(int),0,w-2)
            sy=np.clip(np.floor(v).astype(int),0,h-2)
            dx=np.clip(u-sx,0,1)
            dy=np.clip(v-sy,0,1)
            a,b,c,g=[z2[sy+y0,sx+x0] for x0,y0 in ((0,0),(1,0),(0,1),(1,1))]
            estimate=1/((1-dy)*((1-dx)/a+dx/b)+dy*((1-dx)/c+dx/g))
            if street:
                ok=(np.abs(estimate-d)<np.maximum(.05,d*.012)) & (estimate<655.03) & (Z<790)
                ok|=(estimate>=655.03)&(Z>790)
            else:
                ok=(np.abs(estimate-d)<np.maximum(.12,d*.001))
                # Keep small patches on complex silhouettes from both sides.
                if len(prior)==1:
                    ok &= (maximum_filter(z2,5)-minimum_filter(z2,5))[sy,sx]<d*.008
            tri=tri[~(inside&ok)[tri].all(1)]
        # Keep overlapping boundaries behind their nearer, higher priority
        # neighbours. Tiny radial bias does not move edges at the test pose.
        xyz=xyz*(1.+(.0015 if street else .0003)*(1+len(prior)//2))
    if fringe is not None:
        # Restrict auxiliary views to disocclusions and borders in the
        # primary pair's own Z pass. No held-out imagery enters this step.
        view,focal=sensor
        projected=xyz@view
        Zc=-projected[:,2]
        sx=np.rint(w*.5-.5+focal*projected[:,0]/np.maximum(.1,Zc)).astype(int)
        sy=np.rint(h*.5-.5-focal*projected[:,1]/np.maximum(.1,Zc)).astype(int)
        off=(sx<0)|(sx>=w)|(sy<0)|(sy>=h)
        margin=(fringe[np.clip(sy,0,h-1),np.clip(sx,0,w-1)]|off)&(Zc>0)
        tri=tri[margin[tri].any(1)]
    active,ix=np.unique(tri.ravel(),return_inverse=True)
    verts=xyz[active]
    tri=ix.reshape(-1,3)
    uv=uv[active]
    n=verts[tri[:,1]]-verts[tri[:,0]]
    m=verts[tri[:,2]]-verts[tri[:,0]]
    faces=np.cross(n,m)
    normals=np.zeros(verts.shape)
    for k in range(3):
        for c in range(3):
            normals[:,c]+=np.bincount(tri[:,k],weights=faces[:,c],minlength=len(verts))
    normals/=np.maximum(np.linalg.norm(normals,axis=1,keepdims=True),1e-12)
    if not np.all(np.isfinite(verts)) or not len(tri): raise ValueError("Empty or invalid surface")
    return verts,normals,uv,tri,dict(samples=int((valid&~far).sum()),far_shell_samples=int((far&valid).sum()),excluded=int((~valid).sum()),vertices=len(verts),
        triangles=len(tri),range_m=[round(float(a),3) for a in [np.min(Z),np.max(Z)]],
        camera_m=(t-origin).tolist(),forward=(-R[:,2]).tolist(),horizontal_fov=math.degrees(2*math.atan(w/(2*f))),
        size=[w,h],grid_step_px=step)

def glb(path,parts):
    binary=bytearray()
    doc=dict(asset=dict(version="2.0", generator="Schwartz • MatrixCity RGB-D calibration",
                  copyright="Li et al., MatrixCity (ICCV 2023) • CC BY-NC 4.0 • Local research"),
        scenes=[dict(nodes=[0])],scene=0,nodes=[dict(mesh=0)],meshes=[dict(primitives=[])],
        bufferViews=[],accessors=[],images=[],textures=[],materials=[],
        samplers=[dict(wrapS=33071,wrapT=33071,magFilter=9729,minFilter=9987)])
    def view(data):
        offset=len(binary)
        binary.extend(data)
        binary.extend(b'\0'*(-len(binary)%4))
        doc["bufferViews"].append(dict(buffer=0,byteOffset=offset,byteLength=len(data)))
        return len(doc["bufferViews"])-1
    def add(data,kind):
        isindex=kind=='SCALAR'
        array=np.ascontiguousarray(data,dtype='<u4' if isindex else '<f4')
        acc=dict(bufferView=view(array.tobytes()),componentType=5125 if isindex else 5126,count=len(array),type=kind)
        if kind=="VEC3":
            acc.update(min=array.min(axis=0).tolist(),max=array.max(axis=0).tolist())
        doc["accessors"].append(acc)
        return len(doc["accessors"])-1
    for j,(verts,normals,uv,tri,im) in enumerate(parts):
        doc['images'].append(dict(mimeType="image/png",bufferView=view(im.read_bytes())))
        doc['textures'].append(dict(source=j,sampler=0))
        doc['materials'].append(dict(name=f"measurement-{j}",doubleSided=False,pbrMetallicRoughness=dict(
            baseColorTexture=dict(index=j),baseColorFactor=[1,1,1,1],roughnessFactor=.9,metallicFactor=0)))
        fields=dict(POSITION=add(verts,'VEC3'),NORMAL=add(normals,'VEC3'),TEXCOORD_0=add(uv,'VEC2'))
        doc["meshes"][0]["primitives"].append(dict(attributes=fields,indices=add(tri.ravel(),"SCALAR"),material=j))
    doc['buffers']=[dict(byteLength=len(binary))]
    j=json.dumps(doc,separators=(',',':'),allow_nan=False).encode()
    j+=b' '*(-len(j)%4)
    with path.open('wb') as f:
        f.write(struct.pack('<4sIII4s',b'glTF',2,len(binary)+len(j)+28,len(j),b'JSON'))
        f.write(j)
        f.write(struct.pack('<I4s',len(binary),b'BIN\0'))
        f.write(binary)

def make(folder,inputs,view,target,name,step=5,other=None,trim=False,base=None,halo=8,alternates=()):
    target=Path(target); target.mkdir(parents=True,exist_ok=True)
    h,w=measurement(folder,inputs[0])[0].shape
    site=other or folder
    R,origin,f=pose(site,view,w,h)
    vfov=math.degrees(2*math.atan(h/(2*f)))
    specs=dict(label=name,folder=str(folder),target_folder=str(site),source_ids=inputs,view=view,
        held_out=(site!=folder or view not in inputs),size=[w,h],position=[0,0,0],target=(-R[:,2]*10).tolist(),
        origin_m=origin.tolist(),fov=vfov,right=R[:,0].tolist(),up=R[:,1].tolist(),surfaces=[])
    views=[(folder[:-5] if i in alternates else folder,i) for i in inputs]
    specs['source_views']=[dict(folder=p,index=i) for p,i in views]
    if (site,view) in views or not specs['held_out']:raise ValueError("No reference inputs allowed")
    chunks=[]
    limits=None
    if base:
        source=Path('shots',base)
        meta=json.loads((source/'z.json').read_text())
        if [meta["w"],meta["h"]]!=[w,h]:raise ValueError("Unexpected baseline")
        raw=np.fromfile(source/'z.f32',dtype='<f4').reshape(h,w)
        limits=maximum_filter(raw>=.9999999,2*halo+1)
        specs['visibility_probe']=dict(label=base,dilation=halo,triangles=meta['triangles'])
    for n,(cell,i) in enumerate(views):
        print('Reconstructing',name,cell,i,flush=True)
        adaptive=trim and (not base or n>=2)
        a,b,c,tri,stat=surface(cell,i,origin,step,.012 if w>=1600 else .055,
                              measurement(folder,inputs[0]) if n and w>=1600 and not adaptive else None,
                              views[:n],(R,f) if adaptive else None,limits if n>=2 else None)
        print('Geometry',len(a),len(tri),'range',stat['range_m'],flush=True)
        if i==297 and name in ('avenue5','avenue6'):
            # Separate the cap from architecture for a source-to-source
            # exposure correction. Both parts sample the same camera.
            dist=np.linalg.norm(a,axis=1)
            rim=(dist[tri].min(axis=1)>790)
            stat['split_layers']=[]
            for field,subset in [('wall',tri[~rim]),('sky',tri[rim])]:
                if not len(subset):continue
                indices,remap=np.unique(subset.ravel(),return_inverse=True)
                stat['split_layers'].append(dict(name=field,index=len(chunks),triangles=len(subset)))
                chunks.append((a[indices],b[indices],c[indices],remap.reshape(-1,3),Path(cell)/f'{i:04d}.png'))
        else:
            chunks.append((a,b,c,tri,Path(cell)/f'{i:04d}.png'))
        specs['surfaces'].append(stat)
    glb(target/(name+'.glb'),chunks)
    (target/(name+'.json')).write_text(json.dumps(specs,indent=2)+'\n')
    print('Saved',target/(name+'.glb'),flush=True)
    return specs

if __name__=="__main__":
    import sys
    for key in sys.argv[1:]:
        if key=='freeway4':make('big_high_block_3_test',[0,2,333,224,3,83],1,'prepared','freeway4',5,trim=True,base='flyover',halo=2)
        if key=='towers4':make('big_high_block_4_test',[0,2,77,3,40,223],1,'prepared','towers4',5,trim=True,base='towers',halo=2,alternates=[77,40,223])
        if key=='avenue6':make('bottom_area',[149,75,11978,148,150,76,11977,297],0,'prepared','avenue6',4,other='bottom_area_test',trim=True)
        if key=='flyover': make('big_high_block_3_test',[0,2],1,'prepared','flyover',5)
        if key=='towers': make('big_high_block_4_test',[0,2],1,'prepared','towers',5)
